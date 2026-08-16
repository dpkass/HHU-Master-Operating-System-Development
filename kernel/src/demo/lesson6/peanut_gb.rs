/*
 * Frontend for the Peanut-GB emulator.
 * ROMs are loaded from the filesystem, and the Game Boy screen is rendered to the framebuffer.
 *
 * Author: Fabian Ruhland, Heinrich Heine University Duesseldorf, 2026-04-01
 * License: GPLv3
 */

use alloc::vec::Vec;
use alloc::vec;
use core::ffi::{c_char, c_int, c_size_t, c_void};
use core::slice;
use log::{error, warn};
use crate::device::key::Scancode;
use crate::device::keyboard::keyboard_buffer;
use crate::device::pit::{system_time, wait};
use crate::device::serial::COM3;
use crate::filesystem::tarfs::filesystem;
use crate::library::once::Once;
use crate::device::terminal::framebuffer;
use crate::library::spinlock::Spinlock;

unsafe extern "C" {
    /// Get the size of the `gb_s` structure (implemented in `peanut-gb.c`).
    /// This struct holds the entire state of the emulated Game Boy.
    /// Since we do not have a Rust binding for this, we use a C function to get the size.
    fn gb_size() -> c_int;

    /// Get a pointer to the joypad state in the `gb_s` structure (implemented in `peanut-gb.c`).
    /// The joypad state is a single byte where each bit represents a button state.
    /// If no button is pressed, all bits are set to 1 (0xff).
    /// The buttons are represented by the `JoypadButton` enum.
    fn gb_get_joypad_ptr(gb: *mut c_void) -> *mut u8;

    /// Initialization function for the PeanutGB emulator.
    /// The `gb` parameter must point to block of memory large enough to hold the `gb_s` structure.
    /// The size of this structure can be obtained by calling `gb_size()`.
    /// The `priv_data` parameter can be used to pass additional data to the emulator,
    /// but is currently unused in this implementation.
    /// The other parameters are function pointers and crucial for the emulator to function.
    fn gb_init(gb: *mut c_void,
               gb_rom_read: unsafe extern "C" fn(*mut c_void, u32) -> u8,
               gb_cart_ram_read: unsafe extern "C" fn(*mut c_void, u32) -> u8,
               gb_cart_ram_write: unsafe extern "C" fn(*mut c_void, u32, u8),
               gb_error: unsafe extern "C" fn(*mut c_void, i32, u16),
               priv_data: *const c_void) -> c_int;

    /// Initialize the LCD of the PeanutGB emulator.
    /// This function must be called after the emulator has been initialized.
    /// If this function is not called, the emulator will work, but not render any graphics.
    fn gb_init_lcd(gb: *mut c_void, lcd_draw_line: *const c_void);

    /// Run a single frame of the PeanutGB emulator.
    /// This function must be called in a loop to run the emulator.
    /// To maintain a stable frame rate, the caller should measure the time taken by this function
    /// and sleep for the remaining time to achieve the desired frame rate.
    /// Otherwise, the emulator will run as fast as possible.
    fn gb_run_frame(gb: *mut c_void);

    /// Get the name of the ROM currently loaded in the PeanutGB emulator.
    /// The name is returned as a C string (null-terminated).
    fn gb_get_rom_name(gb: *mut c_void, title_str: *const c_char) -> *const c_char;

    /// Get the RAM size of the currently loaded ROM in the PeanutGB emulator.
    /// The RAM size is written to the given pointer `ram_size`.
    /// A return value of 0 indicates success.
    fn gb_get_save_size_s(gb: *mut c_void, ram_size: *mut c_size_t) -> c_int;
}

/// Bitmask for the joypad buttons. See `gb_get_joypad_ptr` for more details.
#[repr(u8)]
enum JoypadButton {
    A = 0x01,
    B = 0x02,
    Select = 0x04,
    Start = 0x08,
    Right = 0x10,
    Left = 0x20,
    Up = 0x40,
    Down = 0x80,
}

/// Error codes used in `gb_error`.
#[derive(Debug, PartialEq)]
enum GbError {
    UnknownError = 0,
    InvalidOpcode = 1,
    InvalidRead = 2,
    InvalidWrite = 3,
}

impl TryFrom<c_int> for GbError {
    type Error = ();

    fn try_from(value: c_int) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(GbError::UnknownError),
            1 => Ok(GbError::InvalidOpcode),
            2 => Ok(GbError::InvalidRead),
            3 => Ok(GbError::InvalidWrite),
            _ => Err(())
        }
    }
}

/// Error codes used in `gb_init`.
#[derive(Debug, PartialEq)]
enum GbInitError {
    NoError = 0,
    CartridgeUnsupported,
    InvalidChecksum,
    UnknownError = 0xff
}

impl TryFrom<c_int> for GbInitError {
    type Error = ();

    fn try_from(value: c_int) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(GbInitError::NoError),
            1 => Ok(GbInitError::CartridgeUnsupported),
            2 => Ok(GbInitError::InvalidChecksum),
            3 => Ok(GbInitError::UnknownError),
            _ => Err(())
        }
    }
}

/// The target frame rate for the emulator.
/// The original Game Boy runs at 60 frames per second.
/// Increasing this value will make the emulator run faster,
/// decreasing it will make the emulator run slower.
const TARGET_FRAME_RATE: usize = 60;

/// The number of milliseconds per frame at the target frame rate.
const MS_PER_FRAME: usize = 1000 / TARGET_FRAME_RATE;

/// The original Game Boy screen resolution (160x144 pixels).
const GB_SCREEN_RES: (usize, usize) = (160, 144);

/// The color palette used for rendering.
/// The Game Boy supports 4 shades of gray, represented as 32-bit ARGB colors in this array.
static PALETTE: &[u32] = &[
    0xe0f8d0, // White
    0x88c070, // Light Gray
    0x346856, // Dark Gray
    0x081820, // Black
];

/// The ROM file to be played by the emulator.
static ROM: Once<Vec<u8>> = Once::new();

static RAM: Spinlock<Vec<u8>> = Spinlock::new(Vec::new());

/// Read a byte from the ROM file at the offset specified by `addr`.
/// This is a callback function for the PeanutGB emulator.
unsafe extern "C" fn gb_rom_read(_gb: *mut c_void, addr: u32) -> u8 {
    ROM.get().unwrap()[addr as usize]
}

/// Read a byte from the save RAM at the offset specified by `addr`.
/// This is a callback function for the PeanutGB emulator.
///
/// This is mostly needed for save game support and part of an optional assignment.
unsafe extern "C" fn gb_cart_ram_read(_gb: *mut c_void, addr: u32) -> u8 {
    RAM.lock()[addr as usize]
}

/// Write a byte to the save RAM at the offset specified by `addr`.
/// This is a callback function for the PeanutGB emulator.
///
/// This is mostly needed for save game support and part of an optional assignment.
unsafe extern "C" fn gb_cart_ram_write(_gb: *mut c_void, addr: u32, val: u8) {
    RAM.lock()[addr as usize] = val;
}

static SCREEN_SIZE_MULTIPLIER: usize = 4;
static SCALED_GB_SCREEN_RES: (usize, usize) = (
    GB_SCREEN_RES.0 * SCREEN_SIZE_MULTIPLIER,
    GB_SCREEN_RES.1 * SCREEN_SIZE_MULTIPLIER,
);

/// Draw a line of pixels from the Game Boy screen to the framebuffer.
/// The buffer pointed to by `pixels` contains the pixel data for the line.
/// Each pixel is represented by a single byte, whose first two bits represent the color index.
/// The other bits are used for Game Boy Color emulation, but are ignored in this implementation.
unsafe extern "C" fn lcd_draw_line(_gb: *mut c_void, pixels: *const u8, line: u8) {
    let line = line as usize * SCREEN_SIZE_MULTIPLIER;
    let pixels = unsafe { slice::from_raw_parts(pixels, GB_SCREEN_RES.0) };

    let mut framebuffer = framebuffer().lock();
    let offset_x = (framebuffer.width - SCALED_GB_SCREEN_RES.0) / 2;
    let offset_y = (framebuffer.height - SCALED_GB_SCREEN_RES.1) / 2;

    for (x, pixel) in pixels.iter().enumerate() {
        let x = x * SCREEN_SIZE_MULTIPLIER;
        let color_index = pixel & 0b11;
        let color = PALETTE[color_index as usize];

        for i in 0..SCREEN_SIZE_MULTIPLIER {
            for j in 0..SCREEN_SIZE_MULTIPLIER {
                framebuffer.draw_pixel(
                    offset_x + x + i,
                    offset_y + line + j,
                    color
                );
            }
        }
    }
}

/// Handle emulation errors.
/// This is a callback function for the PeanutGB emulator.
unsafe extern "C" fn gb_error(_gb: *mut c_void, error: c_int, addr: u16) {
    let error = GbError::try_from(error).unwrap_or(GbError::UnknownError);
    error!("PeanutGB error [{:?}] at address [0x{:0>4x}]!", error, addr);
}

/// Play the given ROM file using the Peanut-GB emulator.
pub fn play(rom_path: &str, save_game_path: Option<&str>) {
    let fs = filesystem();
    let handle = fs.open(rom_path)
        .expect("Failed to open Game Boy ROM");
    let size = fs.size(handle)
        .expect("Failed to determine Game Boy ROM size");
    let mut data = vec![0u8; size];
    fs.read(handle, &mut data)
        .expect("Failed to read Game Boy ROM");
    fs.close(handle)
        .expect("Failed to close Game Boy ROM");

    ROM.init(|| data);

    let gb_size = usize::try_from(unsafe { gb_size() })
        .expect("Peanut-GB returned an invalid state size");
    let mut gb_s = Vec::<u8>::with_capacity(gb_size);
    let gb = gb_s.as_mut_ptr();

    let init = unsafe {
        gb_init(
            gb.cast(),
            gb_rom_read,
            gb_cart_ram_read,
            gb_cart_ram_write,
            gb_error,
            core::ptr::null()
        )
    };

    let init_error = GbInitError::try_from(init).expect("Peanut-GB returned an unknown initialization error");

    if init_error != GbInitError::NoError {
        panic!("Gameboy initialization failed with error {:?}", init_error);
    }

    unsafe { gb_init_lcd(gb.cast(), lcd_draw_line as *const c_void); }

    let mut ram_size: c_size_t = 0;
    let ram_size_code = unsafe { gb_get_save_size_s(gb.cast(), &mut ram_size) };
    if ram_size_code != 0 {
        panic!("Failed to determine Game Boy cartridge RAM size (error code: {})", ram_size_code);
    }

    let mut ram = vec![0u8; ram_size];

    if let Some(path) = save_game_path {
        let handle = fs.open(path).expect("Failed to open Game Boy save file");
        let size = fs
            .size(handle)
            .expect("Failed to determine Game Boy save file size");

        if size != ram_size {
            warn!(
                "Ignoring Game Boy save file with invalid size: expected {} bytes, found {} bytes",
                ram_size,
                size
            );
        } else if !ram.is_empty() {
            fs.read(handle, &mut ram)
                .expect("Failed to read Game Boy save file");
        }

        fs.close(handle)
            .expect("Failed to close Game Boy save file");
    }

    *RAM.lock() = ram;

    loop {
        if handle_key_events(gb) { break; }

        let start_paint = system_time();
        unsafe { gb_run_frame(gb.cast()); }
        let paint_duration = system_time() - start_paint;

        wait(MS_PER_FRAME.saturating_sub(paint_duration));
    }

    framebuffer().lock().clear();
    println!("Game closed, saving...");

    let mut com3 = COM3.lock();
    for byte in RAM.lock().get(..ram_size).unwrap() {
        com3.write_byte(*byte);
    }
    println!("Game saved")
}

/// Process pending keyboard events and update the emulated joypad state.
/// Returns `true` when the user presses Escape to exit the emulator.
fn handle_key_events(gb: *mut u8) -> bool {
    while let Some(key_event) = keyboard_buffer().pop_key_event() {
        if let Some(code) = key_event.scancode() {
            unsafe {
                let button_state = gb_get_joypad_ptr(gb.cast());

                let bit = match code {
                    Scancode::A => JoypadButton::A as u8,
                    Scancode::S => JoypadButton::B as u8,
                    Scancode::Enter => JoypadButton::Select as u8,
                    Scancode::Space => JoypadButton::Start as u8,
                    Scancode::Up => JoypadButton::Up as u8,
                    Scancode::Down => JoypadButton::Down as u8,
                    Scancode::Left => JoypadButton::Left as u8,
                    Scancode::Right => JoypadButton::Right as u8,
                    Scancode::Escape if key_event.pressed() => return true,
                    _ => 0
                };

                if key_event.pressed() {
                    *button_state &= !bit;
                } else {
                    *button_state |= bit;
                }
            };
        }
    }

    false
}
