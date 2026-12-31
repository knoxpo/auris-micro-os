# All kernel names

This reference explains each type and each call: what it is, what it takes, what it returns and when it fails. The signatures and most of the text come straight from the code.

Programs get nearly all of these names from the package `auris`. The few that only `auris-kernel` has are on [Start and flash windows](/docs/kernel/reference/system.md).

| Name | What it is |
|---|---|
| [`current_index`](/docs/kernel/reference/system.md#currentindex) | The number of the running thread, as for `info`, if the kernel has started. |
| [`Deadline`](/docs/kernel/reference/time.md#deadline) | How long a call may block. |
| [`Duration`](/docs/kernel/reference/time.md#duration) | A length of time, counted in whole microseconds. |
| [`EventFlags`](/docs/kernel/reference/messages.md#eventflags) | 32 flags that threads can wait for. |
| [`find`](/docs/kernel/reference/threads.md#find) | The thread with this number, as for `info`, if it is one of `threads`. |
| [`flash_window`](/docs/kernel/reference/system.md#flashwindow) | Runs one flash operation while nothing else uses flash, and tells the listener before and after. |
| [`FlashWindow`](/docs/kernel/reference/system.md#flashwindow-1) | What a listener hears about a flash operation. |
| [`Full`](/docs/kernel/reference/messages.md#full) | The queue was full. |
| [`info`](/docs/kernel/reference/context.md#info) | Describes the thread in slot `index`, or `None` if the slot is free. |
| [`Instant`](/docs/kernel/reference/time.md#instant) | A point in time, counted in microseconds since the start of the chip. |
| [`is_alone`](/docs/kernel/reference/threads.md#isalone) | Whether every other thread waits for something. |
| [`IsrCx`](/docs/kernel/reference/context.md#isrcx) | Proof of running in an interrupt handler. |
| [`longest_flash_window`](/docs/kernel/reference/system.md#longestflashwindow) | How long the longest flash window so far has lasted. |
| [`MAX_THREADS`](/docs/kernel/reference/threads.md#maxthreads) | The most threads that can exist at a time, the idle thread included. |
| [`Mutex`](/docs/kernel/reference/locks.md#mutex) | Protects data that threads share. |
| [`MutexGuard`](/docs/kernel/reference/locks.md#mutexguard) | Unlocks the mutex when dropped. |
| [`NAME`](/docs/kernel/reference/system.md#name) | The name of the system, for the first line that it prints. |
| [`NoRoom`](/docs/kernel/reference/threads.md#noroom) | All thread slots are in use. |
| [`on_flash_window`](/docs/kernel/reference/system.md#onflashwindow) | Sets the function that hears about every flash window, in the thread that opens it. |
| [`Priority`](/docs/kernel/reference/threads.md#priority) | How urgent a thread is: 1 to 31, and a higher number wins. |
| [`processor_time`](/docs/kernel/reference/system.md#processortime) | The processor time of the thread in slot `index` so far, in microseconds. |
| [`Queue`](/docs/kernel/reference/messages.md#queue) | A first-in, first-out queue with room for `N` items. |
| [`RecursiveMutex`](/docs/kernel/reference/locks.md#recursivemutex) | A mutex that its holder may lock again. |
| [`run`](/docs/kernel/reference/system.md#run) | Runs async tasks in this thread for good. |
| [`Semaphore`](/docs/kernel/reference/locks.md#semaphore) | A number of permits that threads can take, give back and wait for. |
| [`slept`](/docs/kernel/reference/system.md#slept) | The chip slept for `us` microseconds on behalf of the running thread, and the clock was moved on by as much. |
| [`SLICE`](/docs/kernel/reference/threads.md#slice) | How long threads of equal priority run before taking turns. |
| [`spawn_raw`](/docs/kernel/reference/threads.md#spawnraw) | Adds a thread from raw parts. |
| [`Stack`](/docs/kernel/reference/threads.md#stack) | Memory for one thread's stack. |
| [`stack_check`](/docs/kernel/reference/system.md#stackcheck) | Returns the name of the running thread if it has overrun its stack. |
| [`start`](/docs/kernel/reference/system.md#start) | Starts the kernel with these threads. |
| [`Thread`](/docs/kernel/reference/threads.md#thread) | A thread declared at build time. |
| [`ThreadCx`](/docs/kernel/reference/context.md#threadcx) | Proof of running in a thread. |
| [`ThreadId`](/docs/kernel/reference/context.md#threadid) | Names a thread. |
| [`ThreadInfo`](/docs/kernel/reference/context.md#threadinfo) | What a debugger or a report wants to know about a thread. |
| [`TimedOut`](/docs/kernel/reference/time.md#timedout) | The deadline passed first. |
| [`VERSION`](/docs/kernel/reference/system.md#version) | The version of the kernel package. |
| [`Wait`](/docs/kernel/reference/messages.md#wait) | Which bits a thread waits for. |

## How to read an entry

```rust
pub fn acquire(&self, _cx: &ThreadCx, deadline: Deadline) -> Result<(), TimedOut>
```

- `&ThreadCx`: only a thread can make this call. With `&IsrCx`, only an interrupt handler can. See [who may call what](/docs/kernel/reference/context.md).
- `Deadline`: the call may wait, and this says for how long. See [time](/docs/kernel/reference/time.md#deadline).
- `Result`: the call can end in two ways, and the program has to say what it does in each.
- `const fn`: the call can fill a `static`, before the program starts.
- `-> !`: the function never returns.

In the code on these pages, a name with a dotted line leads to its explanation.
