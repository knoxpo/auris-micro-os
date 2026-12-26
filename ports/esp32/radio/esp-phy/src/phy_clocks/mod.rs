#[path = "phy_clocks_ll_esp32.rs"]
mod phy_clocks_ll;

pub(crate) fn enable_phy(enable: bool) {
    debug!("enable_phy({:?})", enable);
    phy_clocks_ll::enable_phy(enable);
}

/// Runs `f`. On this chip, other code already keeps the clocks running that the PHY accesses.

pub(crate) fn with_calibration_clocks<R>(f: impl FnOnce() -> R) -> R {
    f()
}
