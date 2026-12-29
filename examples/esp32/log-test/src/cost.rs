//! The same 20 messages as a log, as text, or not at all. Only the size of this is compared.

use auris::{Duration, ThreadCx};

macro_rules! note {
    ($level:ident, $($part:tt)*) => {{
        #[cfg(feature = "log")]
        auris::log::$level!($($part)*);
        #[cfg(feature = "print")]
        auris::println!($($part)*);
    }};
}

#[cfg(feature = "log")]
#[auris::thread(priority = 2, stack = auris::log::STACK)]
fn logs(cx: ThreadCx) -> ! {
    auris::log::over_cable(cx)
}

#[cfg_attr(feature = "log", auris::main(priority = 5, stack = 4096, threads = [logs]))]
#[cfg_attr(not(feature = "log"), auris::main(priority = 5, stack = 4096))]
fn pump(cx: ThreadCx) -> ! {
    let mut round = 0u32;
    loop {
        // So that the compiler knows none of these.
        let [a, b, c] = core::hint::black_box([round, round * 3, round ^ 0x55]);
        messages(a, b as i32 - 40, c);
        round += 1;
        cx.sleep(Duration::from_millis(1000));
    }
}

#[inline(never)]
#[allow(unused_variables, reason = "without messages, nobody reads them")]
fn messages(a: u32, b: i32, c: u32) {
    note!(info, "the pump starts, round {}", a);
    note!(info, "the pressure is {} of {} mbar", b, c);
    note!(info, "the motor turns with {} steps in a second", c);
    note!(info, "the valve is open for {} ms", a);
    note!(warn, "the temperature is {} C, above {} C", b, c);
    note!(info, "the battery has {} mV", c);
    note!(info, "the sensor answered after {} us", a);
    note!(warn, "the sensor did not answer, try {} of {}", a, c);
    note!(error, "the bus stands still, state {:#x}", c);
    note!(info, "the button was pressed for {} ms", a);
    note!(info, "the level goes from {} to {}", a, c);
    note!(info, "the light has {} percent", a);
    note!(info, "stored setting {} with {} bytes", a, c);
    note!(warn, "setting {} is missing, so it is {}", a, b);
    note!(info, "the cycle took {} us", c);
    note!(info, "the phase changes to {}", a);
    note!(error, "the current is {} mA, above {} mA", b, c);
    note!(info, "the pump rests for {} ms", a);
    note!(info, "{} of {} rounds are done", a, c);
    note!(info, "the pump stops after {} rounds", a);
}
