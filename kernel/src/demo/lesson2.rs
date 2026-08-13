/*
 * Contains a demo for heap allocations.
 *
 * Author: Michael Schoetter, Heinrich Heine University Duesseldorf
 *         Fabian Ruhland, Heinrich Heine University Duesseldorf, 2026-01-14
 * License: GPLv3
 */

use crate::allocator;
use crate::device::speaker;
use alloc::boxed::Box;
use alloc::vec::Vec;

/// A simple heap demo, allocating and freeing memory on the heap.
/// The allocator state is dumped before and after each operation.
pub fn heap_demo() {
    allocator::global::dump_free_list();
    log::info!("Allocating Box");
    let num = Box::new(42);
    allocator::global::dump_free_list();
    log::info!("Allocating empty vec");
    let mut vec1 = Vec::new();
    allocator::global::dump_free_list();
    log::info!("Pushing 128 nums to empty vec");
    for i in 0..128 {
        vec1.push(i);
    }
    allocator::global::dump_free_list();
    log::info!("Freeing Box");
    drop(num);
    allocator::global::dump_free_list();
    log::info!("Initializing vec with {} capacity", 1 << 15);
    let vec2 = Vec::<i32>::with_capacity(1 << 15);
    allocator::global::dump_free_list();
    log::info!("Dropping vec1");
    drop(vec1);
    allocator::global::dump_free_list();
    log::info!("Dropping vec2");
    drop(vec2);
    allocator::global::dump_free_list();
}

/// A demo that plays songs via the PC speaker.
pub fn speaker_demo() {
    speaker::tetris();
    speaker::aerodynamic();
}
