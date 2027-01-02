---
description: Size, memory, start time and an hour with an iPhone, measured with the bluetooth example.
branch: main
code:
  - benchmarks/bluetooth-hour-iphone-227fd1c.txt
  - benchmarks/bluetooth-hour-2bf284e.txt
  - benchmarks/bluetooth-fa7c9ffdc383.txt
  - benchmarks/bluetooth-reference-iphone.txt
  - benchmarks/radio-start-cee4c15a6961.txt
---

# What was measured

All of this is from 27 December 2026, with the [`bluetooth` example](first-connection.md) unless a line says otherwise. The example was written anew since then, on the [interface for programs](device.md). Its image is 2,144 bytes smaller now, and its size and [its stack](device.md#what-it-needs) were measured again. Each result comes from one or a few runs on one board.

## An hour of one connection

| | iPhone | Mac |
|---|---|---|
| Connection held for | 3,600 s | 3,600 s |
| Paired | Yes | No, but in an earlier connection of 95 s |
| Lost connections | 0 | 0 |
| Numbers sent, one each second | 3,459 | None, the Mac did not subscribe |

The test stopped after the hour, not the connection. Before the hour with the iPhone, one attempt to pair failed and was ended after 53 seconds. A Mac was also near, so it is not known which device that was.

Results: [iPhone](../../../../../benchmarks/bluetooth-hour-iphone-227fd1c.txt), [Mac](../../../../../benchmarks/bluetooth-hour-2bf284e.txt).

## Memory while connected

| | At most | Of |
|---|---|---|
| Heap of the radio | 11,328 bytes | 49,152 |
| Stack of the thread with the host | 12,352 bytes | 16,384 |
| Stack of the controller's thread | 1,632 bytes | 5,120 |

These were the same with the iPhone and with the Mac. The heap did not grow during the hour. Pairing needs the most stack: before it, the thread with the host had used 9,180 bytes in the test with the Mac. The example has 24,576 bytes for that thread now, and used 11,872 of them when [an iPhone paired with the new version](https://github.com/knoxpo/auris-micro-os/blob/main/benchmarks/bluetooth-iphone-7647d94.txt).

[Espressif's example](size-test.md) reached 15,884 bytes of heap with the same iPhone. The two programs are not the same, so this is a rough comparison.

## Size

| | This example | Espressif's example with pairing |
|---|---|---|
| Image in flash | 390.9 KiB | 455.6 KiB |
| Main data RAM, static | 50,892 bytes | 104,616 bytes, with its heap |
| Heap, in the upper data RAM | 49,152 bytes | None there |
| Instruction RAM | 55,684 bytes | 51,224 bytes |

The controller takes another 65,536 bytes in both. The build allows a program 704 KiB, so about 313 KiB are left for everything else. [The full comparison](../../../../../benchmarks/bluetooth-fa7c9ffdc383.txt)

## Start time

The `radio-start` example measures the time from the call until the controller runs:

| Calibration | Time |
|---|---|
| Stored by an earlier start | 223 and 226 ms, in two runs |
| Measured anew | 245 ms |

The 226 ms are in [a stored result](../../../../../benchmarks/radio-start-cee4c15a6961.txt), and the other two in item 2.3 of the [roadmap](../../../../../docs/roadmap.md).

## Not measured

- How far it reaches, how fast it sends data, and how much power it needs
- Coming back after a lost connection, again and again. The roadmap plans 200 times
- More than one phone, and any Android phone
- Writing flash during a connection
