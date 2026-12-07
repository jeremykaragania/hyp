// A physical memory region on the platform.
#[derive(Clone)]
pub struct MemoryRegion {
    pub begin: u64,
    pub size: usize,
}
