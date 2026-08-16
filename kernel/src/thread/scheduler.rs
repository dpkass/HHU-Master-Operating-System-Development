/*
 * A basic round-robin scheduler for cooperative threads.
 * Priorities are not supported.
 *
 * Author: Michael Schoettner, Heinrich Heine University Duesseldorf, 2023-05-15
 *         Fabian Ruhland, Heinrich Heine University Duesseldorf, 2026-01-15
 * License: GPLv3
 */

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::fmt::Display;
use core::{fmt, ptr};
use crate::allocator;
use crate::device::pit::system_time;
use crate::library::once::Once;
use crate::library::queue::LinkedQueue;
use crate::library::spinlock::{Spinlock, SpinlockGuard};
use crate::thread::idle_thread::idle_thread;
use crate::thread::thread::Thread;

/// Global scheduler instance
static SCHEDULER: Once<Scheduler> = Once::new();

/// Global access to the scheduler.
pub fn scheduler() -> &'static Scheduler {
    SCHEDULER.init(Scheduler::new)
}

/// Unlock the scheduler state.
/// This function is called from assembly code.
/// Usually, the mutex would be unlocked automatically when going out of scope.
/// However, since we switch to a different thread in `yield_cpu()` and `exit()`,
/// the scope is not left and the mutex remains locked.
/// As a workaround, we provide this function to unlock the scheduler manually.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn unlock_scheduler() {
    unsafe {
        scheduler().state.force_unlock();
    }
}

/// The state of the scheduler.
/// It contains the active thread and the ready queue with all other threads.
/// The state is contained in its own struct so that it can be locked via a mutex.
struct SchedulerState {
    initialized: bool,
    active_thread: Option<Box<Thread>>,
    ready_queue: LinkedQueue<Box<Thread>>,
    sleeping_threads: Vec<(usize, Box<Thread>)>,
    terminated_threads: LinkedQueue<Box<Thread>>,
}

/// Represents the scheduler.
/// It is round-robin-based and uses a queue to manage the threads.
pub struct Scheduler {
    state: Spinlock<SchedulerState>,
}

enum CurrentThreadAction {
    Ready,
    SleepUntil(usize),
    Terminate,
}

impl Scheduler {
    /// Create a new scheduler instance with an empty ready queue
    /// and an idle thread as the active thread.
    pub fn new() -> Self {
        let state = SchedulerState {
            initialized: false,
            active_thread: Some(Thread::new(idle_thread)),
            ready_queue: LinkedQueue::new(),
            sleeping_threads: Vec::new(),
            terminated_threads: LinkedQueue::new(),
        };

        Scheduler { state: Spinlock::new(state) }
    }

    /// Get the ID of the currently active thread.
    pub fn get_active_tid(&self) -> usize {
        let state = self.state.lock();

        state.active_thread.as_ref().unwrap().id()
    }

    /// Start the scheduler.
    /// This function must only be called once.
    pub fn schedule(&self) {
        let mut state = self.state.lock();

        state.initialized = true;

        // The active thread is never None, since we must at least have the idle thread.
        state.active_thread.as_mut().unwrap().start();
    }

    /// Register a new thread in the ready queue.
    pub fn ready(&self, thread: Box<Thread>) {
        let mut state = self.state.lock();

        state.ready_queue.enqueue(thread);
    }

    /// Terminate the current (calling) thread and switch to the next one.
    pub fn exit(&self) {
        let mut state = self.state.lock();
        assert!(
            Self::switch_to_next(&mut state, CurrentThreadAction::Terminate),
            "Cannot terminate the active thread without another ready thread"
        );
    }

    /// Yield the CPU and switch to the next thread in the ready queue.
    pub fn yield_cpu(&self) {
        if let Some(mut state) = self.try_lock_active_state() {
            Self::switch_to_next(&mut state, CurrentThreadAction::Ready);
        }
    }

    /// Suspend the active thread for at least the given duration and switch to the next ready thread.
    pub fn sleep(&self, duration_ms: usize) {
        if let Some(mut state) = self.try_lock_active_state() {
            Self::switch_to_next(&mut state, CurrentThreadAction::SleepUntil(system_time() + duration_ms));
        }
    }

    fn switch_to_next(state: &mut SchedulerState, action: CurrentThreadAction) -> bool {
        let Some(mut next) = state.ready_queue.dequeue() else {
           return false;
        };
        let mut current = state.active_thread.take().unwrap();

        let next_ptr = ptr::from_mut(next.as_mut());
        let current_ptr = ptr::from_mut(current.as_mut());

        state.active_thread = Some(next);

        match action {
            CurrentThreadAction::Ready => state.ready_queue.enqueue(current),
            CurrentThreadAction::SleepUntil(wake_time) => state.sleeping_threads.push((wake_time, current)),
            CurrentThreadAction::Terminate => state.terminated_threads.enqueue(current),
        }

        unsafe {
            Thread::switch(current_ptr, next_ptr);
        }

        true
    }

    /// Kill the thread with the given ID by removing it from the ready queue.
    pub fn kill(&self, to_kill_id: usize) {
        let mut state = self.state.lock();

        if state.ready_queue.remove(|t| t.id() == to_kill_id) {
            return;
        }

        if let Some(current) = state.active_thread.as_ref()
            && current.id() == to_kill_id {
            drop(state);
            self.exit();
        }
    }

    /// Remove all terminated threads and release their allocated resources.
    pub fn cleanup_terminated_threads(&self) {
        let mut state = self.state.lock();
        while state.terminated_threads.dequeue().is_some() {}
    }

    /// Move threads whose wake-up time has been reached back into the ready queue.
    pub fn wake_due_threads(&self) {
        let Some(mut state) = self.try_lock_active_state() else {
            return;
        };

        let time = system_time();
        let extracted: Vec<_> = state
            .sleeping_threads
            .extract_if(.., |(wake_time, _)| *wake_time <= time)
            .map(|(_, thread)| thread)
            .collect();

        for thread in extracted {
            state.ready_queue.enqueue(thread);
        }
    }

    fn try_lock_active_state(&self) -> Option<SpinlockGuard<'_, SchedulerState>> {
        self.state.try_lock().filter(|state| {
            state.initialized && !allocator::global::is_allocator_locked()
        })
    }
}

impl Display for Scheduler {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let state = self.state.lock();
        let active = state.active_thread.as_ref().unwrap();

        write!(f, "active: {}, ready: {}", active, state.ready_queue)
    }
}
