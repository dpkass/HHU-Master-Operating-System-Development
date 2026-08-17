/*
 * Contains the function run in the idle thread.
 * It releases resources owned by terminated threads and yields to the scheduler.
 * Its purpose is to ensure that there is always a thread to run and that deferred cleanup occurs.
 *
 * Author: Michael Schoettner, Heinrich Heine University Duesseldorf, 2023-05-15
 *         Fabian Ruhland, Heinrich Heine University Dusseldorf, 2026-01-15
 * License: GPLv3
 */

use crate::thread::scheduler::scheduler;

/// Clean up terminated threads and yield to the scheduler in an endless loop.
/// Running this in its own thread ensures that the scheduler always has a runnable thread.
pub fn idle_thread() {
    loop {
        scheduler().cleanup_terminated_threads();
        scheduler().yield_cpu();
    }
}
