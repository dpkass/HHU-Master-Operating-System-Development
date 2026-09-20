/*
 * Contains scheduler demos for sleeping, joining, priorities, and aging,
 * as well as PCI bus and RTL8139 network-card demos.
 *
 * Author: Fabian Ruhland, Heinrich Heine University Duesseldorf, 2026-04-02
 * License: GPLv3
 */
use crate::device::cpu::IoPort;
use crate::device::pit::system_time;
use crate::device::pci::{pci_bus, Command};
use crate::device::terminal::terminal;
use crate::library::input;
use crate::library::once::Once;
use crate::thread::scheduler::scheduler;
use crate::thread::thread::Thread;
use core::sync::atomic::{AtomicUsize, Ordering};

const FAST_SLEEP_MS: usize = 250;
const MEDIUM_SLEEP_MS: usize = 500;
const SLOW_SLEEP_MS: usize = 1000;
const JOIN_WORK_STEPS: usize = 5;
const JOIN_WORK_INTERVAL_MS: usize = 500;
const JOIN_WAITER_INTERVAL_MS: usize = 250;
const PRIORITY_DISPLAY_INTERVAL_MS: usize = 100;
const PRIORITY_COUNTER_SCALE: usize = 10_000;
const LOW_PRIORITY: u8 = 1;
const MEDIUM_PRIORITY: u8 = 5;
const HIGH_PRIORITY: u8 = 10;
const PRIORITY_THREAD_PRIORITIES: [u8; 4] = [
    LOW_PRIORITY,
    MEDIUM_PRIORITY,
    MEDIUM_PRIORITY,
    HIGH_PRIORITY,
];
const PRIORITY_THREAD_ROWS: [usize; 4] = [5, 6, 7, 8];

static JOIN_TARGET_TID: Once<usize> = Once::new();
static PRIORITY_THREAD_IDS: Once<[usize; 4]> = Once::new();
static PRIORITY_COUNTERS: [AtomicUsize; 4] = [
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
    AtomicUsize::new(0),
];

/// Demonstrate non-blocking thread sleep with three independently scheduled wake-up intervals.
pub fn sleep_demo() {
    terminal().lock().clear();
    println!("Scheduler Sleep Demo:");
    println!("Three threads sleep for different intervals without blocking one another.");
    println!("Each counter records wake-ups; wake time is the system time when it resumes.");
    println!("Reboot the system to return to the menu.\n");

    let scheduler = scheduler();
    scheduler.ready(Thread::new(fast_sleeper));
    scheduler.ready(Thread::new(medium_sleeper));
    scheduler.ready(Thread::new(slow_sleeper));
    scheduler.schedule();
}

fn fast_sleeper() {
    sleeping_thread(FAST_SLEEP_MS, 5);
}

fn medium_sleeper() {
    sleeping_thread(MEDIUM_SLEEP_MS, 6);
}

fn slow_sleeper() {
    sleeping_thread(SLOW_SLEEP_MS, 7);
}

fn sleeping_thread(interval_ms: usize, row: usize) {
    let scheduler = scheduler();
    let tid = scheduler.get_active_tid();
    let mut counter = 0usize;

    loop {
        counter += 1;

        let mut terminal = terminal().lock();
        terminal.set_pos(5, row);
        print_terminal!(
            &mut terminal,
            "Thread {}: {:<6} (interval: {} ms, wake time: {} ms)",
            tid,
            counter,
            interval_ms,
            system_time(),
        );
        drop(terminal);

        scheduler.sleep(interval_ms);
    }
}

/// Demonstrate that joining suspends a thread until its target terminates.
pub fn join_demo() {
    terminal().lock().clear();
    println!("Scheduler Join Demo:");
    println!("Two threads wait for a worker to terminate, then resume execution.");
    println!("Reboot the system to return to the menu.\n");

    let scheduler = scheduler();
    let worker = Thread::new(join_worker);
    JOIN_TARGET_TID.init(|| worker.id());

    scheduler.ready(Thread::new(join_waiter_one));
    scheduler.ready(Thread::new(join_waiter_two));
    scheduler.ready(worker);
    scheduler.schedule();
}

fn join_worker() {
    let scheduler = scheduler();
    let tid = scheduler.get_active_tid();

    for step in 1..=JOIN_WORK_STEPS {
        let mut terminal_guard = terminal().lock();
        terminal_guard.set_pos(5, 5);
        print_terminal!(&mut terminal_guard, "Thread {} (Worker): {}", tid, step);
        drop(terminal_guard);

        scheduler.sleep(JOIN_WORK_INTERVAL_MS);
    }

    let mut terminal_guard = terminal().lock();
    terminal_guard.set_pos(5, 5);
    print_terminal!(&mut terminal_guard, "Thread {} (Worker): Terminated.", tid);
    drop(terminal_guard);
}

fn join_waiter_one() {
    join_waiter(6);
}

fn join_waiter_two() {
    join_waiter(7);
}

fn join_waiter(row: usize) {
    let scheduler = scheduler();
    let tid = scheduler.get_active_tid();
    let target_tid = *JOIN_TARGET_TID.get().expect("Join target TID is not initialized");

    let mut terminal_guard = terminal().lock();
    terminal_guard.set_pos(5, row);
    print_terminal!(
        &mut terminal_guard,
        "Thread {} (Waiter): Waiting for thread {}...",
        tid,
        target_tid
    );
    drop(terminal_guard);

    scheduler.join(target_tid);

    let mut counter = 0usize;
    loop {
        counter += 1;

        let mut terminal_guard = terminal().lock();
        terminal_guard.set_pos(5, row);
        print_terminal!(
            &mut terminal_guard,
            "Thread {} (Waiter): Resumed. Counter: {:<12}",
            tid,
            counter
        );
        drop(terminal_guard);

        scheduler.sleep(JOIN_WAITER_INTERVAL_MS);
    }
}

/// Demonstrate strict priority scheduling, round-robin queues, and starvation prevention through aging.
pub fn priority_demo() {
    terminal().lock().clear();
    println!("Scheduler Priority Demo:");
    println!("Higher priorities run first; equal priorities alternate.");
    println!("Aging lets every waiting thread make progress.");
    println!("Counters are periodic snapshots; each unit represents 10,000 iterations.");
    println!("Reboot the system to return to the menu.\n");

    let low = Thread::new_with_priority(low_priority_thread, LOW_PRIORITY);
    let medium_one = Thread::new_with_priority(medium_priority_thread_one, MEDIUM_PRIORITY);
    let medium_two = Thread::new_with_priority(medium_priority_thread_two, MEDIUM_PRIORITY);
    let high = Thread::new_with_priority(high_priority_thread, HIGH_PRIORITY);
    let thread_ids = *PRIORITY_THREAD_IDS.init(|| [
        low.id(),
        medium_one.id(),
        medium_two.id(),
        high.id(),
    ]);

    for index in 0..PRIORITY_COUNTERS.len() {
        display_priority_thread(
            thread_ids[index],
            PRIORITY_THREAD_PRIORITIES[index],
            PRIORITY_THREAD_ROWS[index],
            "Ready",
            0,
        );
    }

    let scheduler = scheduler();
    scheduler.ready(low);
    scheduler.ready(medium_one);
    scheduler.ready(medium_two);
    scheduler.ready(high);
    scheduler.ready(Thread::new_with_priority(priority_display_thread, HIGH_PRIORITY));
    scheduler.schedule();
}

fn low_priority_thread() {
    priority_thread(0);
}

fn medium_priority_thread_one() {
    priority_thread(1);
}

fn medium_priority_thread_two() {
    priority_thread(2);
}

fn high_priority_thread() {
    priority_thread(3);
}

/// Run a CPU-bound worker that updates its counter without yielding or rendering.
fn priority_thread(index: usize) {
    loop {
        PRIORITY_COUNTERS[index].fetch_add(1, Ordering::Relaxed);
    }
}

/// Periodically display snapshots of the continuously running priority-demo workers.
fn priority_display_thread() {
    let thread_ids = PRIORITY_THREAD_IDS
        .get()
        .expect("Priority demo thread IDs are not initialized");

    loop {
        for index in 0..PRIORITY_COUNTERS.len() {
            display_priority_thread(
                thread_ids[index],
                PRIORITY_THREAD_PRIORITIES[index],
                PRIORITY_THREAD_ROWS[index],
                "Running",
                PRIORITY_COUNTERS[index].load(Ordering::Relaxed) / PRIORITY_COUNTER_SCALE,
            );
        }

        scheduler().sleep(PRIORITY_DISPLAY_INTERVAL_MS);
    }
}

fn display_priority_thread(tid: usize, priority: u8, row: usize, state: &str, counter: usize) {
    let mut terminal_guard = terminal().lock();
    terminal_guard.set_pos(5, row);
    print_terminal!(
        &mut terminal_guard,
        "Thread {} (Priority {}): {}. Counter: {}",
        tid,
        priority,
        state,
        counter
    );
    drop(terminal_guard);
}

pub fn print_pci_devices() {
    terminal().lock().clear();
    println!("PCI Demo:\n");

    for device in pci_bus().iter() {
        println!("Found PCI device {:04x}:{:04x}", device.read_vendor_id(), device.read_device_id());
    }

    println!("\nPress 'Enter' to exit...");
    input::wait_for_return();
}

pub fn rtl8139_demo() {
    terminal().lock().clear();
    println!("RTL8139 Demo:\n");

    let rtl8139 = pci_bus().iter().find(|device| {
        device.read_vendor_id() == 0x10ec && device.read_device_id() == 0x8139
    });

    if let Some(rtl8139) = rtl8139 {
        println!("Found RTL8139 device!");

        // Read the I/O base address from BAR0
        let bar0 = rtl8139.read_bar(0);
        if bar0 & 0x1 == 0 {
            // The address in BAR0 is a 32-bit memory-mapped I/O address.
            // This means that the registers are accessed via memory addresses instead of I/O ports.
            // The card emulated by QEMU uses 16-bit I/O ports,
            // so this code path is never executed in QEMU and is just here as a showcase.
            let mmio_base = bar0 & 0xfffffff0;
            println!("RTL8139 MMIO base address: 0x{:x}", mmio_base);

            // Enable MMIO access by setting the correct command bits in the PCI command register
            rtl8139.write_command(rtl8139.read_command() | Command::MemEnable as u16);

            // Read mac address from the RTL8139 registers -> Always at offset 0x00-0x05
            // MMIO access is done via volatile reads to ensure the compiler does not optimize them away
            let mac_address_ptr = (mmio_base) as *const u8;
            let mac_address = unsafe {[
                mac_address_ptr.add(0).read_volatile(),
                mac_address_ptr.add(1).read_volatile(),
                mac_address_ptr.add(2).read_volatile(),
                mac_address_ptr.add(3).read_volatile(),
                mac_address_ptr.add(4).read_volatile(),
                mac_address_ptr.add(5).read_volatile()
            ]};
            println!("MAC address: {:x?}", mac_address);
        } else {
            // The address in BAR0 is a 16-bit I/O port address
            let io_base = (bar0 & 0xfffc) as u16;
            println!("RTL8139 I/O base address: 0x{:x}", io_base);

            // Enable I/O access by setting the correct command bits in the PCI command register
            rtl8139.write_command(rtl8139.read_command() | Command::IoEnable as u16);

            // Read mac address from the RTL8139 registers -> Always at offset 0x00-0x05
            let mac_address = unsafe {[
                IoPort::new(io_base + 0).inb(),
                IoPort::new(io_base + 1).inb(),
                IoPort::new(io_base + 2).inb(),
                IoPort::new(io_base + 3).inb(),
                IoPort::new(io_base + 4).inb(),
                IoPort::new(io_base + 5).inb()
            ]};
            println!("MAC address: {:x?}", mac_address);
        }
    } else {
        println!("No RTL8139 device found!");
    }

    println!("\nPress 'Enter' to exit...");
    input::wait_for_return();
}
