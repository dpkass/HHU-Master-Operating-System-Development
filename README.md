# HeineOS — Operating System Development

This repository contains my implementation of the assignments from the
**Operating System Development** course at Heinrich Heine University Düsseldorf.
It builds upon the [HeineOS starter framework](https://github.com/hhu-bsinfo/HeineOS)
and incrementally develops a small x86-64 operating system in Rust and assembly.

The final system includes low-level device access, interrupt handling, dynamic
memory allocation, cooperative and preemptive multithreading, a read-only
filesystem, bitmap rendering, and a port of Peanut-GB, a Game Boy emulator.

## Highlights

- `no_std` Rust kernel booted through UEFI and Multiboot2
- Serial and framebuffer output with structured kernel logging
- Spinlocks and heap allocation using bump and linked-list allocators
- Keyboard, PC speaker, PIT, PIC, and PCI integration
- Interrupt dispatching and interrupt-driven keyboard input
- Cooperative and preemptive multithreading on x86-64
- TAR-based in-memory filesystem and 24-bit BMP rendering
- C interoperability through a playable Peanut-GB port with save-game support
- Extended scheduler with sleeping, joining, fixed priorities, round-robin
  scheduling within priorities, and starvation prevention through priority aging

## Development history

The implementation was developed incrementally. Each branch preserves the state
of the project after its corresponding lesson, including that lesson's original
assignment README.

| Lesson | Topics | Branch |
| --- | --- | --- |
| 1 | Serial output, logging, spinlocks, framebuffer terminal, keyboard input | [`dpkass/lesson-1`](https://github.com/dpkass/HHU-Master-Operating-System-Development/tree/dpkass/lesson-1) |
| 2 | Bump and linked-list allocators, PC speaker | [`dpkass/lesson-2`](https://github.com/dpkass/HHU-Master-Operating-System-Development/tree/dpkass/lesson-2) |
| 3 | IDT, PIC, interrupt dispatching, interrupt-driven keyboard input | [`dpkass/lesson-3`](https://github.com/dpkass/HHU-Master-Operating-System-Development/tree/dpkass/lesson-3) |
| 4 | Coroutines, queues, threads, cooperative scheduling | [`dpkass/lesson-4`](https://github.com/dpkass/HHU-Master-Operating-System-Development/tree/dpkass/lesson-4) |
| 5 | PIT, system time, preemptive scheduling, thread cleanup | [`dpkass/lesson-5`](https://github.com/dpkass/HHU-Master-Operating-System-Development/tree/dpkass/lesson-5) |
| 6 | TAR filesystem, bitmap rendering, Peanut-GB emulator | [`dpkass/lesson-6`](https://github.com/dpkass/HHU-Master-Operating-System-Development/tree/dpkass/lesson-6) |
| 7 | Scheduler extensions: sleep, join, priorities, and priority aging | [`dpkass/lesson-7`](https://github.com/dpkass/HHU-Master-Operating-System-Development/tree/dpkass/lesson-7) |

Additional work is preserved in dedicated bonus branches:

- [`dpkass/lesson-3-bonus`](https://github.com/dpkass/HHU-Master-Operating-System-Development/tree/dpkass/lesson-3-bonus): configurable log level and terminal logging through boot options
- [`dpkass/lesson-4-bonus`](https://github.com/dpkass/HHU-Master-Operating-System-Development/tree/dpkass/lesson-4-bonus): optional Unicode font rendering
- [`dpkass/lesson-5-bonus`](https://github.com/dpkass/HHU-Master-Operating-System-Development/tree/dpkass/lesson-5-bonus): scheduler performance experiments and production QEMU configuration
- [`dpkass/lesson-6-bonus`](https://github.com/dpkass/HHU-Master-Operating-System-Development/tree/dpkass/lesson-6-bonus): Game Boy save-game persistence through an emulated serial port

## Scheduler project

For the open-ended seventh lesson, I extended the existing preemptive scheduler
with sleeping threads, thread joining, and fixed-priority scheduling. Threads at
the same priority are scheduled round-robin. A deliberately simple aging
heuristic temporarily promotes waiting threads to prevent starvation while
preserving their base priority.

The accompanying demos separate CPU-bound worker threads from terminal output.
Workers update atomic counters while a dedicated display thread periodically
renders snapshots. This avoids cooperative yields and framebuffer lock contention
distorting the scheduling behavior being demonstrated.

## Building and running

The project uses the pinned Rust toolchain from
[`rust-toolchain.toml`](rust-toolchain.toml) and runs in QEMU.

Install Rust through [`rustup`](https://rustup.rs/) and install `cargo-make`:

```bash
rustup toolchain install nightly-2026-04-01
cargo install --no-default-features cargo-make
```

On macOS, the remaining dependencies can be installed with Homebrew:

```bash
brew install x86_64-elf-binutils nasm x86_64-elf-gdb qemu gnu-tar wget
```

On Ubuntu 24.04:

```bash
sudo apt install build-essential nasm gdb qemu-system-x86 wget
```

Build the disk image and start QEMU from the repository root:

```bash
cargo make --no-workspace qemu
```

For the performance-sensitive Game Boy emulator, use the production profile:

```bash
cargo make --no-workspace --profile production qemu
```

The first build downloads the Towboot utility and OVMF firmware. Subsequent
builds reuse the local files.

## Use of AI assistance

AI was used as an interactive learning and review tool, particularly for
Rust-specific questions (mainly borrow-checker problems), debugging, improving
documentation and error messages, and implementing selected scheduler demos.
The resulting operating-system components were integrated, tested, and
iteratively refined by me.

## Acknowledgements and license

The project is based on the teaching code and assignments from
[hhu-bsinfo/HeineOS](https://github.com/hhu-bsinfo/HeineOS). See the repository
history and individual lesson branches for the incremental implementation.

HeineOS is licensed under the [GNU General Public License v3.0](LICENSE).
