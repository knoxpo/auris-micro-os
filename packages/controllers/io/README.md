# auris-controller-io

Shared implementations for Auris controller packages. The selected driver turns on only the
features its signal interface requires. All features are off by default.

| Feature | Function |
|---|---|
| `switched` | Binary command output with explicit active level |
| `bridge` | Direction pins, PWM, optional standby and fault input |
| `step` | Counted STEP and DIR signal handling with optional mode control |
| `pulse` | Convert RC commands into calibrated PWM duty values |
| `fault` | Read optional digital fault input with driver-specific polarity |

Each constructor takes ownership of already initialized, inactive pins. The controller packages
specialize these types and the SDK handles scheduling, status and fault latching. Drop attempts to
disable the outputs, but a reset or hung processor may bypass cleanup. Provide independent protection.

Preview tested using simulated pins. No physical actuator has been verified. The library uses no heap.
Run `cargo test -p auris-controller-io --all-features` in the source workspace to exercise all profiles.
