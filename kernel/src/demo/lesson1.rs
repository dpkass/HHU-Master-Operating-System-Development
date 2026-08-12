/*
 * Contains demos for text output and keyboard input.
 *
 * Author: Michael Schoetter, Heinrich Heine University Duesseldorf
 *         Fabian Ruhland, Heinrich Heine University Duesseldorf, 2026-01-14
 * License: GPLv3
 */

use crate::device::terminal::terminal;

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
    todo!("lesson1::keyboard_demo() not implemented yet");
}
