use crate::{
    mm::memory::PAGE_SIZE,
    platform::qemu_virt::{MEMORY_END, MEMORY_START},
};

const WORD_BITS: usize = Word::BITS as usize;
pub(super) const FRAME_COUNT: usize = (MEMORY_END - MEMORY_START) / PAGE_SIZE;
pub(super) const BITMAP_WORDS: usize = FRAME_COUNT.div_ceil(WORD_BITS);

type Word = u64;

pub(super) struct BitMap {
    words: [Word; BITMAP_WORDS],
}

impl BitMap {
    pub(super) const fn new_reserved() -> Self {
        Self {
            words: [Word::MAX; BITMAP_WORDS],
        }
    }

    pub(super) fn is_set(&self, index: usize) -> bool {
        let (word_index, mask) = Self::position(index);
        self.words[word_index] & mask != 0
    }

    pub(super) fn set(&mut self, index: usize) {
        let (word_index, mask) = Self::position(index);
        self.words[word_index] |= mask;
    }

    pub(super) fn clear(&mut self, index: usize) {
        let (word_index, mask) = Self::position(index);
        self.words[word_index] &= !mask;
    }

    /// Add circular wrapping to free-space scanning,
    /// with the memory allocator caching the position of the previous allocation.
    pub(super) fn find_free_from(&self, start_word: usize) -> Option<usize> {
        let start = start_word % BITMAP_WORDS;
        // Start at start, and scan back to 0..start
        for offset in 0..BITMAP_WORDS {
            let word_index = (start + offset) % BITMAP_WORDS;
            let free = !self.words[word_index];
            if free != 0 {
                let bit = free.trailing_zeros() as usize;
                return Some(word_index * WORD_BITS + bit);
            }
        }
        None
    }

    fn position(index: usize) -> (usize, Word) {
        // Keep padding bits in the last word reserved.
        assert!(index < FRAME_COUNT);
        (index / WORD_BITS, 1 << (index % WORD_BITS))
    }
}
