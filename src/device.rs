use crate::bitmap_words;
use crate::boot::map::{DEVICE_MEM_ATTRIBUTES, map_region};
use crate::drivers::console::CONSOLE;
use crate::drivers::gic::Gic;
use crate::drivers::pl011::Pl011;
use crate::interrupts::InterruptDesc;
use crate::mm::pool::{Pool, PoolIndex};
use crate::mm::table::Descriptor;
use crate::mm::table_alloc::base_table_ptr;
use crate::platform::MAX_PLATFORM_DEVICES;
use crate::platform::PLATFORM;
use crate::sync::{OnceLock, Spinlock};

pub const MAX_MMIO_REGIONS: usize = 8;

// 1:1 mapping with the platform device descriptor pool.
// TODO: Make it more enforcable. Don't just depend on the allocation order of
// `Pool`.
pub static DEVICES: OnceLock<
    Pool<InitializedDevice, MAX_PLATFORM_DEVICES, { bitmap_words!(MAX_PLATFORM_DEVICES) }>,
> = OnceLock::new();

#[derive(Clone, Copy)]
pub struct MmioRegion {
    pub begin: u64,
    pub size: usize,
}

#[derive(Clone, Copy, PartialEq)]
pub enum DeviceKind {
    Pl011,
    Gic,
}

// A device on the platform that the hypervisor supports.
#[derive(Clone)]
pub struct DeviceDesc {
    pub kind: DeviceKind,
    pub mmio_regions: Pool<MmioRegion, MAX_MMIO_REGIONS, { bitmap_words!(MAX_MMIO_REGIONS) }>,
    pub interrupt: Option<InterruptDesc>,
}

impl DeviceDesc {
    pub fn new(kind: DeviceKind) -> Self {
        Self {
            kind,
            mmio_regions: Pool::new(),
            interrupt: None,
        }
    }
}

pub enum InitializedDevice {
    Pl011(Spinlock<Pl011>),
    Gic(Spinlock<Gic>),
}

pub fn init_devices() -> Result<(), ()> {
    let platform = PLATFORM.get().unwrap();
    //let mut devices = DEVICES.lock();
    let mut devices: Pool<
        InitializedDevice,
        MAX_PLATFORM_DEVICES,
        { bitmap_words!(MAX_PLATFORM_DEVICES) },
    > = Pool::new();

    for (_, desc) in platform.devices.iter() {
        devices.insert(init_device(desc)?).ok_or(())?;
    }

    let mut console = CONSOLE.lock();
    console.device = platform.console;

    DEVICES.set(devices)
}

fn init_device(desc: &DeviceDesc) -> Result<InitializedDevice, ()> {
    match desc.kind {
        DeviceKind::Pl011 => {
            let (_, region) = desc.mmio_regions.iter().next().ok_or(())?;
            let begin = region.begin;
            let end = begin + region.size as u64;
            let table = base_table_ptr();

            unsafe {
                map_region(
                    table as *mut Descriptor,
                    begin,
                    end,
                    begin,
                    &DEVICE_MEM_ATTRIBUTES,
                );
            }

            let pl011 = Pl011::new(begin);

            return Ok(InitializedDevice::Pl011(Spinlock::new(pl011)));
        }
        DeviceKind::Gic => {
            // HACK: We are kind of using the `Pool` wrong here since we are
            // making our own `PoolIndex`s. That just shows that we shouldn't be
            // using `Pool` for MMIO regions since order is important.
            let mmio_regions = &desc.mmio_regions;

            let distributor = mmio_regions.get(PoolIndex(0)).ok_or(())?;
            let cpu_interface = mmio_regions.get(PoolIndex(1)).ok_or(())?;

            // These two MMIO regions are optional so we gotta do a little bit
            // more stuff.
            let virtual_interface_control = mmio_regions.get(PoolIndex(2));
            let virtual_cpu_interface = mmio_regions.get(PoolIndex(3));

            let mut virtual_interface_control_base = None;
            let mut virtual_interface_control_size = 0;

            if let Some(region) = virtual_interface_control {
                virtual_interface_control_base = Some(region.begin);
                virtual_interface_control_size = region.size;
            }

            let mut virtual_cpu_interface_base = None;
            let mut virtual_cpu_interface_size = 0;

            if let Some(region) = virtual_cpu_interface {
                virtual_cpu_interface_base = Some(region.begin);
                virtual_cpu_interface_size = region.size;
            }

            let begin = distributor.begin;
            // NOTE: This assumes that everything's adjacent.
            let end = begin
                + distributor.size as u64
                + cpu_interface.size as u64
                + virtual_interface_control_size as u64
                + virtual_cpu_interface_size as u64;

            let table = base_table_ptr();

            unsafe {
                map_region(
                    table as *mut Descriptor,
                    begin,
                    end,
                    begin,
                    &DEVICE_MEM_ATTRIBUTES,
                );
            }

            let mut gic = Gic::new(
                distributor.begin,
                cpu_interface.begin,
                virtual_interface_control_base,
                virtual_cpu_interface_base,
            );

            gic.init();

            return Ok(InitializedDevice::Gic(Spinlock::new(gic)));
        }
    }
}
