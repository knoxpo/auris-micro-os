# Proposal: the second core

Status: proposed on 29 December 2026. Step 1 [is built](#step-1-as-it-is-built), with its repair of fault 3.15, and
[ran on a board](#what-the-board-showed) with chip revision 3.1. **Step 1 is not done yet:** the supervisor for
core 1 and the comparison with the reference manual are open.
Step 2 is not built, and none of the [questions](#to-decide) at the end is agreed yet.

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
it first. That is still open. Where a point is marked "to check", there is no source yet.

## How the chip does it

### Start

1. Only core 0 runs after a reset. Core 1 is held in reset, with its clock off. [IDF], [PAC]
2. Core 0 switches the flash cache of core 1 off, copies the 2,048 entries of its own page table to that of core 1,
   clears that cache, and switches it on. [IDF] The tables start at `3FF10000` and `3FF12000`. [IDF], [EMU]
   The bootloader before us filled only the entries that the program needs, and the probe copied only 256. All 2,048
   are copied, so that nothing old is left in the table.
3. Core 0 lets core 1 use the same kinds of addresses as itself. `APP_CACHE_CTRL1` (`3FF0005C`) has one bit for each kind that
   blocks it. After a reset its value is `08FF`, so all are blocked. [PAC] Bit 0 blocks code (`400D0000`), and bit 4
   constants (`3F400000`). [IDF] Without this step, core 1 cannot run from flash. In the emulator, nothing is blocked. [EMU]
4. Core 0 ends a stall by force that is still there from before a restart, see [below](#stop). ESP-IDF does that at this place
   too (`start_other_core`, `esp_cpu_unstall(1)`). [IDF] esp-hal does it a few steps later (`internal_park_core`). [HAL]
5. Core 0 writes the first address into `APPCPU_CTRL_D` (`3FF00038`). It turns the clock on in
   `APPCPU_CTRL_B` (`3FF00030`), clears the simple stall in `APPCPU_CTRL_C` (`3FF00034`), and then sets and clears the
   reset in `APPCPU_CTRL_A` (`3FF0002C`). [IDF], [PAC], [EMU]
6. Core 1 runs the ROM, and the ROM jumps to that address. This code has to be in RAM. [IDF]
7. Core 1 sets up what belongs to each core alone: the register windows, the vector base, the
   floating-point unit, its interrupt mask, the guard of its stack, and the rule against empty addresses. [AUR]
   Its interrupt routes were cleared by core 0 before the start, because of [fault 3.16](#faults-of-this-chip).
8. Core 1 says that it runs. If that does not happen within 1 second, the program ends in a panic with that reason.

Core 0 does not wait for it. On the board, core 1 runs the program after 0.7 ms.

### Stop

There are two ways, and they differ a lot.

- **Ask (park).** Core 0 raises an interrupt on core 1. Its handler says "I am parked" and stays in a loop in RAM
  with interrupts masked. In step 2, core 1 can only get there when it holds no lock, because every lock masks that interrupt.
- **Force (stall).** Core 0 writes the pattern `86` in two RTC registers, `21` in `SW_CPU_STALL` (`3FF480AC`) and `2` in
  `OPTIONS0` (`3FF48000`). [HAL], [PAC] Core 1 stands still at any instruction, also inside a lock. The lock then
  never opens. [EMU]

**This pattern stays through a restart by software.** In the emulator, `3FF480AC` was still `02100000` and `3FF48000` still
`2` after one. [EMU] `APPCPU_CTRL_C` is another switch and does not end it. So the start has to clear both registers, or core 1
never runs again until the power is off.

**If core 1 makes the restart, core 0 is the one that stands still.** Core 0 must be reset and let go again, or the
device never starts. ESP-IDF resets core 0, ends its stall, and resets core 1 last (`esp_restart_noos`). [IDF]

**A third way is reset.** Core 0 can hold core 1 in reset with `APPCPU_CTRL_A`. That leaves nothing behind for the next start.
There is no such switch for core 0. ESP-IDF also resets the other core before it stalls it, because a core that is
stalled in the middle of `s32c1i` could block a part of the RAM. [IDF]

**The board showed exactly that.** Core 1 stopped core 0 by the pattern alone, and in 2 of 50 panics it then hung itself: no
record, and the watchdog ended it. A probe that kept core 0 inside `s32c1i` got there in 53 of 300 tries, and in the 30 cases that were looked at, always at
the first use of RAM or registers after the stop. With core 0 in plain loads and stores it was 0 of 300. With `s32c1i` on another word of RAM it was
0 of 150, and we do not know why. Now core 1 resets core 0 in the same write that stalls it, and the same probe gave 0 of 300.

So only a panic and a restart may force, and core 0 does it by reset. Everything else asks. A program cannot stop core 1 for good in step 2.
Nobody needs that yet.

### What each core has, and what both share

| Part | For each core | What it means for us |
|---|---|---|
| Registers, vector base, interrupt mask | Own | Masking stops nobody on the other core |
| Vectors | The base can be the same | The code behind them has one stack and one table today, see below |
| Interrupt routes | Own table: core 0 from `3FF00104`, core 1 from `3FF00218`. [PAC], [EMU] | Core 1 gets only two: the signal from core 0, and the timer against [fault 3.15](#faults-of-this-chip) |
| Requests by software | Four, for either core. [AUR], [PAC] | The first is for core 0, the second for core 1. All four share registers with the rest of [fault 3.16](#faults-of-this-chip) |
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
| `3FFE4350` to `3FFE7E30` | 15,072 bytes | Around the ROM's first stack of core 1. The ROM gave it `3FFE7DC0`. [EMU] It is free once core 1 has left the ROM. The board showed that |

**The bootloader lies in that cache.** It is over when the program runs, so core 1 may take the RAM then. ESP-IDF
does the same: its bootloader also runs from `40078000`. [IDF] No program uses these 32 KiB today, because our memory
map leaves them out. [AUR]

The way back matters more. After each reset, the ROM loads the bootloader into that RAM again, so the
cache of core 1 must be off by then. The register list gives "off" as the value after a reset. [PAC] In the
emulator, the "on" bit was still set after a restart by software. [EMU] So our restart switches it off first,
and the board showed that a reset by the watchdog, which cannot do that, is safe as well.

RTC fast memory can be reached only by core 0. [IDF] We do not use it. Crash records are in the slow half.

## Step 1 as it is built

Core 1 runs one function of the program. [The page for programs](../apps/docs/content/docs/kernel/second-core.md) says how to ask for it.
It is in the ESP32 port, behind the feature `second-core`. The `auris` package gets it with step 2.

| Part | What was chosen, and why |
|---|---|
| What may run there | `fn(SecondCoreCx) -> !`. Calls that wait or send want a `ThreadCx` or `IsrCx`, so they do not compile there. The calls of the kernel that want none end in a panic on core 1. So do drivers that mask interrupts, serial input, and the watchdog. Setting the level of a pin and `println!` work there |
| Shared data | Atomics only. Neither the kernel's lock nor the chip's is needed yet, so neither is built |
| Fault 3.16 | Only core 0 touches `3FF00000` to `3FF1EFFF`. Core 1 answers through RAM. It uses these registers only once the end of the program is its own. `reg::read` and `reg::write` check the address, so a new driver is covered too. They do not cover a raw pointer in `unsafe` code, or the closed radio library, which stays on core 0 |
| Vectors | **The same table for both cores.** The code for register windows works on any core. Level 4 is used for the stop of core 1, and on both cores for the repair of fault 3.15. A fault asks which core it is on. So 1 KiB is saved, and the usual interrupts of core 0 do not get slower |
| Stack | From the program, with its own type and the guard register. There is no interrupt stack: the handler for the stop uses none |
| Stack for a fault | Below `3FFE7DC0`, the old stack of the ROM for core 1. The board showed that it is free |
| Stop for flash | By an interrupt of level 4 and three counters: asked, answered, go on. Numbers instead of flags, so an old answer never counts for a new question. Core 0 counts how many windows are open, one inside another, and core 1 goes on after the outermost. The request is `Source::SOFTWARE[1]`, and with core 1 running it is refused to the program |
| Panic or fault | The first core puts its mark into one word with a compare and store, and the other waits for ever. Core 0 stops core 1 by reset. Core 1 stops core 0 with the pattern `86` and a reset in one write, [for a reason](#stop). The core that ends the program first switches off its own interrupts of level 4. The watchdog is started before that and again after it, because until then the other core can feed it or lock its registers |
| Restart | The same, then one write that resets core 0, ends its stall and resets the chip |
| Crash record | The old form. The thread is called `core 1`, and the message ends with the thread that core 0 ran if all of that fits. After a bad read or write it usually does not. So `auris inspect crashes` of any version can read it |
| Fault 3.15 | [The repair](#fault-315-in-detail), every 20 ms. With the feature, `cpu::masked` masks level 1 to 3, so that it does not hold the repair up. Only the read of the serial FIFO still masks all levels, because of fault 3.21 |
| Clock | Read without masking: upper half, lower half, upper half again. If the upper half has changed, once more |

**Step 2 has to change two of these.** A stop at level 4 can come in the middle of a kernel section, so it must become level 3, which every
lock masks. Then core 1 also needs an interrupt stack, for thread switches.

**What the emulator showed on the way.** It does not hold a core in reset, so a stop by reset also needs the simple stall there. After a restart, core
1 stands in the middle of the old program, so the start resets it once more. Neither should matter on the chip. Clearing the first address
after the start stopped core 1, so it stays as it is. The repair of fault 3.15 is off there, because each core would wait for a whole
turn of the other one.

**What is left out:** the supervisor's signal to core 1, and the comparison with the reference manual.

### What the board showed

One board with chip revision 3.1, on 29 December 2026. All numbers are in
[one file](../benchmarks/second-core-esp32.txt). The programs are `second-core-test` and `second-core-bench`.

| What | Result |
|---|---|
| Start | Core 1 runs the program after 0.7 ms |
| Park and release core 1 | 4.5 µs and 2.8 µs |
| A flash window with core 1 | About 7 µs longer. Writing a page takes 304 µs instead of 253. An erase takes as long as before, 11 to 24 ms, and core 1 stands still for all of it |
| The check of a label code | 242 ms on either core. On core 1, core 0 keeps all of its time |
| The repair of fault 3.15 | 0.07 % of each core. An interrupt on core 0 can come 14 µs later because of it |
| [Fault 3.15](#fault-315-in-detail) | **Never came**, with or without the repair |

**One fault was found and repaired:** a panic on core 1 sometimes left no record, [see above](#stop).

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

- **The exact steps.** The lock has an owner, a "want" of each core, and whose turn is next.
  1. Mask level 1 to 3, and set the own "want".
  2. Take the lock if it is free, and the other core does not want it or the turn is ours. Then clear the own "want".
  3. Otherwise look at the interrupts that wait for this core. If there is one, and interrupts were allowed before the call,
     **clear "want" first**, allow interrupts, let them run, and begin again at step 1.
  4. Otherwise go to step 2.
  5. On the way out: give the turn to the other core, free the lock, then allow interrupts.
- **Why "want" is cleared first.** Without that, two cases stop the device for ever. A waiting core is parked or runs a long
  handler while the turn is its own, so the other core cannot take a free lock. Or a handler on the same core wants
  the lock too, and stands behind the thread that it has interrupted. Both cases belong into the search over
  all orders of steps.
- **It is fair only for a core that waits masked.** Such a core waits for at most one section of the other. A thread that lets its
  interrupts run begins again, and loses its place. Its limit is one section for each time that an interrupt comes, and the
  time of its own handlers.
- **It can be nested.** The lock remembers its core, and only the outermost exit opens it.
- **Nobody waits for anything else inside it.** Above all, no core asks the other to park while it holds the lock:
  the other may be waiting for that lock.
- **`critical-section` gets a lock of its own.** Async tasks and packages use it, and what they do inside is the code of the program:
  it runs from flash, and nobody has measured it. With the kernel's lock, it would delay every thread on the other core for as long
  as it likes. Kernel calls inside `critical_section::with` stay possible, because the order of the locks is fixed:
  first that of `critical-section`, then the kernel's, then the chip's.

### How long a core can wait

`kernel-test` fails on the board if a section or the inner part of a thread switch takes longer than 10 µs. [AUR] This limit is for
**the kernel's own sections**. They lie in RAM. It is not a promise about the code of a program, about drivers, or about
`critical-section`.

- **An interrupt handler that calls the kernel** can start its work up to 20 µs late instead of 10: the rest of a
  section on its own core, and one of the other core.
- **A thread switch would be worse.** Today it enters four sections: `act`, `stack_check`, `on_switch` and
  `current_index`. The last three run with interrupts masked all the time, so each could wait 10 µs: up to 30 µs.
  That is more than the gate for "interrupt to waiting thread", 20 µs for 99 of 100 samples.
- **So the switch becomes one section first**, for one core too, and before any lock is built. Then it waits once. That changes programs
  without the second core, so it is a commit of its own, with its own measurement.

5.2 µs were measured on one core from the interrupt to the thread. The longest case will grow by up to 10 µs with one section.

The lock also joins what was separate. **A thread with a low priority on core 1 can now delay the most urgent
thread on core 0**, for one section.

### What masking no longer does

Today, "interrupts are masked" also means "nobody else runs". With two cores that is wrong. These places rely on it, and
each has to be changed or kept to core 0:

| Place | With two cores |
|---|---|
| All kernel data, `thread.rs` and `sync.rs` | Behind the kernel lock |
| `critical-section` in `crates/async` | Uses the port functions of the kernel today. Gets [its own lock](#how-it-works) |
| Calls that take several sections, the flag `busy` | [One section](#calls-with-several-sections) |
| Clock: copy the counter, read two halves | Reads the upper half again and repeats if it changed. No lock |
| Second timer, random numbers, clock set-up | Core 0 only. The clock is set before core 1 starts |
| Pins: registers that several pins share | A second small lock for the chip |
| ADC | A driver may be called on either core. Its interrupt comes to core 0, and its shared data goes behind the chip's lock |
| I2C | **Core 0 only** in step 2, see below |
| Serial output of whole lines | Behind the chip's lock, except in a crash |
| Serial input and [fault 3.21](#faults-of-this-chip) | Core 0 only, all levels masked, as now |
| Interrupt set-up: routes, handler table | Core 0 only |
| Flash windows | Core 0 only, with core 1 parked |
| Radio: packets, services, calibration | Core 0 only |

**The first transfer over I2C sets up its interrupt.** `connect` writes the route of core 0, and enables the line on the core that
runs it. On core 1, the route and the line would belong to different cores, and the transfer would wait until its time limit. Every
driver that calls `connect` on first use has this fault. Two ways out: connect all of them at the start on core 0, or
send the request to core 0. Until one is built, such a driver refuses core 1. New drivers have to be checked for the same pattern.

The section with the chip's lock calls no kernel function.

Any other `unsafe impl Sync` whose reason is "only one core runs" has to be found as well. That list is the first task of step 2, and goes into
the code review. In step 1, the kernel's sections, `cpu::masked` and the routes of interrupts refuse core 1 as a whole.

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

Some calls take several short sections, so that interrupts can come in between. Meanwhile a flag, `busy`, keeps other
threads from running. An example: a mutex is given to its first waiter, then the other waiters are told their new holder. On two cores,
the new holder could already run on core 1 and give the mutex away again, before the first call has finished. The waiters would then
point at the wrong thread.

"The other core waits until `busy` is clear" is not enough. A program may call the kernel inside a section, for example unlock a
mutex or set flags. It holds the lock then and waits for `busy`, and the core that has set `busy` needs the lock to finish. Both wait
for ever.

**The rule: with two cores, such a call is one section from its begin to its end.** Then there is no `busy` between cores, and nothing to
wait for inside a section. The price is a longer section when many threads wait. How long is measured with 31 waiters, before
the rest of step 2 is built. If it does not fit into 10 µs, the other core has to finish the work it finds ("helping"), which is
harder to get right. Refusing such calls inside a section is not an option: async tasks wake threads there today.
The search over all orders gets this case, with the caller inside a section already.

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

- **The vectors:** step 1 shares one table. Once core 1 has interrupts of level 1 to 3, their code has to ask which core it is on, or core 1
  gets its own copy, 1 KiB of instruction RAM. The size and the time of both decide in step 2.
- **Interrupt stack:** 4,096 bytes, the same as core 0.
- **Idle thread:** 2,048 bytes, the same as core 0.
- **Fault stack:** core 0 uses 11 KiB of the ROM's old stack. Core 1 can use its own part of that RAM.

**The second idle thread takes one of the 32 places for threads.** The `auris` package counts on two of its own, and lets a program have 30
(`MAX_APP_THREADS`). So a program with the second core has 29. The build has to count that, or a full program would fail at its start.

All three stacks take about 14 KiB, and could lie in the 15,072 bytes at `3FFE4350`. Then they cost nothing in main RAM. That needs the
memory test of `bare-start` on the board first. Until then the first two are in main data RAM.

## Flash

A flash write needs both caches off. A core that fetches from flash meanwhile gets wrong instructions or a cache
fault. `chip/src/flash.rs` already demands in its safety rule that the second core is stopped.

1. The thread on core 0 **first holds back thread switches** and its handlers in flash, as now. From here on, the stop belongs to this thread.
2. It asks core 1 to park, without any lock. Handlers in RAM go on.
3. Core 1 parks in RAM. If it does not answer within 10 ms, the program ends in a panic that names this. No other thread can run
   on core 0 in that time, so the limit counts only core 1 and the handlers in RAM of core 0.
4. Core 0 waits until the cache of core 1 is idle. Then it switches off both. [IDF]
5. It writes one page or erases one sector, clears both caches, and switches them on.
6. Core 1 goes on, and then core 0 lets its own threads switch again. Between two sectors both cores run, as threads do today.

**The order of 1 and 2 matters.** The other way round, a thread could ask, and be interrupted by a more urgent one before it uses flash. That one opens its
own window, and lets core 1 go on at its end. The first thread then writes flash while core 1 runs from it. A restart by the
program needs the same: first keep every other thread away, then stop core 1.

ESP-IDF does the same: a mutex, no thread switches, a call to the other core, a loop in RAM there, then both caches off. [IDF]

- **Core 1 stands still for the whole window.** An erase took up to 23.8 ms on the board, and one page up to
  0.6 ms. [AUR] The supervisor counts on up to 0.4 s for an erase. [AUR]
- **Some reads count too.** Our driver also reads flash directly with the cache off. Settings do that. So reading a setting parks core 1 as well,
  for a much shorter time.
- **Only core 0 uses flash directly**, for reads as well as writes, because a read of this kind switches the caches off too. On core 1,
  `read`, `program` and `erase_sector` of a windowed flash return the error `WrongCore`. `flash_window` runs a function of the program and has
  no error to return, so it ends in a panic there. A thread on core 1 sends its request to a thread on core 0. Constants
  in flash are not concerned: core 1 reads them through its cache. Two cores that may both open a window could wait for each other, and the
  handlers in RAM of core 0 would have to go on while it is parked.
- **Later:** core 1 could go on in RAM during a write. That needs a check that a whole thread is in RAM. Not in v0.1.

## When something goes wrong

| Event | What happens with the other core |
|---|---|
| **Panic or fault on either core** | It first marks the report as its own. Then it starts the watchdog, stops the other core by force, switches outputs off, and reports as now. It takes no lock, because the other core may hold it. ESP-IDF has the watchdog first too [IDF] |
| **Both fail at once** | The first one reports. The other waits, and is stalled. A second failure on the same core still counts as a failure of the report |
| **Crash record** | It gets the number of the core, and the thread that each core was running. A record in the old form must still be readable after an update |
| **Stack overflow** | Two checks. The guard is a register of each core. It is set once at the start, and watches the main stack or the interrupt stack. The stacks of threads are checked at each switch: `stack_check` reads the last 32 bytes. Core 1 needs both |
| **Supervisor** | It stays on core 0, and threads on core 1 check in as before: that uses only atomics. New: each second it sends core 1 a signal, and the handler there has to answer. If there is no answer within the time limit, it leaves the record "core 1 does not answer" and resets |
| **Core 0 hangs** | The RTC watchdog resets the chip, as now |
| **Restart by the program, on core 0** | Mask everything, put core 1 into reset, switch its cache off, then reset the chip as now |
| **Restart by the program, on core 1** | Stop core 0 by force. Then reset core 0, end its stall and reset the chip, all in one write |
| **The next start** | Clears a stall that is left from before. The board has to show a panic on core 0, a panic on core 1 and a restart from each, always followed by a normal start |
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
| **3.16** Both cores use `3FF00000` to `3FF1EFFF` at once: an access can get lost | All, no repair | The signal between cores, interrupt routes and cache control are there. In step 1, only core 0 uses them. In step 2, every access goes behind a lock, or happens while core 1 is parked, with a memory barrier before it. A lost signal would be a lost wake-up, so this gets its own test |
| **3.15** Both cores use their caches. Of their four buses, one for code and one for data on each core, three ask for the same cache set at the same time, and all three miss: both cores lock up | 3.0 and 3.1, no repair | See below |
| **3.21** An interrupt during a read of a serial FIFO stops the bus for all cores | All | Already done: that read masks all levels. It stays on core 0. With two cores, a fault here stops both |
| **3.17** The FIFO's own counter can be wrong | All | Already done |

### Fault 3.15 in detail

Any interrupt frees the two cores again. In a critical section, our levels 1 to 3 are masked, so it takes one of level 4
or 5. Espressif's repair: a timer interrupts both cores at that level, and they then wait for each other in three short
stages.

- ESP-IDF turns it on only if the program uses external RAM on two cores, every 20 ms. [IDF] esp-hal also has it only
  for external RAM. [HAL] The description of the fault itself does not name that limit.
- We have no external RAM. The kernel's own sections have their code and data in internal RAM, so they do not use the cache.
- But other sections run from flash: those of `critical-section`, with the code of async tasks and of the program, and those of drivers, such as
  for pins. And outside of sections, Auris has no regular
  interrupt: with nothing to do for a second, two cores could stand for a second.

**The repair is built in**, and runs as long as core 1 does. No program has to ask for it.

- **What it uses:** timer 0 of timer group 1, and line 24 with level 4 on each core. [PAC] The handlers are in RAM, and use no stack.
  With the feature, `cpu::masked` masks level 1 to 3 instead of 1 to 5.
- **What happens every 20 ms:** the timer interrupts both cores. First both wait until their writes are through. Then core 0
  waits while core 1 goes on, and then core 1 waits while core 0 goes on. These are the three stages of [ERR]. The 20 ms are from [IDF].
- **How long a core waits:** 7 µs or more. The time comes from a formula in the comments of ESP-IDF, which gives 4.25 µs for our flash with
  two data lines at 40 MHz. [IDF] Faster flash needs less.
- **If core 1 does not come**, core 0 waits up to 21 µs, counts it and goes on. `second_core::repairs` of the chip package gives both counts.
- **During a flash window it waits.** Both caches are off then, so the fault cannot come.
- **A lock-up lasts up to 20 ms**, until the next interrupt of the timer. That is the longest delay that a program would see.

**What the board showed.** The repair came on time and never missed core 1. **But the fault itself never came, also without the
repair.** `second-core-bench` lets both cores go through code and constants in flash that all fall into one cache set, more than it can
hold, and masks the interrupts of core 0. It did that in six ways, 20 s each, about 1.6 million rounds on each core without the repair. The times show that
nearly every line came from flash.

**What no test can show:**

- That the fault cannot come without the repair. It only did not come here.
- That the repair frees two cores that are locked up. For that, the fault would have to come once. It follows Espressif's description, and
  that is all we have.
- Whether three misses ever came at the same moment. We know of no register that tells.
- Whether the fault needs external RAM. The description says "external memory", which flash is too. ESP-IDF and esp-hal have the repair
  for external RAM only, and give no reason that we found.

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

**With it.** These are estimates, except where marked. Step 1 alone makes `kernel-test` larger by 3,360 bytes of instruction RAM and 2,252 bytes of other
code and constants, without starting core 1. Its data RAM grows by 36 bytes. Measured with the size of the parts of the program: vectors and `.iram`, then `.text` and `.rodata`, for
`cargo +esp build --locked --release --target xtensa-esp32-none-elf -Zbuild-std=core,alloc -p auris-bootloader-esp32 -p example-esp32-kernel-test`,
once as it is and once with `--features auris-kernel-esp32/second-core`.

| | Estimate |
|---|---|
| Flash | 3 to 5 KiB |
| Instruction RAM | 2 to 3 KiB, of which 1 KiB is for vectors |
| Main data RAM | About 6.5 KiB for two stacks and the data of core 1, or below 1 KiB with the ROM's old RAM |
| Fault stack of core 1 | In the ROM's old RAM, or up to 1.5 KiB in main data RAM until that is tested |
| Cache of core 1 | 32 KiB at `40078000`. Known from [IDF], and unused today |
| Threads | One place of 32 for the second idle thread |
| Kernel data | About 100 bytes. The kernel now has 3,396 of its limit of 4,096 bytes (measured) |
| Each critical section | 0.1 to 0.3 µs if the lock is free, up to 10 µs if not |
| Thread switch | 0.4 to 1.2 µs more with its four sections of today, so 4.4 to 5.2 µs. The limit is 5, and 4.0 were measured. **It can miss the limit.** As one section, 0.1 to 0.3 µs more |
| Waking a thread on the other core | 5 to 10 µs. The request goes through registers of [fault 3.16](#faults-of-this-chip), so it needs the chip's lock as well: 0.1 to 0.3 µs of that |
| Core 1 during a flash window | Stands still, up to 23.8 ms for an erase (measured on core 0) |
| Repair of fault 3.15 | 0.07 % of both cores (measured) |

Two cores are not twice as fast. Both share the RAM and the flash chip. How much a calculation really gains belongs into
the results of step 2.

## The steps

**Step 1: start and stop.** No threads on core 1, just one test function.

1. Compare all registers with the reference manual. **Open.**
2. Start, park, stall and restart, and the clock without a lock. **Built**, with the timer against fault 3.15. The chip's lock moved to
   step 2, because nothing needs it before.
3. Flash windows with core 1 parked. Panic and crash record with both cores. **Built.** The supervisor: **open.**
4. **Gate:** all rows for step 1 below pass on the board, and programs without the feature are the same to the byte.
   **Not met yet.** A core 1 that hangs with its interrupts masked is only noticed at the next flash window, because the supervisor is open, and
   so is point 1. The other rows [pass](#tests), and a chip with one core is not here. 30 of 31 programs without the feature are the same to the byte.
   The last one, `radio-start`, differs only by changes in its own source.

**What step 1 still needs:**

| Missing | What it would take |
|---|---|
| The supervisor's signal to core 1. Without it, a core 1 that hangs with its interrupts masked is only noticed at the next flash window | Core 0 sends core 1 a signal each second, and its handler answers, as for a flash window. No answer in time: the record "core 1 does not answer", and a reset. A check in `second-core-test`, then in the emulator and on the board. To decide: whether it runs whenever core 1 does, as the repair of fault 3.15, or only with the [supervisor](../apps/docs/content/docs/sdk/supervisor.md) of the program. It would not notice a loop with interrupts on |
| Point 1, the registers compared with the reference manual | The manual, which was not read. Then each register and bit of [How the chip does it](#how-the-chip-does-it) that step 1 uses, one by one |
| The row for a chip with one core on the board | Such a chip. Without one, the proof is the test on the computer and the emulator with changed fuses |

Fault 3.15 never came, so its repair stays unproven. That is not a row that fails: the row asks to try.

**Step 2: threads with a fixed core.**

1. The thread switch in one section, and calls with several sections in one, both measured on one core.
2. The kernel lock and the lists for each core, first on the computer with a simulated chip of two cores.
3. The port, signals, the idle thread and the end of a thread.
4. The feature, the attribute, `auris build`, an example and the reference pages.
5. **Gate:** all rows for step 2 pass on the board, the limits of K-03 are still met, `stress-test` runs 24 hours with
   both cores, and the radio keeps a connection for an hour.

The one-core kernel has not finished its own 24-hour run (K-02). That comes first, or a fault could belong to either.

## Tests

For step 1, `second-core-test` has passed in the emulator for: the start, right sums with atomics, the clock, a stop for each flash window, also one
inside another, new flash contents seen by core 1, two threads with windows, a core that does not park, panics and faults on each core with the other one standing still, a second core that fails while the first
one reports, calls that core 1 must not make, and restarts by each core. It ran 26 starts in a row.

Versions changed on purpose fail there, so the test sees these mistakes: core 1 asked to park before thread switches are held back, core 1 never asked,
core 1 let go at the end of an inner window, its cache left on or not cleared, a core that does not stop the other in a crash, one that does not wait
for the other's report, and each missing check of a call from core 1.

**What it does not show in the emulator:**

- **Both cores that fail at the same moment.** The emulator gives each core turns of 100 ms, so one is always long done. The test holds the first one up between its mark and
  the stop, to see the second one wait. On the computer, two threads race for the mark, with the real function. On the board, the test lets both panic at once 50 times, at slightly different moments. In one run core 0 was first 31 times, and core 1 19 times.
- **A time put together wrongly.** `second-core-test` moves the clock over the wrap of its lower half while both cores read it, 12 times in the emulator. A version that
  does not look at the upper half again was noticed there, but by only one wrong time on each core. So the proof is a test on the computer: it uses the real function that puts the halves together, with every way in which the other core can copy the time between its reads.
- **The wait until the cache of core 1 is idle**, and the second start of the watchdog in a crash. The emulator has neither the wait nor that watchdog. The board has both, but no test there takes them away to see what happens.
- **The repair of fault 3.15.** It is off there. On the board, the test measures on both cores how long the repair holds them, and fails if a
  core does not get its time alone. A run without the wait of core 0, and one without the wait of core 1, failed there.

**On the board**, `second-core-test` runs all of its checks, and `second-core-bench` has the rest of the rows for step 1:

| Row for step 1 | On the board |
|---|---|
| 1,000 starts | Passed: 1,000 in a row, after 940 restarts, 40 panics and 20 times that both cores hung |
| The bootloader after core 1 ran from flash | Passed, in the same starts |
| The ROM's old RAM of core 1 | Passed: two patterns, and no word changed during the 10 million signals and the 1,000 erases |
| Right sums with atomics | Passed. The lock comes with step 2 |
| A panic and a restart by each core | Passed, 50 times each, after the repair of the stop |
| Two threads with flash windows | Passed |
| The clock where its lower half wraps | Passed, 50,000 wraps |
| 10 million signals | Passed, none lost. Core 0 also used the registers next to it. Core 1 never uses these registers, so this does not try the fault itself |
| Fault 3.15 | It ran, and [the fault never came](#fault-315-in-detail) |
| 1,000 erases while core 1 runs from flash | Passed |
| A core that does not park | Passed |
| Two flash windows, one in the other | Passed |
| What core 1 must not use | Passed |
| A panic on both cores at once | Passed, 50 times |
| Core 1 hangs with interrupts masked | Passed for the next flash window, which leaves a record. Both cores hanging: the watchdog, with a record. **Without a flash window nothing notices it**, because the supervisor for core 1 is open |
| A chip with one core | No such chip here |

`radio-start` with the feature `second-core` also ran for a minute with core 1 busy all the time. The radio advertised, heard 1,105
advertisements of others and dropped none. No phone looked at what it sent.

"Emulator" means that a test can run there. It does not mean that it proves the rule on the chip.

| Step | Rule | Computer | Emulator | Board |
|---|---|---|---|---|
| 1 | Core 1 starts, also 1,000 times in a row after a restart, a panic and the watchdog | | Yes, without the watchdog | Yes |
| 1 | The bootloader starts well while core 1 was running from flash before the reset | | No, it does not show this cache | Yes |
| 1 | The ROM's old RAM of core 1 is free | | Yes | Yes, with the pattern test of `bare-start` |
| 1 | Two cores count to the right sum with atomics, and with a lock | | Yes | Yes |
| 1 | A panic on core 0, a panic on core 1, and a restart by each: a normal start with core 1 after every one | | Yes, but its cores do not stop in the way of the chip | Yes |
| 1 | Two threads of different priority open flash windows at once, and core 1 stands still in each | Every order of the steps of one stop | Yes | Yes |
| 2 | The lock is fair for a core that waits masked: it never waits for two sections | Every order of steps, by a small search of our own | No | Yes, longest wait measured |
| 2 | Nobody waits for ever: a waiting core is parked while the turn is its own, a handler wants the lock that its thread waits for, and a kernel call with several steps from inside a section | Every order of steps | No | `stress-test` |
| 1 | The clock never jumps while both read it, also where the lower half wraps | Every way to copy it between two reads | Yes, but it hits the moment only now and then | Yes, 50,000 wraps |
| 1 | No signal between cores gets lost (fault 3.16) | | No | Yes, 10 million, with other traffic on the same registers. Core 1 does not use them, so not the fault itself |
| 1 | Fault 3.15: try to provoke it, with code and constants of both cores in the same cache set, then with the repair | | No | Yes |
| 1 | Flash written while core 1 runs from flash. The contents and the program stay right | | Only the order of steps | Yes, 1,000 erases |
| 1 | A core that does not park ends in a panic with that reason | | Yes | Yes |
| 1 | Core 1 stays parked to the end of the outer one of two flash windows | | Yes | Yes |
| 1 | Core 1 cannot use registers of fault 3.16, the kernel, a driver or the watchdog, and the program cannot use its interrupt | The rule | Yes | Yes |
| 1 | Panic on core 1, on core 0 while core 1 holds each lock, and on both at once: one readable record each | The mark, with two threads | Yes, except at once: there the first one is held up | Yes |
| 1 | Core 1 hangs with interrupts masked: a record, then a reset | | Partly | Yes |
| 1 | A chip with one core: a clear reason | The decision | Yes, with changed fuses in the emulator only | No such chip here |
| 2 | A driver whose first use sets up an interrupt refuses core 1, or works there | | Yes | Yes |
| 2 | Direct flash access on core 1 gives its error, and `flash_window` its panic | | Yes | Yes |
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
| New drivers | Every place that masks interrupts as a lock, and the timers of group 1. **Timer 0 of group 1 belongs to the repair of fault 3.15** when core 1 runs |
| Compact log | A record written on both cores at once, and the number of the core |
| RISC-V | The port functions of the kernel. The lock and the number of cores have to stay optional there |

New drivers should give the reason next to each masked section: "against interrupts" or "against others". That
makes that search short.

## To decide

1. **One scheduler with fixed cores** (A), as recommended?
2. **Core 0 keeps the radio, flash writes, updates and all interrupts of peripherals** in v0.1?
3. **The feature `second-core` and `core = 1` at the thread**, and an error instead of a silent change on a chip with one core?
4. **The repair of fault 3.15 from the start**, although Espressif has it only for external RAM? It is built that way now, and costs 0.07 % of each core. It can
   delay an interrupt by 14 µs, which is more than the 10 µs that the kernel allows itself.
5. **The 24-hour run of K-02 on one core before step 2**?
6. **How much may the thread switch grow** for programs with the second core? The limit is 5 µs. With the four sections of today, 4.4 to 5.2 µs are expected, so it can miss
   it. Recommended: first join them into one section, which should give 4.1 to 4.3 µs, and then decide with the measured number.
7. Is step 2 part of v0.1, or only step 1? The PRD calls both candidates.
