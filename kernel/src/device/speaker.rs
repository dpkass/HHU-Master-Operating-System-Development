/*
 * Play beep sounds via the classic PC speaker.
 * The initial implementation programs the PIT directly.
 * Once we have an interrupt-based driver for the PIT,
 * we can simplify the PC speaker code to rely on the global system time instead.
 *
 * Author: Michael Schoetter, Heinrich Heine University Duesseldorf, 2016-09-22
 *         Fabian Ruhland, Heinrich Heine University Duesseldorf, 2026-03-18
 * License: GPLv3
 */

use crate::device::cpu::IoPort;
use crate::device::pit;
use crate::library::spinlock::Spinlock;

pub static SPEAKER: Spinlock<Speaker> = Spinlock::new(Speaker::new());

/// Driver struct for the PC speaker.
pub struct Speaker {
    pit_ctrl_port: IoPort,
    pit_data2_port: IoPort,
    ppi_port: IoPort,
}

// Frequency of musical notes
// (Our OS does not really support floating point, so we convert the numbers to usize)
pub const C0: usize = 130.81 as usize;
pub const C0X: usize = 138.59 as usize;
pub const D0: usize = 146.83 as usize;
pub const D0X: usize = 155.56 as usize;
pub const E0: usize = 164.81 as usize;
pub const F0: usize = 174.61 as usize;
pub const F0X: usize = 185.00 as usize;
pub const G0: usize = 196.00 as usize;
pub const G0X: usize = 207.65 as usize;
pub const A0: usize = 220.00 as usize;
pub const A0X: usize = 233.08 as usize;
pub const B0: usize = 246.94 as usize;

pub const C1: usize = 261.63 as usize;
pub const C1X: usize = 277.18 as usize;
pub const D1: usize = 293.66 as usize;
pub const D1X: usize = 311.13 as usize;
pub const E1: usize = 329.63 as usize;
pub const F1: usize = 349.23 as usize;
pub const F1X: usize = 369.99 as usize;
pub const G1: usize = 391.00 as usize;
pub const G1X: usize = 415.30 as usize;
pub const A1: usize = 440.00 as usize;
pub const A1X: usize = 466.16 as usize;
pub const B1: usize = 493.88 as usize;

pub const C2: usize = 523.25 as usize;
pub const C2X: usize = 554.37 as usize;
pub const D2: usize = 587.33 as usize;
pub const D2X: usize = 622.25 as usize;
pub const E2: usize = 659.26 as usize;
pub const F2: usize = 698.46 as usize;
pub const F2X: usize = 739.99 as usize;
pub const G2: usize = 783.99 as usize;
pub const G2X: usize = 830.61 as usize;
pub const A2: usize = 880.00 as usize;
pub const A2X: usize = 923.33 as usize;
pub const B2: usize = 987.77 as usize;
pub const C3: usize = 1046.50 as usize;

#[repr(u16)]
/// I/O port addresses for the PC speaker.
enum SpeakerRegister {
    Data2 = 0x42,
    Control = 0x43,
    PPI = 0x61,
}

/// Base frequency of the PIT (Programmable Interval Timer) in Hz.
const PIT_FREQUENCY: usize = 1193180;

impl Speaker {
    /// Create a new Speaker instance.
    pub const fn new() -> Self {
        Speaker {
            pit_ctrl_port: IoPort::new(SpeakerRegister::Control as u16),
            pit_data2_port: IoPort::new(SpeakerRegister::Data2 as u16),
            ppi_port: IoPort::new(SpeakerRegister::PPI as u16),
        }
    }

    /// Play a specific frequency for a given amount of time (milliseconds).
    pub fn play(&mut self, frequency: usize, duration: usize) {
        let sound_freq_divisor = PIT_FREQUENCY / frequency;

        unsafe {
            self.pit_ctrl_port.outb(0b10_11_011_0);
            self.pit_data2_port.outb((sound_freq_divisor & 0xff) as u8);
            self.pit_data2_port.outb((sound_freq_divisor >> 8) as u8);
        }

        self.on();
        pit::wait(duration);
        self.off();
    }

    /// Turn on the speaker.
    /// The played tone is dependent on counter 2 of the PIT.
    pub fn on(&mut self) {
        unsafe {
            let status = self.ppi_port.inb();
            self.ppi_port.outb(status | 0b11);
        }
    }

    /// Turn off the speaker.
    pub fn off(&mut self) {
        unsafe {
            let status = self.ppi_port.inb();
            self.ppi_port.outb(status & !0b11);
        }
    }
}
