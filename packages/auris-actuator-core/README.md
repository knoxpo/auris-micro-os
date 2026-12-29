# auris-actuator-core

Auris pump and motor packages use these shared traits, error types and cooperative motion logic.
This package needs no heap and has no pin bindings. A concrete controller owns the pins.

## Driver contract

Implement `Drive` for start, idempotent stop and optional fault sensing. Implement the optional
`Speed`, `Reversible`, `Brake`, `Stepper` or `Servo` traits only where supported, and declare
them with `auris_actuator_core::capabilities!(Speed, Reversible);` inside `impl Drive`.
A speed or step controller suitable for flow control also implements `Variable`.

Start with inactive outputs. Check for faults before energizing a load. Stop must try to disable
the outputs even when fault reporting fails. `Motion` latches hardware and timing failures,
rejects restart until explicit clearance and attempts to stop when dropped. Process exit, a hung
thread, power loss and abrupt reset may bypass that cleanup. Use independent protection appropriate
for the load.

## Scheduling

The caller supplies monotonic microseconds. The scheduler emits at most one step transition
per update. It never makes up late steps in a burst. Its first rising edge follows direction
setup by at least three microseconds. The programmed rate is an upper bound. Actual pulse spacing
depends on the executor, I/O latency and concurrent activity. Use `next_edge_us` when scheduling
manually. Verify timing under the expected load before using a controller.

With the `background` feature, one static `Channel` per device holds eight commands, a status
snapshot and a priority stop flag. The queue returns `QueueFull` if full and `Busy` when another
thread holds its lock. No I/O is performed while holding the lock. A stop is accepted even if
the queue is full. The worker discards pending commands on its next poll. Read the status after
sending a command to see the result. The first successful status read consumes `last_error`.
A latched `fault` remains until cleared. The optional `runtime` feature adds the borrowed
`Device` interface.

## Verification

Preview. Host tests cover simulated controllers, scheduler arithmetic, command rejection and
fault handling. Check the generated firmware report for the actual flash, RAM and thread stack
costs. Timing and electrical behavior on physical controller boards remain unverified.
