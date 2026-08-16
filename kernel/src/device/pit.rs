/*
 * A driver for the programmable interval timer (PIT).
 *
 * Author: Michael Schoettner, Heinrich Heine University Duesseldorf, 2023-06-15
 *         Fabian Ruhland, Heinrich Heine University Duesseldorf, 2026-01-15
 * License: GPLv3
 */

use alloc::boxed::Box;
use core::sync::atomic::{AtomicUsize, Ordering};
use crate::device::cpu::IoPort;
use crate::device::{framebuffer, terminal};
use crate::device::pic::{Irq, PIC};
use crate::device::terminal::framebuffer;
use crate::interrupt;
use crate::interrupt::dispatcher::{IntVectors, InterruptVector};
use crate::interrupt::isr::ISR;
use crate::library::once::Once;
use crate::thread::scheduler::scheduler;

/// Get the current system time in milliseconds.
pub fn system_time() -> usize {
    SYSTEM_TIME.load(core::sync::atomic::Ordering::Relaxed)
}

/// Wait for a specified number of milliseconds using the system time.
pub fn wait(ms: usize) {
    let start_time = system_time();
    while system_time() - start_time < ms {
        scheduler().yield_cpu();
    }
}

#[repr(u16)]
/// I/O port addresses for the PIT.
enum PitRegister {
    Control = 0x43,
    Data = 0x40
}

/// Frequency of the timer in Hz
const TIMER_FREQUENCY: usize = 1193182;

/// Nanoseconds that pass per timer tick
const NANOSECONDS_PER_TICK: usize = 1_000_000_000 / TIMER_FREQUENCY;

/// The interval at which the timer should generate interrupts (1 ms).
const TIMER_INTERRUPT_INTERVAL_MS: usize = 1;

/// The interval at which the thread should be switched.
const THREAD_INTERRUPT_INTERVAL_MS: usize = 10;

/// The interrupt interval at which ready threads should receive a priority boost.
const THREAD_AGING_INTERRUPT_INTERVAL_MS: usize = 100;

/// Global timer instance
static TIMER: Once<Timer> = Once::new();

/// System time in milliseconds.
/// This variable is updated by the timer interrupt service routine.
static SYSTEM_TIME: AtomicUsize = AtomicUsize::new(0);

/// Characters used for the spinner animation.
static SPINNER_CHARS: &[char] = &['|', '/', '-', '\\'];
static SPINNER_CYCLE_MS: usize = 1000;

/// Register the timer interrupt handler.
pub fn plugin() {
    let mut timer = Timer::new();
    timer.set_interrupt_interval(TIMER_INTERRUPT_INTERVAL_MS);
    TIMER.init(|| timer);

    PIC.lock().allow(Irq::Timer);
    let isr = TimerISR { interval_ms: TIMER_INTERRUPT_INTERVAL_MS };
    IntVectors::register(InterruptVector::Pit, Box::new(isr));
}

/// Represents the programmable interval timer.
struct Timer {
    control_port: IoPort,
    data_port0: IoPort
}

/// The timer interrupt service routine.
struct TimerISR {
    interval_ms: usize,
}

impl ISR for TimerISR {
    /// Handle the timer interrupt.
    /// This function updates the system time and triggers a context switch every 10 ms.
    fn trigger(&self) {
        SYSTEM_TIME.fetch_add(self.interval_ms, Ordering::Relaxed);

        let time = system_time();

        if let Some(mut framebuffer) = framebuffer().try_lock() {
            let index = (time % SPINNER_CYCLE_MS) * SPINNER_CHARS.len() / SPINNER_CYCLE_MS;
            let spinner_char = SPINNER_CHARS[index];
            let x = framebuffer.width - framebuffer::CHAR_WIDTH;
            framebuffer.draw_char(
                spinner_char, x, 0,
                terminal::DEFAULT_FG_COLOR,
                terminal::DEFAULT_BG_COLOR,
            );
        }

        if time % THREAD_AGING_INTERRUPT_INTERVAL_MS == 0 {
            scheduler().age_ready_threads();
        }

        if time % THREAD_INTERRUPT_INTERVAL_MS == 0 {
            scheduler().wake_due_threads();
            unsafe { interrupt::dispatcher::unlock_int_vectors(); }
            scheduler().yield_cpu();
        }
    }
}

impl Timer {
    /// Create a new Timer instance.
    pub const fn new() -> Timer {
        Timer {
            control_port: IoPort::new(PitRegister::Control as u16),
            data_port0: IoPort::new(PitRegister::Data as u16)
        }
    }

    /// Set the timer interrupt interval in milliseconds.
    pub fn set_interrupt_interval(&mut self, interval_ms: usize) {
        let divisor = u16::try_from(TIMER_FREQUENCY * interval_ms / 1000)
            .expect("PIT interrupt interval is too large for the 16-bit counter");

        unsafe {
            self.control_port.outb(0b00_11_011_0);
            self.data_port0.outb(divisor as u8);
            self.data_port0.outb((divisor >> 8) as u8);
        }
    }
}
