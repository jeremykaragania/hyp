use crate::align::{align_down, align_up};
use crate::mm::barrier::{dsb, isb};
use crate::mm::table::{
    AccessPermissions, Descriptor, DescriptorKind, Execution, MemoryAttributes, MemoryKind, SZ_4KB,
    level_entry_size, level_shift,
};
use crate::mm::table_alloc::{TABLE_POOL, base_table_ptr};

pub const TEXT_MEM_ATTRIBUTES: MemoryAttributes = MemoryAttributes {
    permissions: AccessPermissions::ReadOnly,
    execution: Execution::Executable,
    kind: MemoryKind::Normal,
};

pub const DATA_MEM_ATTRIBUTES: MemoryAttributes = MemoryAttributes {
    permissions: AccessPermissions::ReadWrite,
    execution: Execution::NonExecutable,
    kind: MemoryKind::Normal,
};

pub const DEVICE_MEM_ATTRIBUTES: MemoryAttributes = MemoryAttributes {
    permissions: AccessPermissions::ReadWrite,
    execution: Execution::NonExecutable,
    kind: MemoryKind::Device,
};

unsafe extern "C" {
    static ram_begin: u8;
    static text_begin: u8;
    static data_begin: u8;
    static data_end: u8;
}

unsafe fn get_or_create_table(desc: *mut Descriptor, level: u8) -> *mut Descriptor {
    let entry = unsafe { *desc };
    let mut pool = TABLE_POOL.lock();

    match entry.kind() {
        DescriptorKind::Invalid => {
            let id = pool.reserve().unwrap();
            let next_table = pool.get_mut(id).unwrap().0.as_mut_ptr();

            unsafe {
                *desc = Descriptor::table(next_table as u64).into();
            }

            next_table
        }
        DescriptorKind::Table => entry.addr(level) as *mut Descriptor,
        DescriptorKind::Block => {
            // TODO: This means that we're overlapping a mapping in some way. We
            // should decide how we should handle this. Should we remap the
            // block descriptor in the new page table? Or should we just panic
            // and not allow this to happen?
            todo!();
        }
    }
}

unsafe fn map_block(
    mut table: *mut Descriptor,
    begin: u64,
    end: u64,
    pa: u64,
    attrs: &MemoryAttributes,
) -> usize {
    let mut entry_begin = 0;

    for level in 0..=3 {
        let shift = level_shift(level);
        let entry_size = level_entry_size(level);

        let index = begin >> shift & 0x1ff;

        let entry = unsafe { table.add(index as usize) };
        entry_begin += index * entry_size as u64;
        let entry_end = entry_begin + entry_size as u64;

        if entry_begin >= begin && entry_end <= end && level > 0 {
            unsafe { *entry = Descriptor::block(pa, level, attrs).into() };

            return (entry_end - begin) as usize;
        }

        table = unsafe { get_or_create_table(entry, level) };
    }

    unreachable!();
}

// TODO: Clean up this interface and make it nice.
pub unsafe fn map_region(
    table: *mut Descriptor,
    mut begin: u64,
    mut end: u64,
    mut pa: u64,
    attrs: &MemoryAttributes,
) {
    // The virtual addresses have to be page-aligned or `map_block()` fails.
    begin = align_down(begin, SZ_4KB as u64);
    end = align_up(end, SZ_4KB as u64);

    while begin < end {
        let consumed = unsafe { map_block(table, begin, end, pa, attrs) };
        begin += consumed as u64;
        pa += consumed as u64;
    }

    unsafe {
        dsb();
    }

    if attrs.execution == Execution::Executable {
        unsafe {
            isb();
        }
    }

    // NOTE: We don't need to worry about TLB invalidation since we don't
    // support remapping memory meaning that all mappings are new.
}

#[unsafe(no_mangle)]
pub extern "C" fn create_init_mapping() {
    let table = base_table_ptr();

    // NOTE: Identity mappings for early boot.
    unsafe {
        let begin = &ram_begin as *const u8 as u64;
        let end = &text_begin as *const u8 as u64;
        map_region(
            table as *mut Descriptor,
            begin,
            end,
            begin,
            &DATA_MEM_ATTRIBUTES,
        );

        let begin = &text_begin as *const u8 as u64;
        let end = &data_begin as *const u8 as u64;
        map_region(
            table as *mut Descriptor,
            begin,
            end,
            begin,
            &TEXT_MEM_ATTRIBUTES,
        );

        let begin = &data_begin as *const u8 as u64;
        let end = &data_end as *const u8 as u64;
        map_region(
            table as *mut Descriptor,
            begin,
            end,
            begin,
            &DATA_MEM_ATTRIBUTES,
        );
    }
}
