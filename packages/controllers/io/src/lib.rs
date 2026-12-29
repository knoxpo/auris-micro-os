//! Shared signal implementations for the Auris actuator packages.
//! Only the features requested by selected controllers are compiled.
//! Constructors take ownership of pins already initialized to inactive levels.
#![no_std]
#![forbid(unsafe_code)]

#[cfg(feature = "bridge")]
mod bridge;
#[cfg(feature = "bridge")]
pub use bridge::Bridge;
#[cfg(feature = "step")]
mod step;
#[cfg(feature = "step")]
pub use step::StepDir;
#[cfg(feature = "switched")]
mod switch;
#[cfg(feature = "switched")]
pub use switch::Switch;
#[cfg(feature = "pulse")]
mod pulse;
#[cfg(feature = "pulse")]
pub use pulse::Pulse;

#[cfg(feature = "fault")]
pub fn check<I: embedded_hal::digital::InputPin>(
    input: &mut Option<I>,
    active_high: bool,
) -> auris_actuator_core::Result<()> {
    use auris_actuator_core::Error;
    if let Some(input) = input
        && input.is_high().map_err(|_| Error::Io)? == active_high
    {
        return Err(Error::Fault);
    }
    Ok(())
}

#[cfg(all(
    test,
    feature = "switched",
    feature = "step",
    feature = "bridge",
    feature = "pulse"
))]
mod tests;
