# Proposal: the second core

Status: proposed on 29 December 2026. Not agreed yet, and nothing is built. The [questions](#to-decide)
are at the end. Auris uses one core of the ESP32 today.

The plan (PRD, section 6.6) brings the second core up in three gated steps:

| Step | What | Here |
|---|---|---|
| 1 | Start it, stop it, and survive every failure with it | Planned in full |
| 2 | Threads with a fixed core | Planned in full |
| 3 | Threads that move freely | Only [what it would change](#what-step-3-would-change). Not for v0.1 |

## In short

- **One scheduler for both cores, and every thread has a fixed core.** One lock protects the kernel. Mutexes,
  queues and timeouts work between cores as they do now.
- **Core 0 keeps the chip.** Radio, flash writes, updates, the clock alarm, the supervisor and all interrupts
  of peripherals stay there. Core 1 calculates.
- **A program asks for it** with the feature `second-core` and `core = 1` at a thread. A program that does not
  ask stays the same to the byte.
- **It costs** about 8 KiB of main data RAM, or about 1 KiB if a part of the ROM's old RAM passes a test, and
  32 KiB that the program cannot use today anyway. The kernel gets a little slower, for such programs only.
- **The emulator cannot prove it.** It runs the cores in turns and does not mind most faults. The gates need the board.

## Where the facts come from

| Mark | Source |
|---|---|
| [IDF] | The source of ESP-IDF v5.4, read for facts. No code was copied |
| [HAL] | The source of esp-hal 1.3.0, read for facts |
| [PAC] | The register list `esp32` 0.43.0, made from Espressif's register file |
| [ERR] | Espressif's list of chip faults for the ESP32 |
| [EMU] | A small probe of our own in Espressif's emulator, for this proposal. [Results](#what-the-probe-showed) |
| [AUR] | This repository |

**The technical reference manual was not read for this.** Each register that step 1 uses has to be compared with
it first. Where a point is marked "to check", there is no source yet.

## How the chip does it

### Start

1. Only core 0 runs after a reset. Core 1 is held in reset, with its clock off. [IDF], [PAC]
2. Core 0 switches the flash cache of core 1 off, clears it, copies the 2,048 entries of its own page table
   to that of core 1, and switches that cache on. [IDF] The tables start at `3FF10000` and `3FF12000`.
   [IDF], [EMU]
3. Core 0 writes the first address into `APPCPU_CTRL_D` (`3FF00038`). It turns the clock on in
   `APPCPU_CTRL_B` (`3FF00030`), clears the stall in `APPCPU_CTRL_C` (`3FF00034`), and then sets and clears the
   reset in `APPCPU_CTRL_A` (`3FF0002C`). [IDF], [PAC], [EMU]
4. Core 1 runs the ROM, and the ROM jumps to that address. This code has to be in RAM. [IDF]
5. Core 1 sets up what belongs to each core alone: the register windows, the vector base, the
   floating-point unit, its interrupt mask, the guard of its stack, and the rule against empty addresses. [AUR]
   It clears its interrupt routes and the first address. [IDF]
6. Core 1 says that it runs. If that does not happen within 1 second, the program ends in a panic with that reason.

Core 0 does not wait for it. The time to start is not known: the emulator does not show the real one.

### Stop

There are two ways, and they differ a lot.

- **Ask (park).** Core 0 raises an interrupt on core 1. Its handler says "I am parked" and stays in a loop in RAM
  with interrupts masked. Core 1 can only get there when it holds no lock, because every lock masks that interrupt.
- **Force (stall).** Core 0 writes the pattern `86` in two RTC registers, `21` in `SW_CPU_STALL` (`3FF480AC`) and `2` in
  `OPTIONS0` (`3FF48000`). [HAL], [PAC] Core 1 stands still at any instruction, also inside a lock. The lock then
  never opens. [EMU]

So only a panic and a restart may force. Everything else asks. A program cannot stop core 1 for good in step 2.
Nobody needs that yet.

### What each core has, and what both share

| Part | For each core | What it means for us |
|---|---|---|
| Registers, vector base, interrupt mask | Own | Masking stops nobody on the other core |
| Vectors | The base can be the same | The code behind them has one stack and one table today, see below |
| Interrupt routes | Own table: core 0 from `3FF00104`, core 1 from `3FF00218`. [PAC], [EMU] | Core 1 gets only two: the signal from core 0, and the timer against [fault 3.15](#faults-of-this-chip) |
| Requests by software | Four, for either core. [AUR], [PAC] | The first is for core 0, the second for core 1 |
| Requests that a core sends itself | Lines 7 and 29. [HAL] | Core 1 can switch threads with its line 7. The radio has that line on core 0 only |
| Flash cache and page table | Own | Both have to be off for a flash write, and both cleared after it |
| Cycle counter | Own | Never compare two of them |
| Microsecond clock | Shared, one alarm | See [the clock](#the-clock) |
| RTC watchdog | Shared, resets both cores. [AUR] | It stays the last resort for both |
| Data RAM, instruction RAM, peripherals | Shared | There is no cache for data in this RAM, so both see the same |

### RAM

| Addresses | Size | Use |
|---|---|---|
| `40078000` to `40080000` | 32 KiB | Cache of core 1. [IDF] |
| `3FFE3F20` to `3FFE4350` | 1,072 bytes | The ROM's data for core 1. [IDF] Must stay |
| `3FFE4350` to `3FFE7E30` | 15,072 bytes | Around the ROM's first stack of core 1. The ROM gave it `3FFE7DC0`. [EMU] It should be free once core 1 has left the ROM. To check on the board |

**The bootloader lies in that cache.** It is over when the program runs, so core 1 may take the RAM then. ESP-IDF
does the same: its bootloader also runs from `40078000`. [IDF] No program uses these 32 KiB today, because our memory
map leaves them out. [AUR]

The way back matters more. After each reset, the ROM loads the bootloader into that RAM again, so the
cache of core 1 must be off by then. The register list gives "off" as the value after a reset. [PAC] In the
emulator, the "on" bit was still set after a restart by software. [EMU] So our restart switches it off first,
and the board has to show that a reset by the watchdog, which cannot do that, is safe as well.

RTC fast memory can be reached only by core 0. [IDF] We do not use it. Crash records are in the slow half.

## Two ways for step 2

### A: one scheduler, fixed cores

One list of threads, one lock, and for each core its own ready lists, running thread and idle thread. A core
that wakes a thread of the other core sends it a signal.

### B: a scheduler for each core, with messages

Two kernels that know nothing of each other. Threads on different cores talk through message boxes.

| | A | B |
|---|---|---|
| Queue, semaphore, event flags between cores | The same types as now | Only through a message box, with new types |
| Mutex between cores | Yes, with inheritance | No. A program has to send the work to the owner of the data |
| A core waits for the other | Yes, for one critical section at most | Only at a message box, a few instructions |
| Timeouts, thread names, crash records, trace | One of each | Two of each, and a way to join them |
| RAM of the kernel | About 100 bytes more | About 3.4 KiB more, because each core has all of it |
| Mistakes in programs | A thread with a wrong core still works | A mutex shared by mistake protects nothing. The compiler would need new types to notice |
| Changes in the kernel | The lock, and every place that assumed one core | Few in the kernel, many in the types |
| Step 3 | Drops the fixed core and keeps the rest | Needs A first |
| Radio beside a busy core 1 | Can wait for one section of core 1 | Not affected |

A third way is no kernel at all on core 1, just one function. That is the end of step 1, and it is useful for its
tests. As a product it is too little: that function could not sleep, wait or check in.

**Recommended: A.**

- Programs keep one set of rules. Moving a thread to core 1 is one word, and the compiler's checks still hold.
- A forgotten mutex is the most likely mistake, and B makes it silent.
- Its main cost, the wait for the lock, has a limit that can be tested.
- ESP-IDF also uses one scheduler, a lock with masked interrupts, an idle thread for each core, and tasks that
  can have a fixed core. [IDF]
- Step 3 stays possible.

B would win if a very short and constant reaction on core 0 mattered more than everything else. No planned
product needs that.

## The lock

### How it works

Entering a critical section now does two things: it masks level 1 to 3 as today, and then takes the kernel lock. The
lock is one word in RAM, changed with the instruction `s32c1i`, which compares and stores in one step. The compiler
already uses that instruction for atomics, and it worked between the cores in the emulator. [EMU]

- **It is fair.** The cores take turns if both want it. So a core waits for **at most one section** of the other,
  however often the other comes back. A plain lock does not promise that.
- **It can be nested.** The radio and the async tasks enter a section inside another. The lock remembers its core,
  and only the outermost exit opens it.
- **A thread that finds it taken** waits with interrupts allowed, if they were allowed before. So its own handlers do not
  wait longer because of that. Interrupts are masked again before each try.
- **Nobody waits for anything else inside it.** Above all, no core asks the other to park while it holds the lock:
  the other may be waiting for that lock.

### How long a core can wait

`kernel-test` fails on the board if a section or the inner part of a thread switch takes longer than 10 µs. [AUR] So a core waits for up to 10 µs more, and an interrupt
handler that calls the kernel can start its work up to 20 µs late instead of 10. The gate for "interrupt to waiting thread" is
20 µs for 99 of 100 samples, and 5.2 µs were measured on one core. That leaves room, but the longest case will grow.

The lock also joins what was separate. **A thread with a low priority on core 1 can now delay the most urgent
thread on core 0**, for one section. More does not add up, because the lock is fair.

### What masking no longer does

Today, "interrupts are masked" also means "nobody else runs". With two cores that is wrong. These places rely on it, and
each has to be changed or kept to core 0:

| Place | With two cores |
|---|---|
| All kernel data, `thread.rs` and `sync.rs` | Behind the kernel lock |
| `critical-section` in `crates/async` | Goes through the same port functions, so it gets the lock too |
| Calls that take several sections, the flag `busy` | [Its own rule](#calls-with-several-sections) |
| Clock: copy the counter, read two halves | Reads the upper half again and repeats if it changed. No lock |
| Second timer, random numbers, clock set-up | Core 0 only |
| Pins: registers that several pins share | A second small lock for the chip |
| I2C, ADC | A driver may be called on either core. Its interrupt comes to core 0, and its shared data goes behind the chip's lock |
| Serial output of whole lines | Behind the chip's lock, except in a crash |
| Serial input and [fault 3.21](#faults-of-this-chip) | Core 0 only, all levels masked, as now |
| Interrupt set-up: routes, handler table | Core 0 only |
| Flash windows | Core 0 only, with core 1 parked |
| Radio: packets, services, calibration | Core 0 only |

The order is fixed: first the kernel's lock, then the chip's, never the other way round. The section with
the chip's lock calls no kernel function.

Any other `unsafe impl Sync` whose reason is "only one core runs" has to be found as well. A search for these reasons is
the first task of step 1, and the list goes into the code review.

## Priorities and mutexes

- **Each core runs the most urgent of its own threads.** A thread with priority 5 on core 1 runs while one with
  priority 20 on core 0 is ready. Both run at the same time, and that is the purpose.
- **A priority no longer keeps others out.** On one core, the most urgent thread can touch data without a
  mutex, because no other runs. Between cores that is a fault. Safe Rust does not allow it, so it concerns only `unsafe` code
  and plain atomics with several steps.
- **Turns** of equal priority are taken on each core alone.
- **Inheritance works across cores.** The holder of a mutex on core 1 gets the priority of its most urgent waiter,
  also of one on core 0. Core 1 is told at once, so that the holder runs before others there. The chain over several
  mutexes works in the same way, because all threads are in one list.
- **What inheritance cannot do:** the holder still has to run on its own core. While core 1 is parked for an erase, its mutexes
  stay locked. So a thread on core 0 with a time limit should not share a mutex with core 1. A queue
  is better there.
- **A woken thread** of the other core starts after a signal. Expected: about one interrupt more than today. Not measured.

### Calls with several sections

Some calls take several short sections, so that interrupts can come in between. Meanwhile a flag keeps other
threads from running. An example: a mutex is given to its first waiter, then the other waiters are told their new holder. On two cores,
the new holder could already run on core 1 and give the mutex away again, before the first call has finished. The waiters would then
point at the wrong thread.

The rule: whatever an interrupt handler may do between the sections today, the other core may do too. Whatever only a
thread can do waits until the call has ended, with interrupts allowed. The length of that wait goes into the measurements.

### A thread that ends

Today a thread that ends frees its place and still uses its stack until the switch. No other thread can run in
that moment. Core 1 could, and could give the same stack to a new thread. So the place and the stack become free
only when the core has left them. Step 3 needs the same rule for every thread.

## The clock

- One clock for both cores, so a time from one core is right on the other.
- **One alarm, on core 0.** It is set for the earliest deadline of all, and for the end of a turn on either core. If the work is for
  core 1, core 0 sends the signal. ESP-IDF keeps the time on core 0 as well. [IDF]
- The price: a timeout on core 1 comes a little later, and core 0 has a few more interrupts. The other way, the second timer
  as an alarm for core 1, would need two clocks that agree. The tests use that timer too.

## Interrupts and stacks

Core 1 needs its own interrupt stack and its own answer to a fault. All of this is new code only for programs that ask:

- **Its own copy of the vectors**, 1 KiB of instruction RAM. The alternative is to ask in each vector which core this is.
  That costs time in every interrupt and every window overflow. The size and the time of both decide in step 1.
- **Interrupt stack:** 4,096 bytes, the same as core 0.
- **Idle thread:** 2,048 bytes, the same as core 0.
- **Fault stack:** core 0 uses 11 KiB of the ROM's old stack. Core 1 can use its own part of that RAM.

All three stacks take about 14 KiB, and could lie in the 15,072 bytes at `3FFE4350`. Then they cost nothing in main RAM. That needs the
memory test of `bare-start` on the board first. Until then the first two are in main data RAM.

## Flash

A flash write needs both caches off. A core that fetches from flash meanwhile gets wrong instructions or a cache
fault. `chip/src/flash.rs` already demands in its safety rule that the second core is stopped.

1. The thread on core 0 asks core 1 to park, with interrupts allowed and without any lock.
2. Core 1 parks in RAM. If it does not answer within 10 ms, the program ends in a panic that names this.
3. Core 0 holds back its handlers in flash, as now, and waits until the cache of core 1 is idle. Then it switches off both. [IDF]
4. It writes one page or erases one sector, clears both caches, and switches them on.
5. Core 1 goes on. Between two sectors both cores run, as threads do today.

ESP-IDF does the same: a mutex, a call to the other core, a loop in RAM there, then both caches off. [IDF]

- **Core 1 stands still for the whole window.** An erase took up to 23.8 ms on the board, and one page up to
  0.6 ms. [AUR] The supervisor counts on up to 0.4 s for an erase. [AUR]
- **Some reads count too.** Our driver also reads flash directly with the cache off. Settings do that. So reading a setting parks core 1 as well,
  for a much shorter time.
- **Only core 0 may write.** On core 1, the call returns an error. A thread there sends the data to a thread
  on core 0. Two cores that may both open a window could wait for each other, and the handlers in RAM of core 0
  would have to go on while it is parked.
- **Later:** core 1 could go on in RAM during a write. That needs a check that a whole thread is in RAM. Not in v0.1.

## When something goes wrong

| Event | What happens with the other core |
|---|---|
| **Panic or fault on either core** | It first marks the report as its own. Then it stalls the other core by force, switches outputs off, starts the watchdog, and reports as now. It takes no lock, because the stalled core may hold it |
| **Both fail at once** | The first one reports. The other waits, and is stalled. A second failure on the same core still counts as a failure of the report |
| **Crash record** | It gets the number of the core, and the thread that each core was running. A record in the old form must still be readable after an update |
| **Stack overflow** | The guard is a register of each core, so core 1 sets its own at each switch |
| **Supervisor** | It stays on core 0, and threads on core 1 check in as before: that uses only atomics. New: each second it sends core 1 a signal, and the handler there has to answer. If there is no answer within the time limit, it leaves the record "core 1 does not answer" and resets |
| **Core 0 hangs** | The RTC watchdog resets the chip, as now |
| **Restart by the program** | Park core 1, switch its cache off, then reset the chip as now. If core 1 does not park within 10 ms, restart anyway |
| **Restart after a crash** | ESP-IDF resets the other core before it stalls it, because a core that is stalled in the middle of `s32c1i` could block a part of the RAM. [IDF] After a panic, we stall it first, to keep the time short. The board has to show whether that is safe. If not, we reset it too |
| **Update** | Writes flash through the same windows, so core 1 stops again and again. The program's use of core 1 has to stand that |
| **Trial of a new version** | It counts as good only after core 1 has started and answered. Otherwise the device goes back |
| **Sleep** | Core 1 is idle or parked before any sleep. In light sleep it goes on afterwards. Deep sleep ends in a reset, so the start brings it up. ESP-IDF also stops it first. [IDF] The sleep that is being built now needs one place where this fits: "all cores idle", asked under the kernel lock |

An idle core 1 waits in `waiti`, as core 0 does. How much current it takes is not known, and has to be measured on the board.

## The radio

The Bluetooth library stays on core 0, with its thread, its three interrupts, our services for it and the Bluetooth host.

- Our driver was built for one core. Its three interrupts have the same level, so that none can interrupt another. One flag
  for both cores says "inside a handler". Its lists are protected by masking. [AUR]
- ESP-IDF also ties the controller to one core, 0 or 1, and does not allow "either". [IDF]
- A thread on core 1 never calls the driver. In the `auris` package, Bluetooth runs in async tasks of one thread. That
  thread must be on core 0: `bluetooth::start` checks it and returns an error otherwise.
- Data goes to core 1 and back through kernel queues.
- **New for the radio:** its handlers can wait for one section of core 1, up to 10 µs. The library does not say how much it
  tolerates. So an hour with a connection, with core 1 busy in the kernel, is a gate for step 2.

## Faults of this chip

From [ERR] unless marked. Auris runs on revision 3.0 and newer, and the board has 3.1.

| Fault | Chips | What we do |
|---|---|---|
| **3.10** One core reads `3FF00000` to `3FF1EFFF` while the other reads `3FF40000` to `3FF7FFFF`: a wrong value | Before 3.0 | Nothing. Older chips are refused at the start |
| **3.16** Both cores use `3FF00000` to `3FF1EFFF` at once: an access can get lost | All, no repair | The signal between cores, interrupt routes and cache control are there. Every access goes behind a lock, or happens while core 1 is parked, with a memory barrier before it. A lost signal would be a lost wake-up, so this gets its own test |
| **3.15** Both cores ask the same place of a cache at once, and both miss: both lock up | 3.0 and 3.1, no repair | See below |
| **3.21** An interrupt during a read of a serial FIFO stops the bus for all cores | All | Already done: that read masks all levels. It stays on core 0. With two cores, a fault here stops both |
| **3.17** The FIFO's own counter can be wrong | All | Already done |

### Fault 3.15 in detail

Any interrupt frees the two cores again. In a critical section, our levels 1 to 3 are masked, so it takes one of level 4
or 5. Espressif's repair: a timer interrupts both cores at that level, and they then wait for each other in three short
stages.

- ESP-IDF turns it on only if the program uses external RAM on two cores, every 20 ms. [IDF] esp-hal also has it only
  for external RAM. [HAL] The description of the fault itself does not name that limit.
- We have no external RAM. The kernel's code and data are in internal RAM, so its sections do not use the cache.
- But sections elsewhere run from flash, such as those for pins. And outside of sections, Auris has no regular
  interrupt: with nothing to do for a second, two cores could stand for a second.

**Recommended: build the repair in, from step 1.** It needs a timer of group 1, line 24 or another of level 4 on each core, a handler in RAM
without a stack, and `cpu::masked` with level 3 instead of 5 wherever code from flash can run. The PRD keeps level 4 and 5
free for this. The cost is about 50 µs of every 20 ms at most, 0.25 %, from the waiting times in esp-hal. [HAL] A test
on the board tries to provoke the fault without the repair. If it never appears, that is no proof that it cannot.

## How a program asks

In `Cargo.toml`, like Bluetooth and updates:

```toml
auris = { ..., features = ["esp32", "second-core"] }
```

At the thread:

```rust
#[auris::thread(priority = 5, stack = 4096, core = 1)]
fn filter(cx: ThreadCx) -> ! {
    // Runs on core 1.
}
```

- `core` is 0 if it is not there. Main is always on core 0. Any other number does not compile.
- `core = 1` without the feature does not compile, and the message names the feature.
- With the feature but no thread on core 1, the build gives a warning: it costs memory for nothing.
- Without the attribute, `Thread` of the kernel gets a `const` function for the same setting. `ThreadInfo` gets the core.
- `auris build` lists the second core as optional code, like radio and ADC, and refuses it if no feature asks for it.
- **Not in the board file.** A board file says what is wired up. The number of cores is a fact of the chip, and is already
  in `targets/esp32-wroom-32.toml` as `cores = 2`. Whether to use it is up to the program.

### On a chip with one core

- **Another target:** `auris build` compares the feature with `cores` and stops before it compiles, with "this program needs two cores, and this
  target has one". It does not move the threads to core 0 in silence: they may be busy all the time, and would
  then take all of core 0.
- **A program for both kinds of chips** switches it by a feature of its own, for the feature and the attribute together. So its author has
  tested both.
- **An ESP32 with one core:** there are such chips, and a fuse named `DISABLE_APP_CPU` tells. [PAC] The start reads it and ends in a panic with a clear
  reason. Reading changes nothing, and no fuse is ever written. After an update, that failed start brings the old version back.
- The kernel itself has no fixed number of cores. The port says how many there are. RISC-V with one core has no lock.

## What it costs

**Without the feature: nothing.** All of it is behind the feature. `scripts/same_bytes.py` compares programs with those of the
commit before.

**With it.** These are estimates, except where marked. Step 1 replaces them with measurements.

| | Estimate |
|---|---|
| Flash | 3 to 5 KiB |
| Instruction RAM | 2 to 3 KiB, of which 1 KiB is for vectors |
| Main data RAM | About 6.5 KiB for two stacks and the data of core 1, or below 1 KiB with the ROM's old RAM |
| Fault stack of core 1 | In the ROM's old RAM, or up to 1.5 KiB in main data RAM until that is tested |
| Cache of core 1 | 32 KiB at `40078000`. Known from [IDF], and unused today |
| Kernel data | About 100 bytes. The kernel now has 3,396 of its limit of 4,096 bytes (measured) |
| Each critical section | 0.1 to 0.3 µs if the lock is free, up to 10 µs if not |
| Thread switch | 0.2 to 0.6 µs more. Now 4.0 µs, and the limit is 5 (measured). **This is tight** |
| Waking a thread on the other core | 5 to 10 µs |
| Core 1 during a flash window | Stands still, up to 23.8 ms for an erase (measured on core 0) |
| Repair of fault 3.15 | At most 0.25 % of both cores |

Two cores are not twice as fast. Both share the RAM and the flash chip. How much a calculation really gains belongs into
the results of step 2.

## The steps

**Step 1: start and stop.** No threads on core 1, just one test function.

1. Compare all registers with the reference manual. List every place that relies on one core.
2. Start, park, stall and restart. The chip's lock, the clock without a lock, the timer against fault 3.15.
3. Flash windows with core 1 parked. Panic, crash record, supervisor and watchdog with both cores.
4. **Gate:** all rows for step 1 below pass on the board, and programs without the feature are the same to the byte.

**Step 2: threads with a fixed core.**

1. The kernel lock and the lists for each core, first on the computer with a simulated chip of two cores.
2. The port, signals, the idle thread and the end of a thread.
3. The feature, the attribute, `auris build`, an example and the reference pages.
4. **Gate:** all rows for step 2 pass on the board, the limits of K-03 are still met, `stress-test` runs 24 hours with
   both cores, and the radio keeps a connection for an hour.

The one-core kernel has not finished its own 24-hour run (K-02). That comes first, or a fault could belong to either.

## Tests

"Emulator" means that a test can run there. It does not mean that it proves the rule on the chip.

| Step | Rule | Computer | Emulator | Board |
|---|---|---|---|---|
| 1 | Core 1 starts, also 1,000 times in a row after a restart, a panic and the watchdog | | Yes, without the watchdog | Yes |
| 1 | The bootloader starts well while core 1 was running from flash before the reset | | No, it does not show this cache | Yes |
| 1 | The ROM's old RAM of core 1 is free | | Yes | Yes, with the pattern test of `bare-start` |
| 1 | Two cores count to the right sum with atomics, and with a lock | | Yes | Yes |
| 1 | The lock is fair: nobody waits for two sections | Every order of steps, by a small search of our own | No | Yes, longest wait measured |
| 1 | The clock never jumps while both read it, also where the lower half wraps | Simulated registers | Yes | Yes, 10 million reads |
| 1 | No signal between cores gets lost (fault 3.16) | | No | Yes, 10 million, with other traffic on the same registers |
| 1 | Fault 3.15: try to provoke it, then with the repair | | No | Yes |
| 1 | Flash written while core 1 runs from flash. The contents and the program stay right | | Only the order of steps | Yes, 1,000 erases |
| 1 | A core that does not park ends in a panic with that reason | | Yes | Yes |
| 1 | Panic on core 1, on core 0 while core 1 holds each lock, and on both at once: one readable record each | | Yes | Yes |
| 1 | Core 1 hangs with interrupts masked: a record, then a reset | | Partly | Yes |
| 1 | A chip with one core: a clear reason | The decision | Yes, with changed fuses in the emulator only | No such chip here |
| 2 | Every rule of the kernel tests, with threads on both cores | Two simulated cores | Yes | Yes |
| 2 | Inheritance across cores, over a chain of two mutexes, seen in a trace | Yes | Yes | Yes |
| 2 | A mutex handed over while its new holder already runs on the other core | Every order of steps | No | `stress-test` |
| 2 | A stack is used again only after its thread has left it | Every order of steps | No | `stress-test` |
| 2 | Timeouts and turns on core 1 | Yes | Yes | Yes |
| 2 | `stress-test` with both cores, and it notices faults made on purpose, such as a lock that does nothing | | It may miss them | Yes, 24 hours |
| 2 | Times and memory within the limits | | No | Yes, `benchmark` |
| 2 | One hour of Bluetooth with core 1 busy in the kernel | | No radio | Yes, with a phone |
| 2 | An update and a power cut while core 1 is busy | | The update | Yes |
| 2 | `core = 1` without the feature, `core = 2`, and a target with one core are refused | Yes | | |
| 2 | Programs without the feature are the same to the byte | Yes | | |

### What the probe showed

A throwaway program, not in the repository, ran once in Espressif's emulator on 29 December 2026. **It never ran on a board.**

| Tried | Result |
|---|---|
| Start core 1 with the registers above | It ran, and named itself core 1 |
| Both cores add 100,000 with atomics, and with a lock | Both sums right |
| A request by software to core 1 | Arrived |
| Core 1 runs code from flash | Right result |
| Stall core 1 while it holds a lock | The lock stayed closed. Released, it went on |
| Erase flash while core 1 runs from flash, on purpose without parking it | Nothing happened. **The chip does not allow this**, so the emulator cannot find such a mistake |
| Longest wait for the lock | 8 cycles. So the emulator seldom or never lets both cores compete |
| Restart by software while core 1 runs | Started again, with the cache of core 1 still marked "on" |

`scripts/emulator.sh` needs no change to run both cores. It counts instructions, so no time from it is real.

## What step 3 would change

Not for v0.1, and not planned here. It would need:

- A thread without a fixed core in the lists of both cores, or a rule for which core takes it.
- A mark "still on a core" for each thread, so that no core runs a thread whose registers the other is just saving.
- All registers of the floating-point unit saved before a thread moves. ESP-IDF ties a task that uses `float` to its core. [IDF]
- A guard of the stack that moves with the thread, and nothing of one core kept across a wait, such as a cycle count.
- A rule for when to move, because the other cache does not have the thread's code yet.
- A way to say that a thread must stay, for radio, flash and drivers.
- Turns of equal priority over two cores. ESP-IDF promises only "best effort" there. [IDF]
- Its own long stress run, as the PRD says.

`core = 0` and `core = 1` would keep their meaning. Today's default is core 0, and stays so: no program starts to move by an update.

## Work that touches the same files

| Work | Where it meets |
|---|---|
| Sleep | Idle, the alarm, "all cores idle", the restart |
| New drivers | Every place that masks interrupts as a lock, and the timers of group 1 |
| Compact log | A record written on both cores at once, and the number of the core |
| RISC-V | The port functions of the kernel. The lock and the number of cores have to stay optional there |

New drivers should give the reason next to each masked section: "against interrupts" or "against others". That
makes the search in step 1 short.

## To decide

1. **One scheduler with fixed cores** (A), as recommended?
2. **Core 0 keeps the radio, flash writes, updates and all interrupts of peripherals** in v0.1?
3. **The feature `second-core` and `core = 1` at the thread**, and an error instead of a silent change on a chip with one core?
4. **The repair of fault 3.15 from the start**, although Espressif has it only for external RAM?
5. **The 24-hour run of K-02 on one core before step 2**?
6. **How much may the thread switch grow** for programs with the second core? The limit is 5 µs, and 4.4 to 4.6 µs are expected.
7. Is step 2 part of v0.1, or only step 1? The PRD calls both candidates.
