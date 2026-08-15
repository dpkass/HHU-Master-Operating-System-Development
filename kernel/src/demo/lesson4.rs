/*
 * Contains demos for coroutines and threads.
 *
 * Author: Michael Schoetter, Heinrich Heine University Duesseldorf
 *         Fabian Ruhland, Heinrich Heine University Duesseldorf, 2026-01-15
 * License: GPLv3
 */
use crate::coroutine::coroutine::Coroutine;
use crate::device::terminal::terminal;
use crate::thread::scheduler::scheduler;
use crate::thread::thread::Thread;
use log::info;

/// A demo function showcasing coroutines.
/// It starts three coroutines, each incrementing a counter and printing it to the terminal in an endless loop.
/// The coroutines switch to the next coroutine after each print.
pub fn coroutine_demo() {
    let mut co1 = Coroutine::new(coroutine_loop);
    let mut co2 = Coroutine::new(coroutine_loop);
    let mut co3 = Coroutine::new(coroutine_loop);

    co1.set_next(&mut co2);
    co2.set_next(&mut co3);
    co3.set_next(&mut co1);

    println!("Coroutine Demo:");
    println!("This demo cannot be exited. Please reboot the system to get back to the menu.");
    co1.start();
}

/// The function executed by each coroutine in the coroutine demo.
/// It increments a counter and prints it to the terminal in an endless loop,
/// switching to the next coroutine after each print.
fn coroutine_loop(coroutine: &mut Coroutine) {
    let mut counter = 0u16;

    loop {
        counter += 1;

        let mut terminal = terminal().lock();
        terminal.set_pos(5, 5 + coroutine.id());
        print_terminal!(
            &mut terminal,
            "Coroutine {}: {}",
            coroutine.id(),
            counter
        );
        drop(terminal);

        coroutine.switch();
    }
}

/// A demo function showcasing threads.
/// It starts three threads, each incrementing a counter and printing it to the terminal in an endless loop.
/// The threads yield the CPU to the next thread after each print.
/// The first thread also kills the other two threads after a certain number of iterations and finally exits itself, ending the demo.
pub fn thread_demo() {
    todo!("lesson4::thread_demo() is not implemented yet.");
}

/// The function executed by each thread in the thread demo.
/// It increments a counter and prints it to the terminal in an endless loop,
/// yielding the CPU to the next thread after each print.
fn thread_entry() {
    todo!("lesson4::thread_entry() is not implemented yet.");
}
