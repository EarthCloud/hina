//! Single core interrupt lock

use core::{
    cell::UnsafeCell,
    ops::{Deref, DerefMut},
    sync::atomic::{
        AtomicBool,
        Ordering::{Acquire, Release, SeqCst},
        compiler_fence,
    },
};

use crate::csr::{SSTATUS_SIE, r_sstatus, w_sstatus};

/// Disable Interrupt RAII guard,
/// restore previous state when lock dropped
pub struct IrqGuard {
    was_enabled: bool,
}

impl IrqGuard {
    #[inline]
    pub fn new() -> Self {
        let sstatus = r_sstatus();
        let was_enabled = (sstatus & SSTATUS_SIE) != 0;
        if was_enabled {
            w_sstatus(sstatus & !SSTATUS_SIE);
        }
        compiler_fence(SeqCst);
        Self { was_enabled }
    }
}

impl Drop for IrqGuard {
    #[inline]
    fn drop(&mut self) {
        compiler_fence(SeqCst);
        if self.was_enabled {
            w_sstatus(r_sstatus() | SSTATUS_SIE);
        }
    }
}

/// Single-core IRQ-safe mutex
pub struct IrqLock<T> {
    locked: AtomicBool,
    data: UnsafeCell<T>,
}

// On a single-core system,
// mutual exclusion is ensured through interrupt disabling combined with
// reentrancy detection.
unsafe impl<T: Send> Sync for IrqLock<T> {}
unsafe impl<T: Send> Send for IrqLock<T> {}

pub struct IrqLockGuard<'a, T> {
    lock: &'a IrqLock<T>,
    _irq: IrqGuard, // bind lifetime
}

impl<T> IrqLock<T> {
    pub const fn new(data: T) -> Self {
        Self {
            locked: AtomicBool::new(false),
            data: UnsafeCell::new(data),
        }
    }

    pub fn lock(&self) -> IrqLockGuard<'_, T> {
        let irq = IrqGuard::new();
        assert!(
            !self.locked.swap(true, Acquire),
            "reentrant IrqLock::lock() detected"
        );
        IrqLockGuard {
            lock: self,
            _irq: irq,
        }
    }
}

impl<T> Deref for IrqLockGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &Self::Target {
        unsafe { &*self.lock.data.get() }
    }
}

impl<T> DerefMut for IrqLockGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        unsafe { &mut *self.lock.data.get() }
    }
}

impl<T> Drop for IrqLockGuard<'_, T> {
    fn drop(&mut self) {
        self.lock.locked.store(false, Release);
        // Rust guarantees that fields are dropped in the order of declaration.
        // Here, `drop()` is executed first to clear `locked`.
        // Immediately afterwards, the `_irq` field is automatically dropped,
        // thereby restoring interrupts once the lock has been released.
    }
}
