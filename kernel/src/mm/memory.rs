pub(super) const PAGE_SIZE: usize = 0x1000;
const PAGE_MASK: usize = PAGE_SIZE - 1;

struct MemoryLayout {
    candidate: core::ops::Range<usize>,
    dtb_reserved: core::ops::Range<usize>,
}

struct FrameAllocator {}

/// Placeholder for boot-time frame allocator initialization.
pub fn init() {}

/// Allocate a zeroed 4 KiB frame and return its physical start address.
/// The placeholder always returns `None`.
pub fn alloc() -> Option<usize> {
    None
}

/// Release one reference to a frame and make it available after the last release.
/// The placeholder does nothing.
///
/// # Safety
/// The caller must own a live reference to the frame at `addr` and stop using
/// that reference after this call.
pub unsafe fn free(_addr: usize) {}

#[inline(always)]
fn page_align_down(addr: usize) -> usize {
    addr & !(PAGE_MASK)
}

#[inline(always)]
fn page_align_up(addr: usize) -> usize {
    (addr + PAGE_MASK) & !(PAGE_MASK)
}
