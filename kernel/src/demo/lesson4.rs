/*
 * Contains demos for coroutines and threads.
 *
 * Author: Michael Schoetter, Heinrich Heine University Duesseldorf
 *         Fabian Ruhland, Heinrich Heine University Duesseldorf, 2026-01-15
 * License: GPLv3
 */

use alloc::vec::Vec;
use core::fmt::Display;
use crate::coroutine::coroutine::Coroutine;
use crate::demo::lesson2::speaker_demo;
use crate::device::pit::{self, system_time};
use crate::device::terminal::terminal;
use crate::library::once::Once;
use crate::thread::scheduler::scheduler;
use crate::thread::thread::Thread;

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
    println!("Three coroutines explicitly switch after each counter update.");
    println!("Reboot the system to return to the menu.\n");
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

static THREADS: usize = 5;
static INTERVAL: usize = 100;

static KILLS_THREAD: Once<Vec<(usize, usize, usize, bool, usize)>> = Once::new();

/// A demo function showcasing threads.
/// It starts THREADS threads, each incrementing a counter and printing it to the terminal in an endless loop.
/// The threads yield the CPU to the next thread after each print.
/// Each thread also kills its successor after a certain number of iterations, then the root thread finally exits itself.
pub fn cooperative_multithreading_demo() {
    let mut threads: Vec<_> = (1..THREADS)
          .map(|_| Thread::new(killer_thread_entry))
          .collect();

    threads.push(Thread::new(happy_thread_entry));

    let kills: Vec<_>  = threads
        .windows(2)
        .enumerate()
        .map(|(index, pair)| (
            pair[0].id(),
            pair[1].id(),
            (THREADS - index - 1) * INTERVAL,
            index == 0,
            INTERVAL))
        .collect();

    KILLS_THREAD.init(|| kills);

    for thread in threads { scheduler().ready(thread); }

    println!("Cooperative Multithreading Demo:");
    println!("Five threads switch only when they explicitly yield the CPU.");
    println!("They terminate one another in sequence.");
    println!("Reboot the system to return to the menu.\n");
    scheduler().schedule();
}

fn happy_thread_entry() {
    let mut counter = 0;
    let tid = scheduler().get_active_tid();

    loop {
        counter += 1;
        print_current_counter(counter, tid);
        scheduler().yield_cpu();
    }
}

fn killer_thread_entry() {
    let mut counter = 0;
    let tid = scheduler().get_active_tid();
    let (_, to_kill_id, kill_at, exit_after_kill, exit_delay) = KILLS_THREAD
          .get()
          .expect("Kill mapping is not initialized")
          .iter()
          .find(|v| v.0 == tid)
          .expect("Killer thread has no target");

    loop {
        if counter == *kill_at {
            scheduler().kill(*to_kill_id);
        }
        if *exit_after_kill && counter == *kill_at + *exit_delay {
            scheduler().exit();
        }

        counter += 1;
        print_current_counter(counter, tid);

        scheduler().yield_cpu();
    }
}

static PREEMPTIVE_COUNTER_LIMIT: usize = 20000;
static PREEMPTIVE_WAIT_MS: usize = 0;

/// A demo for preemptive multithreading.
/// It runs multiple counter threads without explicit yields and an additional thread that plays melodies.
/// Counter threads wait after each output and terminate naturally after reaching a fixed limit.
pub fn preemptive_multithreading_demo() {
    let scheduler = scheduler();

    for _ in 1..THREADS {
        scheduler.ready(Thread::new(preemptive_counter_entry));
    }
    scheduler.ready(Thread::new(speaker_demo));

    println!("Preemptive Multithreading Demo:");
    println!("Four counter threads rely on 10 ms PIT preemption while another plays audio.");
    println!("The counter threads never explicitly yield the CPU.");
    println!("Reboot the system to return to the menu.\n");
    scheduler.schedule();
}

/// Count without explicitly yielding the CPU, relying on PIT-based preemption for thread switches.
fn preemptive_counter_entry() {
    let tid = scheduler().get_active_tid();
    let start = system_time();

    for counter in 1..=PREEMPTIVE_COUNTER_LIMIT {
        print_current_counter(counter, tid);
        pit::wait(PREEMPTIVE_WAIT_MS);
    }

    let end = system_time();

    print_current_counter(
        format_args!(
            "{} (Finished after {}ms)",
            PREEMPTIVE_COUNTER_LIMIT,
            end - start
        ),
        tid);
}

// Helpers

fn print_current_counter(value: impl Display, tid: usize) {
    let mut terminal = terminal().lock();
    terminal.set_pos(5, 5 + tid);
    print_terminal!(
        &mut terminal,
        "Thread {}: {}",
        tid,
        value
    );
}
