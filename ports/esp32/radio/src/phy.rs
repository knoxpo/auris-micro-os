//! Starts the analog part of the radio, which Espressif calls PHY, and calibrates it. Also the
//! small chip functions that its closed library asks for.

mod init_data;

use auris_boot::Flash;
use auris_chip_esp32::{cpu, reg};
use esp_wifi_sys_esp32::include::{
    ESP_CAL_DATA_CHECK_FAIL, esp_phy_calibration_data_t,
    esp_phy_calibration_mode_t_PHY_RF_CAL_FULL as FULL,
    esp_phy_calibration_mode_t_PHY_RF_CAL_PARTIAL as PARTIAL, phy_get_rf_cal_version,
    register_chipv7_phy,
};

use crate::calibration::{DATA_LEN, Owner, Record};

const _: () = assert!(size_of::<esp_phy_calibration_data_t>() == DATA_LEN);

/// How the radio was calibrated in this start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Calibration {
    /// The data in flash was used, and the new measurements were close to it.
    Reused,
    /// There was no good data in flash, so everything was measured. The new data is in flash now.
    Measured,
    /// The data in flash was intact, but the closed library refused it. It most likely does so if one
    /// new measurement is too far from the stored one. The new data is in flash now.
    MeasuredAgain,
    /// Everything was measured, but the data could not be stored. The next start measures again.
    NotStored,
}

/// Starts the analog part. The power and the clocks of the radio must be on.
///
/// # Safety
/// Only once, from a thread.
pub(crate) unsafe fn start(flash: &mut impl Flash, address: [u8; 6]) -> Calibration {
    static mut RECORD: Record = Record::EMPTY;
    // SAFETY: this runs only once, and nothing else names the record.
    let record = unsafe { &mut *(&raw mut RECORD) };
    let owner = Owner {
        // SAFETY: only returns a number.
        library: unsafe { phy_get_rf_cal_version() },
        address,
    };
    // Flash that cannot be read is like flash without data: the radio still starts.
    let stored = record.load(flash, owner).unwrap_or(false);
    // SAFETY: both pointers are valid for the types that the library expects. It is allowed to run
    // for long, because a thread calls it and interrupts go on.
    let result = unsafe {
        register_chipv7_phy(
            &init_data::PHY_INIT_DATA_DEFAULT,
            record.data().as_mut_ptr().cast(),
            if stored { PARTIAL } else { FULL },
        )
    };
    let refused = stored && result == ESP_CAL_DATA_CHECK_FAIL as i32;
    if stored && !refused {
        Calibration::Reused
    } else if record.store(flash, owner).is_err() {
        Calibration::NotStored
    } else if refused {
        Calibration::MeasuredAgain
    } else {
        Calibration::Measured
    }
}

/// The library passes the result to `phy_exit_critical`.
#[unsafe(no_mangle)]
extern "C" fn phy_enter_critical() -> u32 {
    cpu::mask()
}

#[unsafe(no_mangle)]
extern "C" fn phy_exit_critical(state: u32) {
    // SAFETY: the library ends each section in the function that began it.
    unsafe { cpu::restore(state) };
}

/// With two cores, this would have to work around a chip fault. Auris uses one.
#[unsafe(no_mangle)]
extern "C" fn esp_dport_access_reg_read(address: u32) -> u32 {
    // SAFETY: the library reads its own registers.
    unsafe { reg::read(address as usize) }
}

/// In MHz. The only crystal that this chip's modules have, and that `clock` supports.
#[unsafe(no_mangle)]
extern "C" fn rtc_get_xtal() -> u32 {
    40
}
