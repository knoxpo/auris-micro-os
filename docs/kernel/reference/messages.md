# Queue and EventFlags

A **queue** carries values from one thread to another, in order. **Event flags** are 32 small lamps that are on or off, and a thread can wait for any mix of them.

Interactive on the website: Send and receive to see how a queue with four places fills and empties, and what happens at both ends.

```rust
static SAMPLES: Queue<u16, 8> = Queue::new();

fn sensor(cx: &ThreadCx, sample: u16) {
    if let Err(Full(lost)) = SAMPLES.send(cx, sample, Deadline::NOW) {
        println!("no room for {lost}");
    }
}

fn screen(cx: &ThreadCx) {
    if let Ok(sample) = SAMPLES.receive(cx, Deadline::NEVER) {
        println!("{sample}");
    }
}
```

## `Queue`

```rust
pub struct Queue<T, const N: usize>(/* private */);
```

A first-in, first-out queue with room for `N` items.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/sync.rs#L273)

### `Queue::new`

```rust
pub const fn new() -> Self
```

The queue is empty at first. `N` has to be at least 1.

### `Queue::send`

```rust
pub fn send(&self, _cx: &ThreadCx, item: T, deadline: Deadline) -> Result<(), Full<T>>
```

Gives the item back if there was no room in time.

Puts the item at the end. Waits while the queue is full.

### `Queue::receive`

```rust
pub fn receive(&self, _cx: &ThreadCx, deadline: Deadline) -> Result<T, TimedOut>
```

Takes the oldest item. Waits while the queue is empty.

### `Queue::try_send`

```rust
pub fn try_send(&self, _cx: &IsrCx, item: T) -> Result<(), Full<T>>
```

For interrupt handlers: puts the item at the end if there is room, and never waits.

### `Queue::try_receive`

```rust
pub fn try_receive(&self, _cx: &IsrCx) -> Option<T>
```

For interrupt handlers: takes the oldest item if there is one.

### `Queue::len`

```rust
pub fn len(&self) -> usize
```

How many items are in it now. Another thread can change that at any moment.

### `Queue::is_empty`

```rust
pub fn is_empty(&self) -> bool
```

Whether there is no item in it now.

## `Full`

```rust
pub struct Full<T>(pub T);
```

The queue was full. Gives the item back.

So nothing is lost: `Full(item)` has it, and the program can try again or drop it.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/sync.rs#L264)

## `EventFlags`

```rust
pub struct EventFlags(/* private */);
```

32 flags that threads can wait for.

Each flag is one bit of a `u32`, and the program decides what each one means.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/sync.rs#L378)

### `EventFlags::new`

```rust
pub const fn new() -> Self
```

All flags are off at first.

### `EventFlags::set`

```rust
pub fn set(&self, _cx: &ThreadCx, bits: u32)
```

Switches these flags on, and wakes each thread whose wait they end. The others stay as they are.

### `EventFlags::set_from_isr`

```rust
pub fn set_from_isr(&self, _cx: &IsrCx, bits: u32)
```

The same from an interrupt handler.

### `EventFlags::clear`

```rust
pub fn clear(&self, bits: u32)
```

Switches these flags off. It wakes nobody.

### `EventFlags::get`

```rust
pub fn get(&self) -> u32
```

Which flags are on now.

### `EventFlags::wait`

```rust
pub fn wait(&self, _cx: &ThreadCx, wait: Wait, deadline: Deadline) -> Result<u32, TimedOut>
```

Returns the bits that ended the wait. They stay set until somebody clears them. A
wait that they ended stays ended, even if they are cleared before this thread runs.

If the flags are on already, it returns at once.

```rust
const WATER: u32 = 1 << 0;
const POWER: u32 = 1 << 1;
static STATE: EventFlags = EventFlags::new();

fn start_pump(cx: &ThreadCx) {
    let both = Wait::All(WATER | POWER);
    if STATE.wait(cx, both, Deadline::NEVER).is_ok() {
        println!("water and power are there");
    }
}
```

## `Wait`

```rust
pub enum Wait {
    Any(u32),
    All(u32),
}
```

Which bits a thread waits for.

`Any` ends as soon as one of the bits is on, and `All` once every one of them is.

[In the code](https://github.com/knoxpo/auris-micro-os/blob/main/crates/kernel/src/sync.rs#L362)
