use crate::{
    mm::memory::PAGE_SIZE,
    platform::qemu_virt::{MEMORY_END, MEMORY_START},
};

const WORD_BITS: usize = Word::BITS as usize;
const FRAME_COUNT: usize = (MEMORY_END - MEMORY_START) / PAGE_SIZE;
const BITMAP_WORDS: usize = FRAME_COUNT.div_ceil(WORD_BITS);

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

    pub(super) fn find_free(&self) -> Option<usize> {
        for (word_index, &word) in self.words.iter().enumerate() {
            let free = !word;
            if free != 0 {
                let offset = free.trailing_zeros() as usize;
                return Some(word_index * WORD_BITS + offset);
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
