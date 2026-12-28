# Proposal: decorators for main, threads and tasks

Status: agreed on 28 December 2026, with the recommended answers. All four [steps](#steps) are built. What is
missing is every run on the ESP32, and a try in an editor. Before that, a trial outside of the repository
compiled every example here, see [what the trial showed](#what-the-trial-showed) and [what the real code
showed](#what-the-real-code-showed).

Today a thread is written in four places: a stack, a `Thread`, a line in `app!`, and the function. With
decorators, it is written once, above its function:

```rust
#[auris::thread(priority = 5, stack = 4096)]
fn level(cx: ThreadCx) -> ! { ... }
```

There are three:

| Decorator | On | What it does |
|---|---|---|
| `#[auris::main(...)]` | `fn` or `async fn` | The first thread of the program. It also lists the other threads, and names the supervisor |
| `#[auris::thread(...)]` | `fn` | One more thread |
| `#[auris::task]` | `async fn` | An async task, which runs inside a thread. Needs the feature `async` |

The goal is less to write and fewer ways to get it wrong, with the same program as the result. The
decorators add nothing at run time. Whatever they do can also be written by hand, and `app!` stays.

## Before and after

### hello

Before:

```rust
#![no_std]
#![no_main]

use auris::{Duration, Priority, Stack, Thread, ThreadCx, println};

static STACK: Stack<4096> = Stack::new();
static HELLO: Thread = Thread::new("hello", Priority::new(5), &STACK, hello);

auris::app!(HELLO);

fn hello(cx: ThreadCx) -> ! {
    let mut next = cx.now();
    loop {
        println!("hello, running for {} s", next.as_micros() / 1_000_000);
        next += Duration::from_millis(1000);
        cx.sleep_until(next);
    }
}
```

After:

```rust
#![no_std]
#![no_main]

use auris::{Duration, ThreadCx, println};

#[auris::main(priority = 5, stack = 4096)]
fn main(cx: ThreadCx) -> ! {
    let mut next = cx.now();
    loop {
        println!("hello, running for {} s", next.as_micros() / 1_000_000);
        next += Duration::from_millis(1000);
        cx.sleep_until(next);
    }
}
```

### Several threads: bench

Before. The bodies of the functions do not change, so they are left out here:

```rust
use auris::{
    Deadline, Duration, Mutex, Priority, Queue, Stack, Thread, ThreadCx, println,
    wiring::{ ... },
};

auris::board!();

static PANEL_STACK: Stack<4096> = Stack::new();
static PANEL: Thread = Thread::new("panel", Priority::new(7), &PANEL_STACK, panel);
/// Less urgent, so that a sensor never delays a button. Each has its own thread, so that neither waits
/// for the other.
static LEVEL_STACK: Stack<4096> = Stack::new();
static LEVEL: Thread = Thread::new("level", Priority::new(5), &LEVEL_STACK, level);
static VOLTS_STACK: Stack<4096> = Stack::new();
static VOLTS: Thread = Thread::new("volts", Priority::new(5), &VOLTS_STACK, volts);
/// The only one that prints, because it has to wait for the serial port.
static PRINT_STACK: Stack<4096> = Stack::new();
static PRINT: Thread = Thread::new("print", Priority::new(3), &PRINT_STACK, print);

auris::app!(PANEL, LEVEL, VOLTS, PRINT);

fn panel(cx: ThreadCx) -> ! { ... }
fn level(cx: ThreadCx) -> ! { ... }
fn volts(cx: ThreadCx) -> ! { ... }
fn print(cx: ThreadCx) -> ! { ... }
```

After:

```rust
use auris::{
    Deadline, Duration, Mutex, Queue, ThreadCx, println,
    wiring::{ ... },
};

auris::board!();

/// Has the board, and is the only one that switches a light.
#[auris::main(priority = 7, stack = 4096, threads = [level, volts, print])]
fn panel(cx: ThreadCx) -> ! { ... }

/// Less urgent, so that a sensor never delays a button. Each has its own thread, so that neither waits
/// for the other.
#[auris::thread(priority = 5, stack = 4096)]
fn level(cx: ThreadCx) -> ! { ... }

#[auris::thread(priority = 5, stack = 4096)]
fn volts(cx: ThreadCx) -> ! { ... }

/// Prints every new state, and all devices when one of them comes or goes, and now and then.
/// The only one that prints, because it has to wait for the serial port.
#[auris::thread(priority = 3, stack = 4096)]
fn print(cx: ThreadCx) -> ! { ... }
```

The function under `#[auris::main]` can have any name, and the thread gets that name. So a program with
equal threads does not have to call one of them `main`.

### Async tasks

A small program first. Before, as the documentation shows it today. It needs three more packages,
`auris-async`, `embassy-executor` and `embassy-time`:

```rust
use auris::{Priority, Stack, Thread, ThreadCx, println};
use embassy_time::Timer;

static STACK: Stack<16384> = Stack::new();
static MAIN: Thread = Thread::new("main", Priority::new(10), &STACK, main);
auris::app!(MAIN);

fn main(cx: ThreadCx) -> ! {
    auris_async::run(&cx, |spawner| spawner.spawn(blink().unwrap()))
}

#[embassy_executor::task]
async fn blink() {
    loop {
        Timer::after_millis(500).await;
        println!("half a second");
    }
}
```

After, with only `auris = { ..., features = ["esp32", "async"] }`:

```rust
use auris::{Spawner, embassy_time::Timer, println};

#[auris::main(priority = 10, stack = 16384)]
async fn main(spawner: Spawner) {
    spawner.spawn(blink().unwrap());
}

#[auris::task]
async fn blink() {
    loop {
        Timer::after_millis(500).await;
        println!("half a second");
    }
}
```

`async-test` before:

```rust
use auris::{MAX_THREADS, Priority, Stack, Thread, ThreadCx, info, println};

static STACK: Stack<16384> = Stack::new();
static MAIN: Thread = Thread::new("main", Priority::new(10), &STACK, main);
static LOW_STACK: Stack<2048> = Stack::new();
static LOW: Thread = Thread::new("low", Priority::new(2), &LOW_STACK, low);
auris::app!(MAIN, LOW);

fn main(cx: ThreadCx) -> ! {
    auris_async::run(&cx, |spawner| spawner.spawn(test().unwrap()))
}

#[embassy_executor::task]
async fn test() {
    timers().await;
    interrupts().await;
    sleeping().await;
    ...
}

fn low(cx: ThreadCx) -> ! { ... }
```

After:

```rust
use auris::{MAX_THREADS, Spawner, ThreadCx, info, println};

#[auris::main(priority = 10, stack = 16384, threads = [low])]
async fn main(_spawner: Spawner) {
    timers().await;
    interrupts().await;
    sleeping().await;
    ...
}

#[auris::thread(priority = 2, stack = 2048)]
fn low(cx: ThreadCx) -> ! { ... }
```

`bluetooth` starts the radio with calls that block, which an async task must not make. So its main stays a
plain thread, and starts the tasks itself. Before:

```rust
static STACK: Stack<16384> = Stack::new();
static MAIN: Thread = Thread::new("main", Priority::new(10), &STACK, main);
auris::app!(MAIN);

fn main(cx: ThreadCx) -> ! {
    static HCI: StaticCell<Hci<Radio>> = StaticCell::new();
    // SAFETY: nothing else in this program uses flash commands.
    let mut flash = WindowedFlash::new(&cx, unsafe { RomFlash::new() });
    let (radio, calibration) = match Radio::start(&cx, &mut flash) { ... };
    let hci = &*HCI.init(Hci::new(radio));
    auris_async::run(&cx, |spawner| spawner.spawn(bluetooth(hci).unwrap()))
}

#[embassy_executor::task]
async fn bluetooth(hci: &'static Hci<Radio>) { ... }
```

After:

```rust
#[auris::main(priority = 10, stack = 16384)]
fn main(cx: ThreadCx) -> ! {
    static HCI: StaticCell<Hci<Radio>> = StaticCell::new();
    // SAFETY: nothing else in this program uses flash commands.
    let mut flash = WindowedFlash::new(&cx, unsafe { RomFlash::new() });
    let (radio, calibration) = match Radio::start(&cx, &mut flash) { ... };
    let hci = &*HCI.init(Hci::new(radio));
    auris::run_tasks(&cx, |spawner| spawner.spawn(bluetooth(hci).unwrap()))
}

#[auris::task]
async fn bluetooth(hci: &'static Hci<Radio>) { ... }
```

Any other thread can run tasks of its own in the same way.

### A supervisor with check-ins

`supervisor-test` before. It has a macro of its own, to write less:

```rust
static WORKER_ALIVE: CheckIn = CheckIn::new("worker", LIMIT);
static TEST_ALIVE: CheckIn = CheckIn::new("test", Duration::from_millis(20_000));
static SUPERVISOR: Supervisor = Supervisor::new(&[&WORKER_ALIVE, &TEST_ALIVE]);

macro_rules! thread {
    ($thread:ident, $name:literal, $priority:expr, $entry:path) => {
        static $thread: Thread = {
            static STACK: Stack<4096> = Stack::new();
            Thread::new($name, $priority, &STACK, $entry)
        };
    };
}
thread!(WORKER, "worker", Priority::new(5), worker);
thread!(TEST, "test", Priority::new(6), test);
thread!(LOOP, "loop", Priority::MAX, busy_loop);
thread!(HANG, "hang", Priority::new(7), hang);
auris::app!(WORKER, TEST, LOOP, HANG; supervisor = SUPERVISOR);

fn worker(cx: ThreadCx) -> ! {
    loop {
        if !WORKER_STOPS.load(Relaxed) {
            WORKER_ALIVE.check_in(&cx);
        }
        cx.sleep(Duration::from_millis(230));
    }
}
fn busy_loop(cx: ThreadCx) -> ! { ... }
fn hang(cx: ThreadCx) -> ! { ... }
fn test(cx: ThreadCx) -> ! { ... }
```

After:

```rust
static WORKER_ALIVE: CheckIn = CheckIn::new("worker", LIMIT);
static TEST_ALIVE: CheckIn = CheckIn::new("test", Duration::from_millis(20_000));
static SUPERVISOR: Supervisor = Supervisor::new(&[&WORKER_ALIVE, &TEST_ALIVE]);

#[auris::thread(priority = 5, stack = 4096)]
fn worker(cx: ThreadCx) -> ! {
    loop {
        if !WORKER_STOPS.load(Relaxed) {
            WORKER_ALIVE.check_in(&cx);
        }
        cx.sleep(Duration::from_millis(230));
    }
}

#[auris::thread(priority = Priority::MAX.level(), stack = 4096)]
fn busy_loop(cx: ThreadCx) -> ! { ... }

#[auris::thread(priority = 7, stack = 4096)]
fn hang(cx: ThreadCx) -> ! { ... }

#[auris::main(
    priority = 6,
    stack = 4096,
    threads = [worker, busy_loop, hang],
    supervisor = SUPERVISOR,
)]
fn test(cx: ThreadCx) -> ! { ... }
```

`CheckIn` and `Supervisor` do not change. Two things do in this program: main is now the first thread of
the list, and `loop` is now called `busy_loop`, because the name comes from the function.

### The update thread

`update-test` before:

```rust
static UPDATE_STACK: Stack<{ update::STACK }> = Stack::new();
static UPDATES: Thread = Thread::new("updates", Priority::new(3), &UPDATE_STACK, updates);
static TEXT_STACK: Stack<4096> = Stack::new();
static TEXT: Thread = Thread::new("text", Priority::new(1), &TEXT_STACK, text);

static ALIVE: CheckIn = CheckIn::new("text", Duration::from_millis(2000));
static SUPERVISOR: Supervisor = Supervisor::new(&[&ALIVE]).self_test(&[("text", prints)]);

auris::app!(UPDATES, TEXT; supervisor = SUPERVISOR);

fn updates(cx: ThreadCx) -> ! {
    update::over_cable(cx, &PRODUCT, ready)
}
fn text(cx: ThreadCx) -> ! { ... }
```

After:

```rust
static ALIVE: CheckIn = CheckIn::new("text", Duration::from_millis(2000));
static SUPERVISOR: Supervisor = Supervisor::new(&[&ALIVE]).self_test(&[("text", prints)]);

#[auris::thread(priority = 3, stack = update::STACK)]
fn updates(cx: ThreadCx) -> ! {
    update::over_cable(cx, &PRODUCT, ready)
}

#[auris::main(priority = 1, stack = 4096, threads = [updates], supervisor = SUPERVISOR)]
fn text(cx: ThreadCx) -> ! { ... }
```

## What each decorator becomes

### `#[auris::thread]`

```rust
#[auris::thread(priority = 5, stack = 4096)]
fn level(cx: ThreadCx) -> ! { ... }
```

becomes:

```rust
fn level(cx: ThreadCx) -> ! { ... }

#[doc(hidden)]
#[allow(non_camel_case_types, clippy::empty_enums)]
enum level {}
impl level {
    const STACK: usize = 4096;
    const PRIORITY: ::auris::Priority = ::auris::Priority::new(5);
    const ENTRY: fn(::auris::ThreadCx) -> ! = level;
    pub const THREAD: &'static ::auris::Thread = {
        static STACK: ::auris::Stack<{ level::STACK }> = ::auris::Stack::new();
        static THREAD: ::auris::Thread =
            ::auris::Thread::new("level", level::PRIORITY, &STACK, level::ENTRY);
        &THREAD
    };
}
```

The function stays as it was written. Rust keeps names of types and of functions apart, so the empty type
`level` can stand beside the function `level`. It has the same visibility. This way `threads = [level]`,
`threads = [sensors::level]` and `use sensors::level` all find the thread by the name of its function, and
the macro never has to invent a name.

Whatever comes from the program is set outside the block with the statics. So a program can have a constant
`STACK` of its own, and write `stack = STACK`, and a thread can even be called `STACK` or `THREAD`.

An attribute `#[cfg(...)]` on the function is repeated on the type, so both come and go together.

### `#[auris::main]`

The same, and one more line that uses what `app!` uses today:

```rust
#[auris::main(priority = 7, stack = 4096, threads = [level, sensors::volts], supervisor = SUPERVISOR)]
fn panel(cx: ThreadCx) -> ! { ... }
```

adds, after the code from above:

```rust
::auris::__app!(
    ::core::option::Option::Some(&SUPERVISOR);
    panel::THREAD, <level>::THREAD, <sensors::volts>::THREAD
);
```

`<level>` only makes the message better if `level` has no decorator. The check for too many threads is
`::core::assert!`, so a macro `assert!` in the program does not replace it.

### `#[auris::main]` on an `async fn`

```rust
#[auris::main(priority = 10, stack = 16384)]
async fn main(spawner: Spawner) { ... }
```

becomes:

```rust
#[::auris::__embassy_executor::task(embassy_executor = ::auris::__embassy_executor)]
async fn main(spawner: Spawner) { ... }

#[doc(hidden)]
#[allow(non_camel_case_types, clippy::empty_enums)]
enum main {}
impl main {
    fn run(cx: ::auris::ThreadCx) -> ! {
        ::auris::run_tasks(&cx, |spawner| spawner.spawn(main(spawner).unwrap()))
    }
    const STACK: usize = 16384;
    const PRIORITY: ::auris::Priority = ::auris::Priority::new(10);
    const ENTRY: fn(::auris::ThreadCx) -> ! = main::run;
    pub const THREAD: &'static ::auris::Thread = {
        static STACK: ::auris::Stack<{ main::STACK }> = ::auris::Stack::new();
        static THREAD: ::auris::Thread =
            ::auris::Thread::new("main", main::PRIORITY, &STACK, main::ENTRY);
        &THREAD
    };
}
::auris::__app!(::core::option::Option::None; main::THREAD);
```

The names `cx` and `spawner` here belong to the macro, and hide nothing of the program. So main can also be
called `spawner`.

### `#[auris::task]`

It passes everything on to Embassy's decorator, and only fills in where that package is:

```rust
#[::auris::__embassy_executor::task(embassy_executor = ::auris::__embassy_executor)]
async fn blink() { ... }
```

Settings such as `pool_size = 2` go through.

## Decisions

### Main lists the other threads

| | A list on main | The linker collects them |
|---|---|---|
| What runs | Stands in one place | Has to be searched for in all files |
| A thread that nobody lists | The compiler warns at the function | Cannot happen |
| Order of the threads | As written | Up to the linker |
| A thread in a package | Runs if the program lists it | Starts by itself, and takes its memory, as soon as the package is linked |
| Too many threads | Does not compile | Only the linker or the start notices |
| Needs | What `app!` has today | A section in the linker script of every port, attributes that keep the statics, and other names of sections for the tests on macOS |

**Recommended: the list.** A program for a small device should say in one place what runs. The usual reason
for collecting is a forgotten thread, and the compiler already warns about that.

### Main is a thread

`#[auris::main]` is the first thread of the list, with a priority and a stack like the others.

The other way is a main that only starts the rest. It would need a thread and a stack too, just to end at
once, or it would run before the kernel does, where nothing may block. Most programs have one thread,
and that is main.

- **A plain main does not return.** It is `-> !`, like every thread. `cx.exit()` ends it, and the other
  threads go on. Its stack is not given back, because it is a static.
- **An async main may return.** The tasks that it has spawned go on. It may also be `-> !`.
- **An async main gets no `ThreadCx`,** because that is what the blocking calls need, and a task must not
  block. So it cannot call `check_in(&cx)` or `crash_record(&cx, ...)`. For a check-in there is a way today,
  which compiled in the trial: `ALIVE.check_in_at(Instant::from_micros(embassy_time::Instant::now().as_micros()))`.
  A program that needs more of `cx` first has a plain main that ends with `run_tasks`, like `bluetooth`.
- **Settings of the whole program** are here too, `threads` and `supervisor`, because there is one main.

### No default for the priority and the stack

Both must be there. The PRD asks for it: threads are declared with name, priority and stack size (KR-04).
A stack is often the largest part of a small program in RAM. A hidden default would be too much for one
thread, and too little for another, and nobody would have decided it. If one is missing, the message shows
what to write.

`priority` takes a number from 1 to 31, or a constant of that type, `u8`. `stack` takes bytes, as a number
or a constant.

### The name is that of the function

It shows up in crash records, in `info` and in the build report. There is no setting for another one. The
name in `CheckIn::new("sensor", ...)` is still written by hand. Making the check-in from the decorator too
would save one line, but hides what the supervisor watches. That can come later, if programs ask for it.

### `app!` stays

It is what the decorators use, so it does not go away, and no program has to change. Both also work together.
This is for a thread that is made in some other way, such as one with a name that is not a function:

```rust
static OLD: Thread = Thread::new("old", Priority::new(1), &STACK, old);

#[auris::thread(priority = 5, stack = 1024)]
fn new(cx: ThreadCx) -> ! { ... }

auris::app!(OLD, new::THREAD);
```

`Thread`, `Stack` and `Priority` stay public too. The documentation and `auris new` show the decorators,
and the page about the package keeps a short part about `app!`.

One hidden line changes: `__app!` takes its threads as `$thread:expr` instead of `$thread:path`. The text of
its check becomes "the program has more threads than auris::MAX_APP_THREADS", because it can now come from
main as well.

### Where the async layer comes from

`auris` gets the feature `async`, off by default. With it, the package passes on:

| From `auris` | What it is |
|---|---|
| `task`, and `async fn` under `main` | The decorators |
| `Spawner` | Embassy's |
| `run_tasks` | `auris_async::run`, for a thread that starts its tasks itself |
| `embassy_time`, `embassy_sync`, `embassy_futures` | The packages, in the versions that were tested together, as `embedded_hal` is today |

`auris` has a `Duration` of its own, that of the kernel, so Embassy's types stay behind the names of
their packages.

The feature is separate because it is not free: with it, and with nothing async in the program, `hello`
grew by 148 bytes of flash. Without it, a program stays the same to the byte.

The PRD says that application code is async by default (6.1). This does not go that far yet: the feature is
off, and the new project has a plain main. That was [decided](#decided) too.

This feature brings no Bluetooth. That stays a package of its own, as now.

## Mistakes and their messages

These are the real messages, from Rust 1.100.1. "At" is what they underline. All rows are tested, except
the last two, which `cargo check` does not show.

| Mistake | Message | At |
|---|---|---|
| `stack = 5000` | `evaluation panicked: a stack is a multiple of 16, at least 1024` | `5000` |
| `priority = 32` | `evaluation panicked: a priority is 1 to 31` | `32` |
| `priority = Priority::new(5)` | `mismatched types`, ``expected `u8`, found `Priority` `` | the value |
| No stack | `` `stack` is missing, such as `stack = 4096` `` | the decorator |
| No priority, or only `#[auris::main]` | `` `priority` is missing, such as `priority = 5` `` | the decorator |
| `prio = 5` | `` there is no setting `prio`. There are `priority`, `stack`, `threads` and `supervisor` `` | `prio` |
| `priority` twice | `` `priority` is there twice `` | the second one |
| `threads` on a thread | `` only `#[auris::main]` takes `threads` `` | `threads` |
| A thread that is not in the list | warning: `` function `level` is never used `` | the name of the function |
| A listed function without a decorator | `` cannot find type `level` in this scope ``, and as a note `` a function named `level` exists in another namespace `` | `level` in the list |
| A wrong name in the list | `` cannot find type `levle` in this scope ``, with the similar name | `levle` in the list |
| A thread twice in the list | `this thread is in the list twice` | the second one |
| Main in its own list | `main starts itself, so it does not belong in its own list` | main in the list |
| `threads = [level::THREAD]`, as `app!` takes it | ``no variant named `THREAD` found for enum `level` `` | `THREAD` |
| A type in the list | ``no associated function or constant named `THREAD` found for type `u8` in the current scope`` | the type |
| `threads = ["level"]` | ``only a name can stand here, such as `threads = [level]` `` | the text |
| `supervisor = &SUPERVISOR` or `Some(SUPERVISOR)` | ``only a name can stand here, such as `supervisor = SUPERVISOR` `` | `&`, or `Some` |
| `supervisor` names something else | `mismatched types`, ``expected `&Supervisor`, found `&u8` `` | the name |
| More than 30 threads | `evaluation panicked: the program has more threads than auris::MAX_APP_THREADS` | the decorator |
| No `cx`, or no `-> !` | `` a thread looks like `fn main(cx: ThreadCx) -> !`. It never returns, but can end with `cx.exit()` `` | the first line of the function |
| `cx: &ThreadCx` | `mismatched types`, `expected fn pointer, found fn item` | the name of the function |
| `fn main<T>` | `a thread cannot be generic` | `<T>` |
| `const fn` | `` a thread cannot be `const` `` | `const` |
| `unsafe fn` | `` the system starts this function, so it cannot be `unsafe` `` | `unsafe` |
| `extern "C" fn` | `a thread is a plain Rust function` | `extern "C"` |
| `async` on a thread | `` a thread is not async. Use `#[auris::task]`, and spawn the task in an async main `` | `async` |
| An async main without the feature | `` an async main needs the feature `async` of the auris package `` | `async` |
| `#[auris::task]` without the feature | `` cannot find `task` in `auris` ``, and as a note, `` the item is gated behind the `r#async` feature `` | `task` |
| An async main without a spawner | `` an async main looks like `async fn main(spawner: Spawner)` `` | the first line of the function |
| An async main that takes a `ThreadCx` | `mismatched types`, ``expected `ThreadCx`, found `Spawner` `` | the name of the argument |
| `#[auris::task]` on a function that is not async | Embassy's: `task functions must be async` | the function |
| The decorator on something else | `this belongs on a function` | the decorator |
| Two mains, or a main and `app!` | `` symbol `AURIS_APP_SUPERVISOR` is already defined `` | the first decorator |
| No main | The linker does not find `AURIS_APP_THREADS`, as today without `app!` | nothing in the program |

The compiler writes `r#async` in that note, because `async` is a word of Rust. The feature is called `async`.

Mistakes inside the body point to the right word, as without a decorator.

These are not as good as they should be:

- **Two mains** show only in `auris build`. `cargo check` and an editor find nothing. The same is true
  for two `app!` today.
- **No main** ends in a long message of the linker. That is not new either. `auris build` could recognise
  the name and say it in one sentence, for both ways of writing.
- **A thread that is `pub`** in a package gets no warning if no program lists it, because another program could.
- **A thread twice in the list** is only found if it is written the same way twice. `[level, crate::level]`
  compiles, and so does `crate::main` in main's own list. Then the kernel stops at the start with "two threads
  share a stack", as it does today for a thread that is twice in `app!`.
- **A `static OLD: Thread` made by hand in the list** is "cannot find type `OLD` in this scope". It needs
  `app!`, which the description of `main` says.
- **`#![forbid(warnings)]`** in a program gets a warning at each decorator, because the code there allows its type to
  be written small. The compiler says that this will be an error in a later Rust. `deny` is fine.
- **`_` as the name of the spawner** is refused by Embassy with "pattern matching in task arguments is
  not yet supported". `_spawner` works.

One thing to know: a module and a thread in the same file cannot have the same name, such as `mod level;` and
`fn level`. Rust says that `level` is defined twice, and shows both.

## What the trial showed

A copy of the work tree at commit `6a05488`, with the macros in `crates/macros`, about 220 lines. All six
programs from this page were built for the ESP32, before and after, with the settings of the repository.
These are the parts of the program that get loaded, in bytes, without debugging symbols:

| Program | Flash before | Flash after | RAM set to zero, before | After | All symbols together |
|---|---|---|---|---|---|
| `hello` | 41,608 | 41,608 | 13,228 | 13,228 | same size |
| `bench` | 64,644 | 64,648 | 25,580 | 25,580 | same size |
| `supervisor-test` | 49,184 | 49,192 | 26,552 | 26,552 | same size |
| `update-test` | 123,224 | 123,224 | 31,660 | 31,724 | same size |
| `bluetooth` | 402,536 | 402,536 | 92,912 | 92,912 | same size |
| `async-test` | 275,844 | 275,848 | 91,340 | 91,340 | 4 bytes more code |

For this table, the function in `hello` kept its old name. Called `main`, as at the top of this page, it has 41,604
bytes, because the name of the thread is shorter.

**They are not the same to the byte, and this is why.** Code, constants and variables have the same size, but
Rust and the linker order some of them by name, and the names changed from `HELLO` to `hello::THREAD`.
In `hello`, one record of 24 bytes has moved, and every address behind it with it. Renaming `HELLO` to
`THREAD` by hand, without any decorator, does the same. A different order also needs a few other bytes of
filler, which are the 4 and 8 bytes of flash and the 64 bytes of RAM. In `async-test`, main now gets the spawner,
which the old one did not. That is the 4 bytes of code.

**The decorators themselves add nothing.** Against a program where the code from
[above](#what-each-decorator-becomes) is written by hand, the loaded parts of `hello`, `supervisor-test`,
`update-test` and `bluetooth` are the same to the byte. In `bench`, all sizes are the same, but three
records of 24 bytes stand in another order.

**Who does not use them pays nothing.** The old `hello` with the changed `auris` package has the same bytes as
with the package of today.

The small async program from this page has 43,700 bytes of flash, 2,096 more than the `hello` from this page.

Also seen on the computer:

- Decorated programs compile with `#![forbid(unsafe_code)]`, also async ones.
- `app!` with old and decorated threads together, threads in modules, and a stack from a constant compile.
- The tests of today in `crates/auris/tests` still pass.
- Building `auris-macros` alone from nothing took 3.0 s, and 1.9 s without syn. This is once for each
  project, and again after `cargo clean`.

**Not done in the trial:** no decorated program ran, neither on the ESP32 nor in the emulator. The messages
are those of the computer's compiler, except the two that only a build shows. No editor was tried.

## What the real code showed

The sizes of `hello`, `bench`, `supervisor-test` and `update-test` are those of the trial. `hello` has its new name,
so it has 41,604 bytes of flash.
`buttons` and `onboard`, which the trial did not have, keep theirs: 41,684 and 41,992 bytes of flash, and 13,228
of RAM.

`bluetooth` keeps its size, 402,544 bytes of flash and 92,912 of RAM. `async-test` grew by 4 bytes to 275,852,
for the spawner that main now gets. As in the trial, the feature costs `hello` 148 bytes, and the small async
program has 43,700 bytes of flash. With D3 in the `auris` package but the feature off, `hello` and
`supervisor-test` are the same to the byte as before.

`async-test` still names two of Embassy's packages itself, `embassy-futures` and `embassy-time`. The test of the two
Bluetooth hosts is a file that it shares with `crates/bluetooth`, which does not know the `auris` package.
`bluetooth` names none.

A project that turns the feature on later does not have Embassy's packages in its `Cargo.lock`, because the first
build drops what the project does not use. The versions of Embassy itself are fixed, but Cargo would choose those of
the smaller packages below anew. Copying the file from the repository again keeps the tested ones, and the page
about async tasks says so.

In the emulator, with the decorators:

- `supervisor-test` passes, except the hang that needs the hardware watchdog, as before.
- `scripts/update_test.sh emulator` passes in Micro.
- `async-test` passes, and the small async program prints.
- `hello`, `buttons`, `onboard` and `bench` start and print. Nobody can press a button there, and `bench` names
  all seven devices as missing.

On the ESP32, with [these results](../benchmarks/decorators-esp32.txt):

- `supervisor-test` passes in all four profiles, also the hang that needs the hardware watchdog.
- `scripts/update_test.sh board` passes in Micro and both sizes of Lite.
- `scripts/recovery_test.sh board` passes in Micro and Nano, with the project of `auris new`.
- `async-test` and `hello` pass in Micro. `buttons` and `bench` start and print, with nothing connected.
- `bluetooth` starts to advertise. No phone looked for it.

`onboard` ran on the ESP32 later, with [a person at the button](../benchmarks/power-cuts-and-clock-esp32.txt).

## How it stays free

1. **The same to the byte.** `scripts/project_test.sh`, part of `scripts/check.sh`, builds a
   [small program](../crates/auris/tests/same_bytes) twice for the ESP32: once with the decorators, and once
   with the code from this page written by hand. Every loaded part has to be equal. It is there and not an
   example, because both have to be the same package with another `main.rs`: the name of a package is in the
   names that Rust and the linker order by.
   The program is like `supervisor-test`, with a supervisor and several threads, because that was equal in the trial.
2. **`hello` keeps its size.** `scripts/project_test.sh` already limits the size of the new project.
3. **`app!` is the reference.** The hand-written program goes through `app!`, so a change there is noticed too.

## What it means for

- **`MAX_APP_THREADS`:** the same check, because main uses the same macro. Main counts as one, so the list
  takes up to 29 more.
- **`forbid(unsafe_code)`:** still works in programs. The code that names the symbols for the port is in
  `auris`, as today.
- **rust-analyzer:** the function stays in the result as it was, even if a setting is wrong, and its body is
  passed on without being read. That is what completion needs. It still has to be tried in an editor before
  the proposal counts as done. The type `level` can show up beside the function in lists, although it is
  hidden from the documentation.
- **The build report:** it finds stacks by names that end in `STACK`, and the new ones do. The thread of a new
  project shows as `<device::main>::THREAD::STACK`.
- **The kernel and the ports:** no change.

## Packages

`syn`, `quote` and `proc-macro2` are agreed, for this only. All three are already in
`Cargo.lock`, because Embassy and TrouBLE use them. So the file gets no new package, only new lines that say
who uses what.

```toml
proc-macro2 = "=1.0.109"
quote = "=1.0.47"
syn = { version = "=2.0.119", default-features = false, features = ["full", "parsing", "printing", "proc-macro"] }
```

- **syn 2 and not 3:** both are in the lock file. The macros of Embassy and TrouBLE use 2.0.119, so an async
  program builds one syn and not two.
- **`full`** is there for the first line of a function. The body is not parsed.
- **No `derive` and no `extra-traits`.** Beware: another package can switch these on in the same build. In
  the trial, the macros first compiled only together with the async layer. So the tests have to build
  `auris-macros` alone as well.

They run only on the developer's computer, when the program is compiled. Nothing of them gets into the image.
`scripts/own_code.sh` leaves macros out for that reason. It knows one new case: a program with the
feature `async` holds Embassy's packages without `auris-bluetooth`. No example is such a program, so this
was tried by hand, once with the packages allowed and once without.

## Steps

| Step | What | Done when |
|---|---|---|
| D1, built | `main` and `thread` in `crates/macros`, and the change of `__app!` | `hello`, `bench`, `supervisor-test` and `update-test` are written with them, and pass in the emulator or on the ESP32 as before. The check for the same bytes runs in `check.sh`. Met. `bench` ran with nothing connected |
| D2, built | The messages | Every row of the table above that `cargo check` can show has a test. Met |
| D3, built | The feature `async`, with `task` and the async main | `async-test` and `bluetooth` use it. `async-test` passes on the ESP32. Without the feature, `hello` is the same to the byte. Met |
| D4, built | `auris new` and the documentation | The new project is the decorated `hello`, and builds outside the repository. The pages below are changed, and completion was tried in an editor. Met, except for the editor |

`auris new` takes its program from `hello`, so the new project is the decorated one since D1.
`scripts/project_test.sh` builds it outside the repository, and there also the small async program, with no
package beside `auris`.

`buttons` and `onboard` changed with D1. The tests of the kernel and the chip keep `app!`, so both ways stay
tested.

**Tests.** What compiles goes into `crates/auris/tests`, beside those of `app!`: threads in modules, a stack
from a constant, `cfg`, a supervisor, both ways together, and the order that the port finds. An async main,
its tasks and `run_tasks` run there on the simulated chip of the kernel's tests. For the messages,
`scripts/mistakes_test.py` compiles one [small file](../crates/auris/tests/mistakes) for each row, those with
the feature `async` [in a folder of their own](../crates/auris/tests/mistakes_async), compares the first line
and the place, and refuses every message that is not expected. The usual package for this, trybuild, is not
needed. Doc tests alone cannot do it, because `compile_fail` does not compare the text.

**Documentation that changed:** the pages `sdk/hello`, `sdk/package`, `sdk/supervisor`, `kernel/threads`,
`kernel/async-tasks`, `ota/cable`, `quick-start` and `how-it-works`, and in the site's `src` the files
`emulator.ts` and `scene-files.ts`, which show programs. Also `system-layers.tsx`, which named `app!`, and
`demos/cli-emulator.tsx`, whose messages name the thread, and
`cli-data.json`, because the name of the stack in the build report is another one. The comments in
`crates/auris/src/lib.rs` changed with D1. `kernel/async-tasks` and `sdk/package` said that async is not part
of the package, which D3 ended. The [roadmap](../docs/roadmap.md) gets one item for this with D1.

## What it does not do

- **No board as an argument.** The PRD shows `async fn main(board: Board, sys: System) -> Result<Never>` as an
  illustration. Here, a program still calls `board::Board::take()`. There is no `System` yet to pass on, and
  a second argument can come later without breaking a program.
- **No threads at run time.** All of them are known when the program is built. A task with `pool_size` is the
  way to have several of one kind.
- **No list per chip or profile.** `cfg` works on a thread, but not inside `threads = [...]`. Such a program
  writes two mains with `cfg`, or uses `app!`.
- **No renamed package.** The code says `::auris`, so a program cannot call the package something else. A macro
  is not told the other name.
- **No check for blocking calls in tasks.** That is a rule of the PRD (6.1), and a separate job.
- **No decorator for interrupts or for the self-test.**

## Decided

On 28 December 2026, all five as recommended.

1. **The list on main, or collected by the linker?** Recommended: the list.
2. **Must priority and stack always be there?** Recommended: yes, no defaults.
3. **What does `auris new` call the function?** Recommended: `main`, as in every other Rust program. The thread
   is then called `main` in crash records.
4. **When?** Recommended: D1 and D2 with phase 4, as asked. D3 can go beside them, because it changes no
   program that does not switch it on.
5. **Is async the default?** Recommended: not yet. The feature stays off and `auris new` makes a plain main, because
   the small async program needs 2,096 bytes more flash and a larger stack. Look at it again once drivers are async.
