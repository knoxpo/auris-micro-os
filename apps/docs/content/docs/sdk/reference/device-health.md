---
description: The supervisor, its check-ins and the crash records, with every call.
branch: phase/4-ota-core
code: [crates/auris/src/lib.rs, crates/supervisor/src/lib.rs, crates/crash/src/lib.rs, ports/esp32/start/src/lib.rs]
---

# Supervisor and crash records

[The supervisor](../supervisor.md) shows how to use these together.

::api crates/supervisor/src/lib.rs Supervisor
- new: Takes the check-ins of all threads that have to stay alive.
- self_test= The self-test after an update. All of these have to pass within 60 seconds, or the device goes back to the version before. They are asked only while a version is on trial.

::api crates/supervisor/src/lib.rs CheckIn
- new= `thread` is the name for the record, and `limit` the longest time between two calls, from 10 ms to an hour. Any other limit does not compile. Leave room for the threads that are more urgent, and for an erase of flash.
- check_in_at= As `check_in`, with a time that you pass.
- thread: The name for the record.
- limit: The longest time between two calls.

::api crates/supervisor/src/lib.rs Check

::api crates/crash/src/lib.rs Record as CrashRecord
- Record: What is known about one crash.
- to_bytes: The record as it is stored in flash.

::api crates/crash/src/lib.rs Kind as CrashKind
- Kind: Why the device was reset.

::api crates/crash/src/lib.rs StackUse
- new: Both numbers in bytes.

::api ports/esp32/start/src/lib.rs crash_record
- crash_record= Reads a crash record from flash. 0 is the latest one, 1 the one before it, and so on. `None` if there are not so many. The device keeps the last 16 in Micro, 4 in Lite and 2 in Nano.
