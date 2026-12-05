//! Trap entry initialization and trap dispatch.

use core::arch::global_asm;

global_asm!(include_str!("trap.s"));

use crate::csr::SCAUSE_CODE_MASK;
use crate::csr::SCAUSE_INTERRUPT;
use crate::csr::w_stvec;
use crate::println;
use crate::sbi;
use crate::timer::get_ticks;
use crate::timer::set_next;
use crate::timer::tick;

/// Trap frame saved by `trap_entry` in trap.s.
/// Its layout must match the offsets used by trap.s.
#[allow(dead_code)] // constructed by trap_entry in trap.s
#[repr(C)]
pub struct TrapFrame {
    pub x: [usize; 32],
    pub sepc: usize,
    pub sstatus: usize,
    pub scause: usize,
    pub stval: usize,
}

const _: () = assert!(core::mem::size_of::<TrapFrame>() == 288);
const _: () = assert!(core::mem::align_of::<TrapFrame>() >= 8);
const _: () = assert!(core::mem::offset_of!(TrapFrame, sepc) == 256);
const _: () = assert!(core::mem::offset_of!(TrapFrame, sstatus) == 264);
const _: () = assert!(core::mem::offset_of!(TrapFrame, scause) == 272);
const _: () = assert!(core::mem::offset_of!(TrapFrame, stval) == 280);

const TIMER_INTERRUPT_CODE: usize = 5;
const PRINT_EVERY: usize = 10;
const MAX_TICKS: usize = 50;

unsafe extern "C" {
    fn trap_entry();
}

pub fn init() {
    let entry = trap_entry as *const () as usize;
    // In trap.s, trap_entry was aligned with 4 bytes
    // The low 2 bit is mode, direct mode corresponding to 00
    let entry = entry & !0b11;
    w_stvec(entry);
}

#[unsafe(no_mangle)]
pub extern "C" fn trap_panic(scause: usize, sepc: usize, stval: usize, hartid: usize) -> ! {
    println!("[hina] trap");
    println!("scause={scause:#x}");
    println!("sepc={sepc:#x}");
    println!("stval={stval:#x}");
    println!("hartid={hartid}");
    sbi::shutdown()
}

#[unsafe(no_mangle)]
pub extern "C" fn trap_handler(frame: *mut TrapFrame) {
    let frame = unsafe { &*frame };

    let scause = frame.scause;
    let is_interrupt = scause & SCAUSE_INTERRUPT != 0;

    let code = scause & SCAUSE_CODE_MASK;

    if is_interrupt {
        match code {
            TIMER_INTERRUPT_CODE => {
                tick();
                set_next();
                let n = get_ticks();

                if n.is_multiple_of(PRINT_EVERY) {
                    println!("[hina] tick {n}");
                }

                if n >= MAX_TICKS {
                    println!("[hina] timer test done");
                    sbi::shutdown();
                }
            }
            _ => {
                trap_panic(frame.scause, frame.sepc, frame.stval, frame.x[4]);
            }
        }
    } else {
        trap_panic(frame.scause, frame.sepc, frame.stval, frame.x[4]);
    }
}
