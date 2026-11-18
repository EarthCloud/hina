//! Hardcoded QEMU virt board information.
//! This is enough for M0. Device tree can replace this table later.

pub const MEMORY_START: usize = 0x8000_0000;
pub const MEMORY_SIZE: usize = 128 << 20;
pub const MEMORY_END: usize = MEMORY_START + MEMORY_SIZE;

pub const CPUS: [u32; 4] = [0, 1, 2, 3];
pub const TIMEBASE_FREQUENCY: u64 = 10_000_000;

pub const UART_BASE: usize = 0x1000_0000;
pub const UART_SIZE: usize = 0x100;
pub const UART_IRQ: u32 = 10;

pub const PLIC_BASE: usize = 0x0c00_0000;
pub const PLIC_SIZE: usize = 0x60_0000;

pub const VIRTIO_BASE: usize = 0x1000_1000;
pub const VIRTIO_SIZE: usize = 0x1000;
pub const VIRTIO_COUNT: usize = 8;
