#![no_std]
#![no_main]

use core::arch::{asm, global_asm};

use kernel::{
    mm::memory as frame, platform::qemu_virt as board, println, sbi::shutdown, timer, trap,
};

const PROMPT: &str = "[hina]";

global_asm!(include_str!("entry.s"));

#[unsafe(no_mangle)]
pub extern "C" fn rust_main(hart_id: usize, dtb: usize) -> ! {
    trap::init();
    println!("{PROMPT} M0 boot");
    println!("{PROMPT} boot hart: {hart_id}");
    println!("{PROMPT} dtb: {dtb:#018x}");

    println!(
        "{PROMPT} memory: {:#x}..{:#x} ({} MiB)",
        board::MEMORY_START,
        board::MEMORY_END,
        board::MEMORY_SIZE >> 20
    );
    println!(
        "{PROMPT} cpus: 0,1,2,3 (timebase {})",
        board::TIMEBASE_FREQUENCY
    );
    println!(
        "{PROMPT} uart: {:#x} irq {}",
        board::UART_BASE,
        board::UART_IRQ
    );
    println!("{PROMPT} plic: {:#x}", board::PLIC_BASE);
    println!("{PROMPT} virtio-mmio: {} devices", board::VIRTIO_COUNT);

    let stats = frame::init(dtb);
    println!(
        "{PROMPT} frame: total={} free={} reserved={}",
        stats.total, stats.free, stats.reserved
    );
    frame::self_test();
    println!("{PROMPT} frame self-test: ok");

    timer::init();

    loop {
        unsafe { asm!("wfi") }
    }
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    println!("{PROMPT} panic: {info}");
    shutdown();
}
