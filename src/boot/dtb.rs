use crate::align::align_up;
use crate::bitmap_words;
use crate::cpu::{Cpu, CpuId};
use crate::device::{DeviceDesc, DeviceKind, MAX_MMIO_REGIONS, MmioRegion};
use crate::image::ImageDesc;
use crate::interrupts::{InterruptDesc, InterruptKind, InterruptTriggerKind};
use crate::memory::MemoryRegion;
use crate::mm::pool::{Pool, PoolIndex};
use crate::platform::{MAX_PLATFORM_DEVICES, Platform};
use crate::timer::{TimerDesc, TimerInterrupts};
use core::ffi::CStr;
use core::mem::size_of;
use core::slice::from_raw_parts;
use core::str::{FromStr, Utf8Error, from_utf8};

unsafe extern "C" {
    static ram_begin: Header;
}

const FDT_MAX_DEPTH: usize = 64;

const FDT_MAGIC: u32 = 0xd00dfeed;
const FDT_BEGIN_NODE: u32 = 0x1;
const FDT_END_NODE: u32 = 0x2;
const FDT_PROP: u32 = 0x3;
const FDT_NOP: u32 = 0x4;
const FDT_END: u32 = 0x9;

// The value that `#interrupts-cells` should be for a GIC node According to the
// Linux Devicetree docs (see `resolve_platform()`).
const FDT_GIC_INTERRUPT_CELLS: u32 = 3;

#[derive(PartialEq, Eq)]
enum FdtToken<'a> {
    BeginNode(&'a str),
    Prop { nameoff: u32, value: &'a [u8] },
    EndNode,
    Nop,
    End,
}

#[repr(C)]
struct Header {
    magic: u32,
    totalsize: u32,
    off_dt_struct: u32,
    off_dt_strings: u32,
    off_mem_rsvmap: u32,
    version: u32,
    last_comp_version: u32,
    boot_cpuid_phys: u32,
    size_dt_strings: u32,
    size_dt_struct: u32,
}

struct FdtStream<'a> {
    data: &'a [u8],
    offset: usize,
}

impl<'a> FdtStream<'a> {
    fn new(data: &'a [u8], offset: usize) -> Self {
        Self {
            data: data,
            offset: offset,
        }
    }

    fn parse_u32(&mut self) -> Result<u32, ()> {
        let next_offset = self.offset + size_of::<u32>();

        if next_offset > self.data.len() {
            return Err(());
        }

        let ret = u32::from_be_bytes(self.data[self.offset..next_offset].try_into().unwrap());
        self.offset = next_offset;
        Ok(ret)
    }

    fn parse_u64(&mut self) -> Result<u64, ()> {
        let next_offset = self.offset + size_of::<u64>();

        if next_offset > self.data.len() {
            return Err(());
        }

        let ret = u64::from_be_bytes(self.data[self.offset..next_offset].try_into().unwrap());
        self.offset = next_offset;
        Ok(ret)
    }

    fn next_token(&mut self) -> Result<FdtToken<'a>, ()> {
        let token_type = self.parse_u32()?;

        match token_type {
            FDT_BEGIN_NODE => {
                let name = CStr::from_bytes_until_nul(&self.data[self.offset..])
                    .unwrap()
                    .to_str()
                    .unwrap();

                self.offset = align_up((self.offset + name.len() + 1) as u64, 4) as usize;
                Ok(FdtToken::BeginNode(name))
            }
            FDT_END_NODE => Ok(FdtToken::EndNode),
            FDT_PROP => {
                let len = self.parse_u32()? as usize;
                let nameoff = self.parse_u32()?;

                let value = &self.data[self.offset..self.offset + len];

                self.offset = align_up((self.offset + len) as u64, 4) as usize;
                Ok(FdtToken::Prop { nameoff, value })
            }
            FDT_NOP => {
                self.offset = align_up((self.offset + size_of::<u32>()) as u64, 4) as usize;
                Ok(FdtToken::Nop)
            }
            FDT_END => Ok(FdtToken::End),
            _ => Err(()),
        }
    }
}

#[derive(Clone)]
struct FdtParseContext<'a> {
    depth: usize,
    address_cells: u32,
    size_cells: u32,
    node: Node<'a>,
}

impl<'a> Default for FdtParseContext<'a> {
    fn default() -> Self {
        Self {
            depth: 0,
            address_cells: 0,
            size_cells: 0,
            node: Node::new(),
        }
    }
}

// TODO: We don't have a proper notion of Device IDs. But since devices are
// only created in the context of the platform's device table, we can just use
// the pool index for now. However, we should have a proper formalization.
//
// We store any node that we've turned into a device here. This is because at
// the end when we have more context, we need to come back here and finish
// initializing those devices.
#[derive(Clone)]
struct UnresolvedNode<'a> {
    compatible_kind: CompatibleKind,
    device_id: Option<PoolIndex>,
    node_path: NodePath<'a>,
    // We have to defer the parsing of the interrupts property so we just store
    // the value for now.
    interrupts: Option<&'a [u8]>,
    // Only present if the node for the device has the `interrupt_controller`
    // property.
    interrupt_cells: Option<u32>,
}

#[derive(Clone)]
struct Node<'a> {
    reg: Option<Reg>,
    compatible: Option<Compatible<'a>>,
    device_type: Option<DeviceType>,
    interrupts: Option<&'a [u8]>,
    interrupt_cells: Option<u32>,
}

#[derive(Clone)]
struct NodePath<'a> {
    names: [&'a str; FDT_MAX_DEPTH],
    count: usize,
}

impl<'a> NodePath<'a> {
    fn new() -> Self {
        Self {
            names: [""; FDT_MAX_DEPTH],
            count: 0,
        }
    }

    fn push_name(&mut self, name: &'a str) -> Result<(), ()> {
        if self.count > FDT_MAX_DEPTH {
            return Err(());
        }

        self.names[self.count] = name;
        self.count += 1;

        Ok(())
    }

    fn pop_name(&mut self) -> Option<&'a str> {
        if self.count == 0 {
            return None;
        }

        let name = self.names[self.count];

        self.names[self.count] = "";
        self.count -= 1;

        Some(name)
    }

    fn matches(&self, expected: &'a str) -> bool {
        if !expected.starts_with('/') {
            return false;
        }

        let mut expected_names = expected[1..].split('/');

        for name in self.names.iter().filter(|n| !n.is_empty()) {
            if expected_names.next() != Some(*name) {
                return false;
            }
        }

        return expected_names.next().is_none();
    }
}

impl<'a> Node<'a> {
    pub fn new() -> Self {
        Self {
            reg: None,
            compatible: None,
            device_type: None,
            interrupts: None,
            interrupt_cells: None,
        }
    }

    fn to_device(&self) -> Option<DeviceDesc> {
        // If the node doesn't have a `compatible` property, then we can't turn
        // this node into a `Device`.
        let compatible = self.compatible?;

        let device_kind = compatible.to_device_kind()?;
        let mut device = DeviceDesc::new(device_kind);

        if let Some(reg) = self.reg.as_ref() {
            for (_, reg_entry) in reg.iter() {
                let mmio = MmioRegion {
                    begin: reg_entry.address,
                    size: reg_entry.length as usize,
                };

                device.mmio_regions.insert(mmio)?;
            }
        }

        Some(device)
    }

    fn to_image(&self) -> Option<ImageDesc> {
        let compatible = self.compatible?;

        let CompatibleKind::Image = compatible.kind()? else {
            return None;
        };

        let (_, reg) = self.reg.as_ref()?.iter().next()?;

        Some(ImageDesc {
            address: reg.address,
            size: reg.length as usize,
        })
    }
}

type Reg = Pool<RegEntry, MAX_MMIO_REGIONS, { bitmap_words!(MAX_MMIO_REGIONS) }>;

#[derive(Clone, Copy)]
struct RegEntry {
    address: u64,
    length: u64,
}

#[derive(Clone, PartialEq)]
enum CompatibleKind {
    Device,
    Timer,
    Image,
}

#[derive(Clone, Copy)]
struct Compatible<'a> {
    value: &'a [u8],
}

impl<'a> Compatible<'a> {
    pub fn new(value: &'a [u8]) -> Self {
        Self { value }
    }

    fn kind(&self) -> Option<CompatibleKind> {
        if self.value.is_empty() {
            return None;
        }

        for result in self.iter() {
            let compatible = result.ok()?;

            match compatible {
                "multiboot,module" | "multiboot,kernel" => {
                    return Some(CompatibleKind::Image);
                }
                "arm,armv8-timer" => {
                    return Some(CompatibleKind::Timer);
                }
                _ => {}
            }
        }

        Some(CompatibleKind::Device)
    }

    fn to_device_kind(&self) -> Option<DeviceKind> {
        for result in self.iter() {
            let compatible = result.ok()?;

            match compatible {
                "arm,pl011" => {
                    return Some(DeviceKind::Pl011);
                }
                // We use the `DeviceKind::Gic` to represent an interrupt
                // controller. If we see this device, which we should only ever
                // see one of, then we know that's the interrupt controller.
                "arm,cortex-a15-gic" => {
                    return Some(DeviceKind::Gic);
                }
                _ => {}
            }
        }

        None
    }

    pub fn iter(&self) -> impl Iterator<Item = Result<&'a str, Utf8Error>> {
        self.value
            .split(|&b| b == 0)
            .filter(|s| !s.is_empty())
            .map(from_utf8)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DeviceType {
    Cpu,
    Memory,
}

impl FromStr for DeviceType {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "cpu" => Ok(DeviceType::Cpu),
            "memory" => Ok(DeviceType::Memory),
            _ => Err(()),
        }
    }
}

struct Devicetree<'a> {
    data: &'a [u8],
    struct_offset: usize,
    strings_offset: usize,
    reserve_offset: usize,
}

impl<'a> Devicetree<'a> {
    pub fn new(header: &Header) -> Result<Self, ()> {
        if u32::from_be(header.magic) != FDT_MAGIC {
            return Err(());
        }

        let totalsize = u32::from_be(header.totalsize) as usize;
        let data = unsafe { from_raw_parts(header as *const Header as *const u8, totalsize) };
        let struct_offset = u32::from_be(header.off_dt_struct) as usize;
        let strings_offset = u32::from_be(header.off_dt_strings) as usize;
        let reserve_offset = u32::from_be(header.off_mem_rsvmap) as usize;

        if struct_offset >= totalsize || strings_offset >= totalsize {
            return Err(());
        }

        Ok(Self {
            data: data,
            struct_offset: struct_offset,
            strings_offset: strings_offset,
            reserve_offset: reserve_offset,
        })
    }

    fn get_string(&self, offset: u32) -> &'a str {
        CStr::from_bytes_until_nul(&self.data[self.strings_offset + offset as usize..])
            .unwrap()
            .to_str()
            .unwrap()
    }

    fn update_platform(
        node: &Node<'a>,
        platform: &mut Platform,
        path: &NodePath<'a>,
        unresolved_nodes: &mut Pool<
            UnresolvedNode<'a>,
            MAX_PLATFORM_DEVICES,
            { bitmap_words!(MAX_PLATFORM_DEVICES) },
        >,
    ) -> Result<(), ()> {
        if let Some(device_type) = node.device_type {
            match device_type {
                DeviceType::Memory => {
                    if let Some(reg) = node.reg.as_ref() {
                        for (_, reg_entry) in reg.iter() {
                            let memory_region = MemoryRegion {
                                begin: reg_entry.address,
                                size: reg_entry.length as usize,
                            };

                            platform.memory.insert(memory_region).ok_or(())?;
                        }
                    }
                }
                DeviceType::Cpu => {
                    if let Some(reg) = node.reg.as_ref() {
                        for (_, reg_entry) in reg.iter() {
                            let cpu = Cpu {
                                id: CpuId(reg_entry.address as usize),
                            };

                            platform.cpus.insert(cpu).ok_or(())?;
                        }
                    }
                }
            }
        } else {
            let compatible = node.compatible.ok_or(())?;
            let kind = compatible.kind().ok_or(())?;

            match kind {
                CompatibleKind::Device => {
                    if let Some(node_device) = node.to_device() {
                        let device_id = platform.devices.insert(node_device).ok_or(())?;
                        // TODO: Here is where we should store the stuff we need
                        // to defer processing for for this particular device
                        // that we've jsut reatedinterrupts After we create a
                        // device we need to steal all the stuff that we need
                        // from it for deferred processing. This includes
                        // interrupt-specific properties.
                        let unresolved_node = UnresolvedNode {
                            compatible_kind: kind,
                            device_id: Some(device_id),
                            node_path: path.clone(),
                            interrupts: node.interrupts,
                            interrupt_cells: node.interrupt_cells,
                        };
                        unresolved_nodes.insert(unresolved_node).ok_or(())?;
                    }
                }
                CompatibleKind::Timer => {
                    // TODO: Write a little helper that does this for us.
                    let unresolved_node = UnresolvedNode {
                        compatible_kind: kind,
                        device_id: None,
                        node_path: path.clone(),
                        interrupts: node.interrupts,
                        interrupt_cells: node.interrupt_cells,
                    };
                    unresolved_nodes.insert(unresolved_node).ok_or(())?;
                }
                CompatibleKind::Image => {
                    if let Some(node_image) = node.to_image() {
                        platform.images.insert(node_image).ok_or(())?;
                    }
                }
            }
        }

        Ok(())
    }

    pub fn interrupts_count(len: usize) -> usize {
        len / size_of::<u32>() / FDT_GIC_INTERRUPT_CELLS as usize
    }

    // TODO: Rewrite a bunch of this function so we don't need to do so many
    // passes!
    pub fn resolve_platform(
        &self,
        platform: &mut Platform,
        stdout_path: &Option<&'a str>,
        unresolved_nodes: &Pool<
            UnresolvedNode<'a>,
            MAX_PLATFORM_DEVICES,
            { bitmap_words!(MAX_PLATFORM_DEVICES) },
        >,
    ) -> Result<(), ()> {
        // Try to initialize a console device if we have one.
        if let Some(stdout_path) = stdout_path {
            for (_, unresolved_node) in unresolved_nodes.iter() {
                if unresolved_node.node_path.matches(stdout_path) {
                    // The console device's node should be of the compatible
                    // kind should be `Device`.
                    platform.console = Some(unresolved_node.device_id.ok_or(())?);
                }
            }
        };

        // Try to initialize the interrupt controller (GIC) if we have one (we
        // should). NOTE: The `PoolIndex` from the platform devices should
        // correlate with the `PoolIndex` of the `unresolved_nodes`.
        if let Some((gic_index, _)) = platform
            .devices
            .iter()
            .find(|(_, d)| d.kind == DeviceKind::Gic)
        {
            let gic_node = unresolved_nodes.get(gic_index).unwrap();
            let interrupt_cells = gic_node.interrupt_cells.unwrap();

            if interrupt_cells != FDT_GIC_INTERRUPT_CELLS {
                return Err(());
            }

            // Resolve the nodes that we have in the node path map.
            // TODO: Refactor this!
            for (node_index, unresolved_node) in unresolved_nodes.iter() {
                match unresolved_node.compatible_kind {
                    CompatibleKind::Device => {
                        if let Some(interrupts) = unresolved_node.interrupts {
                            // We currently only support an ARM GIC as an
                            // interrupt controller. That means that the DTB
                            // `interrupts` property should follow this format:
                            // https://www.kernel.org/doc/Documentation/devicetree/bindings/interrupt-controller/arm%2Cgic.txt
                            // NOTE: We assume that a node devices only has a
                            // single interrupt.
                            // The below line is gross.
                            if Devicetree::interrupts_count(interrupts.len()) != 1 {
                                return Err(());
                            }

                            // I mean, we already have this parsing machinery we
                            // might as well use it even if there's overhead.
                            let mut stream = FdtStream::new(interrupts, 0);

                            let device = platform.devices.get_mut(node_index).ok_or(())?;
                            let interrupt = self.parse_interrupts_prop(&mut stream)?;

                            device.interrupt = Some(interrupt);
                        }
                    }
                    CompatibleKind::Timer => {
                        if let Some(interrupts) = unresolved_node.interrupts {
                            // TODO: For now we just assume there can be 4 or 5
                            // interrupts. This is based on what we can get from
                            // a QEMU virt board. See `fdt_add_timer_nodes()` in
                            // `hw/arm/virt.c` of QEMU's source code.
                            if (Devicetree::interrupts_count(interrupts.len()) != 5) {
                                return Err(());
                            }

                            let mut stream = FdtStream::new(interrupts, 0);

                            let interrupts = match Devicetree::interrupts_count(interrupts.len()) {
                                4 => {
                                    return Err(());
                                    let sec_phys = Some(self.parse_interrupts_prop(&mut stream)?);
                                    let phys = self.parse_interrupts_prop(&mut stream)?;
                                    let virt = self.parse_interrupts_prop(&mut stream)?;
                                    let hyp_phys = Some(self.parse_interrupts_prop(&mut stream)?);

                                    TimerInterrupts {
                                        sec_phys,
                                        phys,
                                        virt,
                                        hyp_phys,
                                        hyp_virt: None,
                                    }
                                }
                                5 => {
                                    let sec_phys = Some(self.parse_interrupts_prop(&mut stream)?);
                                    let phys = self.parse_interrupts_prop(&mut stream)?;
                                    let virt = self.parse_interrupts_prop(&mut stream)?;
                                    let hyp_phys = Some(self.parse_interrupts_prop(&mut stream)?);
                                    let hyp_virt = Some(self.parse_interrupts_prop(&mut stream)?);

                                    TimerInterrupts {
                                        sec_phys,
                                        phys,
                                        virt,
                                        hyp_phys,
                                        hyp_virt,
                                    }
                                }
                                _ => {
                                    return Err(());
                                }
                            };

                            platform.timer = Some(TimerDesc { interrupts })
                        } else {
                            return Err(());
                        }
                    }
                    _ => {}
                }
            }
        }

        Ok(())
    }

    pub fn parse(&self) -> Result<Platform, ()> {
        let mut platform = Platform::new();

        self.parse_reservation_block(&mut platform)?;
        self.parse_structure_block(&mut platform)?;

        Ok(platform)
    }

    fn parse_structure_block(&self, platform: &mut Platform) -> Result<(), ()> {
        let mut stream = FdtStream::new(self.data, self.struct_offset);
        let mut context = FdtParseContext::default();
        let mut path = NodePath::new();
        let mut stdout_path: Option<&'a str> = None;
        let mut unresolved_nodes: Pool<
            UnresolvedNode,
            MAX_PLATFORM_DEVICES,
            { bitmap_words!(MAX_PLATFORM_DEVICES) },
        > = Pool::new();

        self.parse_node(
            &mut stream,
            &mut context,
            platform,
            &mut path,
            &mut stdout_path,
            &mut unresolved_nodes,
        )?;

        self.resolve_platform(platform, &stdout_path, &unresolved_nodes)
    }

    // NOTE: Eventually we'll use the `_platform` argument.
    fn parse_reservation_block(&self, _platform: &mut Platform) -> Result<(), ()> {
        let mut stream = FdtStream::new(self.data, self.reserve_offset);

        loop {
            let address = stream.parse_u64()?;
            let size = stream.parse_u64()?;

            if address == 0 || size == 0 {
                break;
            }
        }

        Ok(())
    }

    fn parse_prop(
        &self,
        context: &mut FdtParseContext<'a>,
        stdout_path: &mut Option<&'a str>,
        name: &'a str,
        value: &'a [u8],
    ) -> Result<(), ()> {
        let mut stream = FdtStream::new(value, 0);

        match name {
            "compatible" => {
                context.node.compatible = Some(Compatible::new(value));
            }
            "#address-cells" => {
                context.address_cells = stream.parse_u32()?;
            }
            "#size-cells" => {
                context.size_cells = stream.parse_u32()?;
            }
            "reg" => {
                let pair_count = value.len()
                    / ((context.address_cells + context.size_cells) as usize * size_of::<u32>());

                if pair_count > MAX_MMIO_REGIONS {
                    return Err(());
                }

                context.node.reg = Some(Pool::new());

                let reg = context.node.reg.as_mut().ok_or(())?;

                for _ in 0..pair_count {
                    let mut reg_entry = RegEntry {
                        address: 0,
                        length: 0,
                    };

                    match context.address_cells {
                        1 => {
                            reg_entry.address = stream.parse_u32()? as u64;
                        }
                        2 => {
                            reg_entry.address = stream.parse_u64()?;
                        }
                        _ => {
                            return Err(());
                        }
                    }
                    match context.size_cells {
                        0 => {}
                        1 => {
                            reg_entry.length = stream.parse_u32()? as u64;
                        }
                        2 => {
                            reg_entry.length = stream.parse_u64()?;
                        }
                        _ => {
                            return Err(());
                        }
                    }

                    reg.insert(reg_entry).ok_or(())?;
                }
            }
            "device_type" => {
                let device_type = CStr::from_bytes_until_nul(value).unwrap().to_str().unwrap();

                context.node.device_type = device_type.parse().ok();
            }
            "stdout-path" => {
                let path = CStr::from_bytes_until_nul(value).unwrap().to_str().unwrap();
                *stdout_path = Some(path);
            }
            "interrupts" => {
                context.node.interrupts = Some(value);
            }
            "#interrupt-cells" => {
                // We only care about this property if the node happens to be an
                // interrupt controller, if it isn't then we drop the node later
                // on. But if it is, then we store it for later.
                context.node.interrupt_cells = Some(stream.parse_u32()?);
            }
            &_ => {}
        }

        Ok(())
    }

    // NOTE: This is supposed to be called after we've done a full pass of the
    // DTB.
    fn parse_interrupts_prop(&self, stream: &mut FdtStream) -> Result<InterruptDesc, ()> {
        // TODO: Store this stuff somewhere.
        let interrupt_type = stream.parse_u32()?;
        let interrupt_number = stream.parse_u32()?;
        let interrupt_flags = stream.parse_u32()?;

        let kind = match interrupt_type {
            0 => InterruptKind::Spi,
            1 => InterruptKind::Ppi,
            _ => return Err(()),
        };

        let trigger_kind = match interrupt_flags & 0b1111 {
            1 => InterruptTriggerKind::LowToHighEdgeTriggered,
            2 => InterruptTriggerKind::HighToLowEdgeTriggered,
            4 => InterruptTriggerKind::ActiveHighLevelSensitive,
            8 => InterruptTriggerKind::ActiveLowLevelSensitive,
            _ => return Err(()),
        };

        Ok(InterruptDesc {
            kind,
            number: interrupt_number,
            trigger_kind,
        })
    }

    fn parse_node(
        &self,
        stream: &mut FdtStream<'a>,
        context: &mut FdtParseContext<'a>,
        platform: &mut Platform,
        path: &mut NodePath<'a>,
        stdout_path: &mut Option<&'a str>,
        unresolved_nodes: &mut Pool<
            UnresolvedNode<'a>,
            MAX_PLATFORM_DEVICES,
            { bitmap_words!(MAX_PLATFORM_DEVICES) },
        >,
    ) -> Result<(), ()> {
        if context.depth > FDT_MAX_DEPTH {
            return Err(());
        }

        while let Ok(token) = stream.next_token() {
            match token {
                FdtToken::BeginNode(name) => {
                    let mut next_context = context.clone();

                    let _ = path.push_name(name);
                    next_context.depth += 1;

                    self.parse_node(
                        stream,
                        &mut next_context,
                        platform,
                        path,
                        stdout_path,
                        unresolved_nodes,
                    )?;
                }
                FdtToken::Prop { nameoff, value } => {
                    let name = self.get_string(nameoff);

                    self.parse_prop(context, stdout_path, name, value)?;
                }
                FdtToken::EndNode => {
                    Self::update_platform(&context.node, platform, path, unresolved_nodes)?;

                    path.pop_name();
                    return Ok(());
                }
                FdtToken::Nop => {
                    return Ok(());
                }
                FdtToken::End => {
                    return Ok(());
                }
            }
        }

        Err(())
    }
}

pub fn parse_fdt() -> Result<Platform, ()> {
    let header: &Header = unsafe { &*(&ram_begin as *const Header) };
    let dt = Devicetree::new(header)?;

    dt.parse()
}
