# Quick start

This page assumes that the [tools are installed](/auris-micro-os/docs/installation.md), and that your shell finds `cargo`.

## 1. Build the command

In the folder of the repository:

```bash
cargo build -p auris-cli
```

This makes `target/debug/auris`. Below, `$AURIS` stands for the folder of the repository:

```bash
export AURIS=$PWD
```

After an update of the repository, build the command again.

## 2. Create a project

In a folder outside the repository:

```bash
$AURIS/target/debug/auris new device --profile micro --target esp32-wroom-32 --os-path $AURIS
```

With `new` alone, it asks for the name, the profile and the board.

The [new project](/auris-micro-os/docs/cli/new.md) holds this program:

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

## 3. Run it on the board

Connect the board, then:

```bash
cd device
$AURIS/target/debug/auris flash --monitor
```

This builds the program and the bootloader, writes both, restarts the board and shows its output until you press Ctrl-C.

`auris flash` replaces what is in slot A. An update in slot B stays in flash but no longer starts. To see what would be written without touching the board, add `--dry-run` instead of `--monitor`.

## If it does not work

```bash
$AURIS/target/debug/auris doctor
```

[`auris doctor`](/auris-micro-os/docs/cli/doctor.md) checks the tools and the project, and says how to fix each problem.

## Next

- [Hello, line by line](/auris-micro-os/docs/sdk/hello.md)
- [Board files](/auris-micro-os/docs/boards/board-files.md) and [devices](/auris-micro-os/docs/sdk/devices.md), to connect a button or a light
- [Threads](/auris-micro-os/docs/kernel/threads.md) and [primitives](/auris-micro-os/docs/kernel/primitives.md)
- [What happens when a program fails](/auris-micro-os/docs/sdk/failures.md)
