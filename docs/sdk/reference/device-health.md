# Supervisor and crash records

[The supervisor](/docs/sdk/supervisor.md) shows how to use these together.

## `Supervisor`

```rust
pub struct Supervisor { /* private */ }
```

What to watch. Belongs in a static.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/supervisor/src/lib.rs#L89)

### `Supervisor::new`

```rust
pub const fn new(threads: &'static [&'static CheckIn]) -> Self
```

Takes the check-ins of all threads that have to stay alive.

### `Supervisor::self_test`

```rust
pub const fn self_test(mut self, checks: &'static [Check]) -> Self
```

The self-test after an update. All of these have to pass within 60 seconds, or the device goes back to the version before. They are asked only while a version is on trial.

## `CheckIn`

```rust
pub struct CheckIn { /* private */ }
```

The sign of life of one thread. Belongs in a static.

It says that the thread goes around its loop, not that it does the right thing. So call it once
in the loop, and never from another thread or a timer.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/supervisor/src/lib.rs#L20)

### `CheckIn::new`

```rust
pub const fn new(thread: &'static str, limit: Duration) -> Self
```

`thread` is the name for the record, and `limit` the longest time between two calls, from 10 ms to an hour. Any other limit does not compile. Leave room for the threads that are more urgent, and for an erase of flash.

### `CheckIn::check_in`

```rust
pub fn check_in(&self, cx: &ThreadCx)
```

Says that the thread still works.

### `CheckIn::check_in_at`

```rust
pub fn check_in_at(&self, now: Instant)
```

As `check_in`, with a time that you pass.

### `CheckIn::thread`

```rust
pub fn thread(&self) -> &'static str
```

The name for the record.

### `CheckIn::limit`

```rust
pub fn limit(&self) -> Duration
```

The longest time between two calls.

## `Check`

```rust
pub type Check = (&'static str, fn() -> bool);
```

A name for the record, and whether that part of the program works. It has to answer at once,
because it runs in the thread of the supervisor.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/supervisor/src/lib.rs#L86)

## `CrashRecord`

```rust
pub struct CrashRecord {
    pub kind: Kind,
    /// Counts the records on this device.
    pub sequence: u32,
    pub uptime_us: u64,
    /// The thread that was running, or the one that was late.
    pub thread: Text<THREAD_LEN>,
    pub message: Text<MESSAGE_LEN>,
    /// The instruction that failed, if there is one.
    pub address: Option<u32>,
    /// The first 8 bytes of the program's SHA-256, or zeros if they are not known.
    pub build: [u8; 8],
    /// The stack of `thread`.
    pub stack: StackUse,
    /// The thread with the least room left on its stack, and that stack.
    pub fullest: (Text<THREAD_LEN>, StackUse),
}
```

What is known about one crash.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/crash/src/lib.rs#L110)

### `CrashRecord::new`

```rust
pub fn new(kind: Kind, uptime_us: u64, thread: Text<THREAD_LEN>, message: &str) -> Self
```

A record of what is known at once.

### `CrashRecord::add`

```rust
pub fn add(&mut self, text: fmt::Arguments)
```

Adds to the message. What has no room is cut.

### `CrashRecord::to_bytes`

```rust
pub fn to_bytes(&self) -> [u8; RECORD_LEN]
```

The record as it is stored in flash.

### `CrashRecord::from_bytes`

```rust
pub fn from_bytes(bytes: &[u8; RECORD_LEN]) -> Option<Self>
```

`None` if the bytes are not a whole, undamaged record.

## `CrashKind`

```rust
pub enum CrashKind {
    Panic,
    /// The system hung and the watchdog reset it.
    Watchdog,
    /// A thread did not check in with the supervisor in time.
    Deadline,
    /// A new version did not show in time that it works.
    SelfTest,
}
```

Why the device was reset.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/crash/src/lib.rs#L27)

### `CrashKind::reason`

```rust
pub fn reason(self) -> &'static str
```

For people, in the middle of a sentence.

## `StackUse`

```rust
pub struct StackUse {
    pub used: u16,
    pub size: u16,
}
```

The most that a stack ever held, in bytes. Both are 0 if that is not known.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/crash/src/lib.rs#L130)

### `StackUse::new`

```rust
pub fn new(used: usize, size: usize) -> Self
```

Both numbers in bytes.

## `crash_record`

```rust
pub fn crash_record(cx: &ThreadCx, newer: u32) -> Option<Record>
```

Reads a crash record from flash. 0 is the latest one, 1 the one before it, and so on. `None` if there are not so many. The device keeps the last 16 in Micro, 4 in Lite and 2 in Nano.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/ports/esp32/start/src/lib.rs#L165)
