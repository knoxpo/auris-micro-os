//! BLE low-power clock, read from the clock tree.
//!
//! The tree reports the divided output frequency.

use esp_hal::clock::ll::BleLpClkConfig;
use esp_hal::clock::ll::{self, ClockSource};

/// BTDM blob parameters for the selected low-power clock.

pub(crate) struct BtdmLpClk {
    /// Value for `btdm_lpclk_select_src`. Crystal is 0. RTC slow is 2.
    pub select: u32,
    /// Value for `btdm_lpclk_set_div`.
    pub divider: u32,
    /// Microseconds per low-power cycle, in Q19 format.
    pub lpcycle_us: u32,
}

fn selected() -> BleLpClkConfig {
    ll::ClockTree::with(|clocks| clocks.ble_lp_clk()).expect("BLE_LP_CLK is not configured")
}

/// Turns the BLE low-power clock on for as long as the controller runs.
///
/// The controller wakes from sleep on this clock, so it must keep running even while the
/// controller is asleep.
pub(crate) fn request() {
    ll::ClockTree::with(ll::request_ble_lp_clk);
}

/// Releases the request taken by [`request`].
pub(crate) fn release() {
    ll::ClockTree::with(ll::release_ble_lp_clk);
}

/// Returns whether the chip can light-sleep while the controller sleeps.
///
/// ESP32 needs a 32 kHz crystal for it, because it cannot light-sleep with the main crystal as the
/// controller clock.
pub(crate) fn light_sleep_supported() -> bool {
    false
}

/// Claims the `Bt` wakeup source, so that the chip can sleep while the controller sleeps.
///
/// Call this only with modem sleep on, after the controller is enabled, and only when
/// [`light_sleep_supported`] returns `true`. Otherwise the radio wake lock stays.
pub(crate) fn claim_wake_source() {}

/// Releases the claim taken by [`claim_wake_source`].
///
/// Call this before the controller is disabled.
pub(crate) fn release_wake_source() {}

/// Returns whether the clock node's root source is an internal RC oscillator.

pub(crate) fn source_is_rc(f: fn(&mut ll::ClockTree) -> Option<ClockSource>) -> bool {
    matches!(
        ll::ClockTree::with(f),
        Some(ClockSource::RcSlowClk | ClockSource::RcFastClk)
    )
}

/// Returns the microseconds per low-power cycle.

pub(crate) fn btdm_lpcycle_us() -> u32 {
    let hz = ll::ble_lp_clk_frequency().max(1);
    ((1_000_000u64 << 19) / u64::from(hz)) as u32
}

/// Returns the BTDM blob clock-select parameters for the configured source.

pub(crate) fn btdm() -> BtdmLpClk {
    // ESP32 only supports the main crystal or an external 32 kHz crystal/oscillator as the BLE
    // sleep clock (see `btdm_low_power_mode_init()` in `esp32/bt.c`).

    if source_is_rc(ll::ble_lp_clk_root_source) {
        panic!("RC clocks cannot be selected as the BLE low-power clock");
    }

    let config = selected();
    let lpcycle_us = btdm_lpcycle_us();

    let (select, divider) = match config {
        BleLpClkConfig::Xtal => {
            let ratio = ll::xtal_clk_frequency() / ll::ble_lp_xtal_clk_frequency();
            // The ESP32 blob takes the divider field, which is one less than the ratio.
            let divider = ratio - 1;
            (0, divider)
        }
        BleLpClkConfig::RtcSlow => (2, 0),
    };

    BtdmLpClk {
        select,
        divider,
        lpcycle_us,
    }
}
