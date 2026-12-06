use core::ops::Range;

use crate::{
    mm::bitmap::{BitMap, WORD_BITS},
    platform::qemu_virt::{MEMORY_END, MEMORY_START},
    sync::irq::IrqLock,
};

pub(super) const PAGE_SIZE: usize = 0x1000;
const PAGE_MASK: usize = PAGE_SIZE - 1;

const RAM_START: usize = page_align_up(MEMORY_START);
const RAM_END: usize = page_align_down(MEMORY_END);
pub(super) const FRAME_COUNT: usize = (RAM_END - RAM_START) / PAGE_SIZE;

const _: () = assert!(RAM_START < RAM_END);
const _: () = assert!(RAM_START & PAGE_MASK == 0);
const _: () = assert!(RAM_END & PAGE_MASK == 0);

const FDT_MAGIC: u32 = 0xd00d_feed;

unsafe extern "C" {
    static __bss_end: u8;
}

/// Calculated before page allocator initialization.
/// All the range had been aligned up or down.
/// ROUNDUP(start) to ROUNDDOWN(end), ROUNDDOWN(dtb_start) to ROUNDUP(dtb_end)
struct MemoryLayout {
    candidate: Range<usize>,
    dtb_reserved: Range<usize>,
}

impl MemoryLayout {
    fn detect(dtb: usize) -> Self {
        // Candidate idle space, jump over OpenSBI and Kernel image
        let bss_end = core::ptr::addr_of!(__bss_end) as usize;
        let free_start: usize = page_align_up(bss_end).max(RAM_START);

        let candidate = free_start..RAM_END;

        let dtb_reserved = Self::detect_dtb_range(dtb);

        Self {
            candidate,
            dtb_reserved,
        }
    }

    fn detect_dtb_range(dtb: usize) -> Range<usize> {
        // Avoid addition overflow
        if dtb < MEMORY_START || dtb > MEMORY_END.saturating_sub(8) {
            return 0..0;
        }

        // Read very first 8 bytes of FDT header (big endian)
        let (magic, total_size) = unsafe {
            let ptr = dtb as *const u8;
            let magic_bytes = [
                ptr.read(),
                ptr.add(1).read(),
                ptr.add(2).read(),
                ptr.add(3).read(),
            ];
            let size_bytes = [
                ptr.add(4).read(),
                ptr.add(5).read(),
                ptr.add(6).read(),
                ptr.add(7).read(),
            ];
            (
                u32::from_be_bytes(magic_bytes),
                u32::from_be_bytes(size_bytes),
            )
        };

        assert_eq!(magic, FDT_MAGIC, "invalid DTB magic");
        assert!(total_size >= 8, "invalid DTB total size");

        let dtb_end_raw = dtb.saturating_add(total_size as usize).min(RAM_END);
        let start = page_align_down(dtb).max(RAM_START);
        let end = page_align_up(dtb_end_raw);
        if start >= end {
            return 0..0;
        }
        start..end
    }
}

#[derive(Debug, Clone, Copy)]
pub struct FrameStats {
    pub total: usize,
    pub free: usize,
    pub reserved: usize,
}

struct FrameAllocator {
    bitmap: BitMap,
    refs: [u8; FRAME_COUNT],
    free_pages: usize,
    hint: usize,
    dtb_reserved: Range<usize>,
    initialized: bool,
}

static ALLOCATOR: IrqLock<FrameAllocator> = IrqLock::new(FrameAllocator::new());

impl FrameAllocator {
    const fn new() -> Self {
        Self {
            bitmap: BitMap::new_reserved(),
            refs: [0; FRAME_COUNT],
            free_pages: 0,
            hint: 0,
            dtb_reserved: 0..0,
            initialized: false,
        }
    }

    fn init(&mut self, layout: MemoryLayout) -> FrameStats {
        assert!(!self.initialized, "frame allocator already initialized");

        for addr in layout.candidate.clone().step_by(PAGE_SIZE) {
            if !layout.dtb_reserved.contains(&addr) {
                let index = addr_to_index(addr);
                self.bitmap.clear(index);
                self.refs[index] = 0;
                self.free_pages += 1;
            }
        }

        self.hint = if layout.candidate.start < layout.candidate.end {
            addr_to_index(layout.candidate.start) / WORD_BITS
        } else {
            0
        };
        self.dtb_reserved = layout.dtb_reserved;
        self.initialized = true;

        FrameStats {
            total: FRAME_COUNT,
            free: self.free_pages,
            reserved: FRAME_COUNT - self.free_pages,
        }
    }

    fn alloc_raw(&mut self) -> Option<usize> {
        assert!(self.initialized, "frame allocator not initialized");

        if self.free_pages == 0 {
            return None;
        }

        let index = self.bitmap.find_free_from(self.hint)?;
        self.bitmap.set(index);
        self.refs[index] = 1;
        self.free_pages -= 1;
        self.hint = index / WORD_BITS;
        Some(index_to_addr(index))
    }

    fn free(&mut self, addr: usize) {
        assert!(self.initialized, "frame allocator not initialized");

        let index = addr_to_index(addr);
        assert!(self.bitmap.is_set(index), "double free frame at {addr:#x}");
        assert!(
            self.refs[index] > 0,
            "attempt to free reserved or unreferenced frame at {addr:#x}"
        );

        self.refs[index] -= 1;
        if self.refs[index] == 0 {
            self.bitmap.clear(index);
            self.free_pages += 1;
            self.hint = self.hint.min(index / WORD_BITS);
        }
    }

    fn ref_inc(&mut self, addr: usize) {
        assert!(self.initialized, "frame allocator not initialized");

        let index = addr_to_index(addr);
        assert!(self.bitmap.is_set(index), "ref_inc on free frame at {addr:#x}");
        assert!(self.refs[index] > 0, "ref_inc on non-allocated frame");

        self.refs[index] = self.refs[index]
            .checked_add(1)
            .expect("frame refcount overflow");
    }
}

#[inline(always)]
fn addr_to_index(addr: usize) -> usize {
    assert!(addr & PAGE_MASK == 0, "unaligned frame address: {addr:#x}");
    assert!(
        (RAM_START..RAM_END).contains(&addr),
        "frame address out of managed RAM: {addr:#x}"
    );
    (addr - RAM_START) / PAGE_SIZE
}

#[inline(always)]
fn index_to_addr(index: usize) -> usize {
    assert!(index < FRAME_COUNT, "frame index out of bounds: {index}");
    RAM_START + index * PAGE_SIZE
}

/// Init the Global Memory Allocator,
/// return statistics.
pub fn init(dtb: usize) -> FrameStats {
    let layout = MemoryLayout::detect(dtb);
    ALLOCATOR.lock().init(layout)
}

/// Allocate a zeroed 4 KiB frame and return its physical start address.
pub fn alloc() -> Option<usize> {
    let paddr = ALLOCATOR.lock().alloc_raw()?;

    unsafe {
        core::ptr::write_bytes(paddr as *mut u8, 0, PAGE_SIZE);
    }

    Some(paddr)
}

/// Release one reference to a frame and make it available after the last release.
///
/// # Safety
/// The caller must own a live reference to the frame at `addr` and stop using
/// that reference after this call.
pub unsafe fn free(addr: usize) {
    ALLOCATOR.lock().free(addr);
}

/// Increase the ref count of this frame
pub fn ref_inc(addr: usize) {
    ALLOCATOR.lock().ref_inc(addr)
}

pub fn free_pages() -> usize {
    ALLOCATOR.lock().free_pages
}

/// Run Lab 2 self-tests on the physical frame allocator.
/// Must be called after `init(dtb)` and before `timer::init()`.
pub fn self_test() {
    let initial_free = free_pages();
    assert!(initial_free > 1, "not enough free frames for self-test");

    let free_start = page_align_up(core::ptr::addr_of!(__bss_end) as usize).max(RAM_START);
    let dtb_reserved = ALLOCATOR.lock().dtb_reserved.clone();

    // 1. Basic allocation, alignment, reserved-region avoidance, and zeroing
    let p1 = alloc().expect("first alloc failed");
    let p2 = alloc().expect("second alloc failed");
    assert_ne!(p1, p2);
    for paddr in [p1, p2] {
        assert!(paddr & PAGE_MASK == 0, "frame {paddr:#x} not 4 KiB aligned");
        assert!(
            (free_start..RAM_END).contains(&paddr),
            "frame {paddr:#x} overlaps OpenSBI or kernel image"
        );
        assert!(
            !dtb_reserved.contains(&paddr),
            "frame {paddr:#x} overlaps DTB reserved range"
        );
    }
    assert_eq!(free_pages(), initial_free - 2);

    for i in 0..100 {
        let byte = unsafe { (p1 as *const u8).add(i).read() };
        assert_eq!(byte, 0, "p1 not zeroed at byte {i}");
    }
    for i in 0..PAGE_SIZE {
        let byte = unsafe { (p2 as *const u8).add(i).read() };
        assert_eq!(byte, 0, "p2 not zeroed at byte {i}");
    }

    unsafe { free(p2) };
    assert_eq!(free_pages(), initial_free - 1);

    // 2. Dirty write, ref_inc, double-release semantics, and re-zeroing
    unsafe { core::ptr::write_bytes(p1 as *mut u8, 0xA5, PAGE_SIZE) };
    ref_inc(p1);
    unsafe { free(p1) };
    assert_eq!(free_pages(), initial_free - 1);

    let other = alloc().expect("alloc while p1 still referenced failed");
    assert_ne!(other, p1, "allocator reused frame with active reference");
    unsafe { free(other) };

    unsafe { free(p1) };
    assert_eq!(free_pages(), initial_free);

    let p3 = alloc().expect("realloc after free failed");
    assert_eq!(p3, p1);
    for i in 0..PAGE_SIZE {
        let byte = unsafe { (p3 as *const u8).add(i).read() };
        assert_eq!(byte, 0, "reallocated frame not zeroed at byte {i}");
    }
    unsafe { free(p3) };
    assert_eq!(free_pages(), initial_free);

    // 3. Exhaustion & full recovery via intrusive list (avoids 16 KiB boot stack overflow)
    let mut head: usize = 0;
    let mut allocated: usize = 0;
    while let Some(paddr) = alloc() {
        assert!(paddr & PAGE_MASK == 0, "frame {paddr:#x} not 4 KiB aligned");
        assert!(
            (free_start..RAM_END).contains(&paddr),
            "frame {paddr:#x} overlaps OpenSBI or kernel image"
        );
        assert!(
            !dtb_reserved.contains(&paddr),
            "frame {paddr:#x} overlaps DTB reserved range"
        );
        let first_word = unsafe { (paddr as *const usize).read() };
        assert_eq!(first_word, 0, "exhaustion frame {paddr:#x} not zeroed");

        unsafe { (paddr as *mut usize).write(head) };
        head = paddr;
        allocated += 1;
    }
    assert_eq!(allocated, initial_free);
    assert_eq!(free_pages(), 0);
    assert!(alloc().is_none());

    let mut freed: usize = 0;
    while head != 0 {
        let next = unsafe { (head as *const usize).read() };
        unsafe { free(head) };
        head = next;
        freed += 1;
    }
    assert_eq!(freed, allocated);
    assert_eq!(free_pages(), initial_free);

    // 4. Post-exhaustion re-zeroing sanity
    let p_after = alloc().expect("post-exhaustion alloc failed");
    assert_eq!(
        unsafe { (p_after as *const usize).read() },
        0,
        "post-exhaustion frame still contains intrusive-list pointer"
    );
    unsafe { free(p_after) };
    assert_eq!(free_pages(), initial_free);
}

#[inline(always)]
const fn page_align_down(addr: usize) -> usize {
    addr & !(PAGE_MASK)
}

#[inline(always)]
const fn page_align_up(addr: usize) -> usize {
    (addr + PAGE_MASK) & !(PAGE_MASK)
}
