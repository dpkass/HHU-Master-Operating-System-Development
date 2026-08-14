/*
 * Contains demos for text output and keyboard input.
 *
 * Author: Michael Schoetter, Heinrich Heine University Duesseldorf
 *         Fabian Ruhland, Heinrich Heine University Duesseldorf, 2026-01-14
 * License: GPLv3
 */

use crate::device::key::Scancode;
use crate::device::keyboard::keyboard_buffer;

/// A simple text demo, displaying formatted numbers.
pub fn text_demo() {
    println!("Text Demo:");
    println!("");
    println!("| dec | hex | bin   |");
    println!("|-----|-----|-------|");
    for i in 0..17 {
        println!("| {0:>3} | {0:>3x} | {0:>5b} |", i);
    }
}

/// A simple keyboard demo, displaying the events of key presses and releases.
pub fn keyboard_demo() {
    println!("Keyboard Demo:");
    println!("Press keys on your keyboard. Press 'Esc' to exit the demo.");

    let keyboard = keyboard_buffer();

    loop {
        let event = keyboard.poll_key_event();
        if event.scancode() == Some(Scancode::Escape) && event.pressed() {
            break;
        }
        println!("{:?}", event);
    }
}
