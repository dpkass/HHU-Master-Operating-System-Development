/*
 * A preemptive fixed-priority scheduler with round-robin scheduling within each priority level.
 * It supports sleeping, joining, termination cleanup, and priority aging.
 *
 * Author: Michael Schoettner, Heinrich Heine University Duesseldorf, 2023-05-15
 *         Fabian Ruhland, Heinrich Heine University Duesseldorf, 2026-01-15
 * License: GPLv3
 */

use crate::allocator;
use crate::device::pit::system_time;
use crate::library::once::Once;
use crate::library::queue::LinkedQueue;
use crate::library::spinlock::{Spinlock, SpinlockGuard};
use crate::thread::idle_thread::idle_thread;
use crate::thread::thread::Thread;
use alloc::boxed::Box;
use alloc::collections::BTreeSet;
use alloc::vec::Vec;
use core::fmt::Display;
use core::{fmt, ptr};

/// Number of supported thread priority levels, ranging from 0 to 10.
pub const PRIORITY_LEVELS: u8 = 11;

/// Priority assigned to threads created without an explicit priority.
pub const DEFAULT_PRIORITY: u8 = 5;

/// The interval at which ready threads should receive a priority boost.
const THREAD_AGING_INTERVAL_MS: usize = 100;

/// Global scheduler instance
static SCHEDULER: Once<Scheduler> = Once::new();

/// Global access to the scheduler.
pub fn scheduler() -> &'static Scheduler {
    SCHEDULER.init(Scheduler::new)
}

/// Unlock the scheduler state.
/// This function is called from assembly code.
/// Usually, the spinlock would be unlocked automatically when going out of scope.
/// However, since we switch to a different thread in `yield_cpu()` and `exit()`,
/// the scope is not left and the spinlock remains locked.
/// As a workaround, we provide this function to unlock the scheduler manually.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn unlock_scheduler() {
    unsafe {
        scheduler().state.force_unlock();
    }
}

/// Mutable scheduler state containing active, ready, blocked, and terminated threads.
/// Ready threads are grouped by effective priority, while each thread retains its base priority.
/// The state is contained in its own struct so that it can be protected by a spinlock.
struct SchedulerState {
    initialized: bool,
    last_aging_time: usize,
    active_thread: Option<Box<Thread>>,
    ready_queues: [LinkedQueue<Box<Thread>>; PRIORITY_LEVELS as usize],
    sleeping_threads: Vec<(usize, Box<Thread>)>,
    joining_threads: Vec<(usize, Box<Thread>)>,
    terminated_threads: LinkedQueue<Box<Thread>>,
    known_tids: BTreeSet<usize>,
    terminated_tids: BTreeSet<usize>,
}

/// A fixed-priority scheduler with round-robin scheduling within each priority level.
/// Periodic aging prevents ready threads from starving indefinitely.
pub struct Scheduler {
    state: Spinlock<SchedulerState>,
}

enum CurrentThreadAction {
    Ready,
    SleepUntil(usize),
    Join(usize),
    Terminate,
}

impl Scheduler {
    /// Create a new scheduler instance with empty priority queues
    /// and an idle thread as the active thread.
    pub fn new() -> Self {
        let state = SchedulerState {
            initialized: false,
            last_aging_time: system_time(),
            active_thread: Some(Thread::new_with_priority(idle_thread, 0)),
            ready_queues: core::array::from_fn(|_| LinkedQueue::new()),
            sleeping_threads: Vec::new(),
            joining_threads: Vec::new(),
            terminated_threads: LinkedQueue::new(),
            known_tids: BTreeSet::new(),
            terminated_tids: BTreeSet::new(),
        };

        Scheduler {
            state: Spinlock::new(state),
        }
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

    /// Register a new thread in the ready queue matching its base priority.
    pub fn ready(&self, thread: Box<Thread>) {
        let mut state = self.state.lock();

        state.known_tids.insert(thread.id());
        Self::enqueue(&mut state, thread);
    }

    fn enqueue(state: &mut SchedulerState, thread: Box<Thread>) {
        state.ready_queues[thread.priority() as usize].enqueue(thread);
    }

    /// Terminate the current (calling) thread and switch to the next one.
    pub fn exit(&self) {
        let mut state = self.state.lock();
        assert!(
            Self::switch_to_next(&mut state, CurrentThreadAction::Terminate),
            "Cannot terminate the active thread without another ready thread"
        );
    }

    /// Yield the CPU to the highest-priority ready thread.
    /// Threads at the same priority are selected in round-robin order.
    pub fn yield_cpu(&self) {
        if let Some(mut state) = self.try_lock_active_state() {
            Self::switch_to_next(&mut state, CurrentThreadAction::Ready);
        }
    }

    /// Suspend the active thread for at least the given duration and switch to the next ready thread.
    pub fn sleep(&self, duration_ms: usize) {
        if let Some(mut state) = self.try_lock_active_state() {
            Self::switch_to_next(
                &mut state,
                CurrentThreadAction::SleepUntil(system_time() + duration_ms),
            );
        }
    }

    /// Suspend the active thread until the thread with the given ID terminates.
    /// Return immediately if the target already terminated.
    /// Panic if the target is unknown or is the active thread itself.
    pub fn join(&self, target_tid: usize) {
        if let Some(mut state) = self.try_lock_active_state() {
            let current_tid = state.active_thread.as_ref().unwrap().id();
            if current_tid == target_tid {
                panic!("Thread {} cannot join itself", current_tid);
            }
            if state.terminated_tids.contains(&target_tid) {
                return;
            }
            if !state.known_tids.contains(&target_tid) {
                panic!("Cannot join unknown thread with ID {}", target_tid);
            }

            Self::switch_to_next(&mut state, CurrentThreadAction::Join(target_tid));
        }
    }

    fn switch_to_next(state: &mut SchedulerState, action: CurrentThreadAction) -> bool {
        Self::age_ready_threads_if_due(state);

        let mut current = state.active_thread.take().unwrap();
        let current_id = current.id();
        let current_ptr = ptr::from_mut(current.as_mut());

        match action {
            CurrentThreadAction::Ready => Self::enqueue(state, current),
            CurrentThreadAction::SleepUntil(wake_time) => {
                state.sleeping_threads.push((wake_time, current))
            }
            CurrentThreadAction::Join(target_tid) => {
                state.joining_threads.push((target_tid, current))
            }
            CurrentThreadAction::Terminate => {
                Self::wake_joined_threads(state, current_id);
                state.terminated_tids.insert(current_id);
                state.terminated_threads.enqueue(current);
            }
        }

        let mut next = state
            .ready_queues
            .iter_mut()
            .rev()
            .find_map(|queue| queue.dequeue())
            .expect("Scheduler has no ready thread");
        let next_id = next.id();
        let next_ptr = ptr::from_mut(next.as_mut());

        state.active_thread = Some(next);

        if current_id == next_id {
            return false;
        }

        unsafe {
            Thread::switch(current_ptr, next_ptr);
        }

        true
    }

    /// Kill a ready thread with the given ID, or terminate it if it is currently active.
    /// Threads waiting to join the killed thread are made ready again.
    pub fn kill(&self, to_kill_id: usize) {
        let mut state = self.state.lock();

        for prio_queue in &mut state.ready_queues {
            if prio_queue.remove(|t| t.id() == to_kill_id) {
                state.terminated_tids.insert(to_kill_id);
                Self::wake_joined_threads(&mut state, to_kill_id);
                return;
            }
        }

        if let Some(current) = state.active_thread.as_ref()
            && current.id() == to_kill_id
        {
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
            Self::enqueue(&mut state, thread);
        }
    }

    /// Move all threads waiting for the terminated thread back into the ready queue.
    fn wake_joined_threads(state: &mut SchedulerState, terminated_tid: usize) {
        let extracted: Vec<_> = state
            .joining_threads
            .extract_if(.., |(target_tid, _)| *target_tid == terminated_tid)
            .map(|(_, thread)| thread)
            .collect();

        for thread in extracted {
            Self::enqueue(state, thread);
        }
    }

    /// Promote ready threads by one priority level when the aging interval has elapsed.
    /// A promoted thread returns to its stored base priority after becoming ready again.
    fn age_ready_threads_if_due(state: &mut SchedulerState) {
        let time = system_time();
        if time - state.last_aging_time < THREAD_AGING_INTERVAL_MS {
            return;
        }

        for prio in (0..state.ready_queues.len() - 1).rev() {
            loop {
                let Some(thread) = state.ready_queues[prio].dequeue() else {
                    break;
                };

                state.ready_queues[prio + 1].enqueue(thread);
            }
        }

        state.last_aging_time = time;
    }

    fn try_lock_active_state(&self) -> Option<SpinlockGuard<'_, SchedulerState>> {
        self.state
            .try_lock()
            .filter(|state| state.initialized && !allocator::global::is_allocator_locked())
    }
}

impl Display for Scheduler {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let state = self.state.lock();
        let active = state.active_thread.as_ref().unwrap();

        write!(f, "active: {}", active)?;
        for (priority, queue) in state.ready_queues.iter().enumerate().rev() {
            write!(f, ", priority {}: {}", priority, queue)?;
        }

        Ok(())
    }
}
