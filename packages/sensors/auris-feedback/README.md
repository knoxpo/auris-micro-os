# auris-feedback

A heap-free sample type, calibrated flow meter and encoder velocity calculation. Auris
board bindings supply the actual pulse counter, level input or ADC. This package does not
claim peripheral pins directly.

```rust
use auris_feedback::Meter;
let mut meter = Meter::new(1000, 0, 500)?;
let flow = meter.read(200_000, 502)?;
assert_eq!(flow.volume_ul, 2000);
assert_eq!(flow.ml_min, Some(600));
```

`new` takes pulses per litre, a monotonic timestamp in microseconds and the baseline count.
Use a cumulative hardware count extended over counter rollovers. Poll reliably enough to detect
overflow. Reset the meter between operations. A reversed timestamp, unexpected counter reset
or arithmetic overflow is an error. Volume is rounded down once from the total pulse count.
Flow is estimated in whole millilitres per minute over windows of at least 100 ms.

`Sample` also supports pressure in pascals, a low-level indication and cumulative encoder
edges. Unavailable values are `None`. Velocity uses two time-ordered samples and signed counts.

Preview. The software has simulated test cases for irregular sampling, unit conversions and
invalid readings. A physical meter and encoder have not been calibrated or verified.
Memory use is fixed per device. The firmware build report measures the selected configuration.
