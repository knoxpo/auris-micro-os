//! Starts the Bluetooth controller in the closed library, and passes packets to it.

use core::{
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    task::{Context, Poll},
};

use auris_boot::Flash;
use auris_chip_esp32::{
    efuse::{self, BadAddress},
    radio,
    random::{self, Noise},
};
use auris_kernel::{Deadline, Duration, Semaphore, ThreadCx, TimedOut};
use esp_wifi_sys_esp32::include::{
    BTDM_CTRL_CONTROLLER_DEBUG_FLAG, CONFIG_BTDM_CTRL_BLE_MAX_CONN_EFF,
    CONFIG_BTDM_SCAN_DUPL_CACHE_SIZE, ESP_BT_CONTROLLER_CONFIG_MAGIC_VAL,
    SCAN_SEND_ADV_RESERVED_SIZE, coex_bt_high_prio, esp_bt_controller_config_t,
    esp_bt_mode_t_ESP_BT_MODE_BLE as BLE,
};

use crate::{
    PRIORITY,
    callbacks::{TABLE, Table},
    link::Wake,
    packet::{self, Packet},
    phy::{self, Calibration},
    services,
};

#[repr(C)]
struct HostCallbacks {
    may_send: extern "C" fn(),
    received: unsafe extern "C" fn(*const u8, u16) -> i32,
}
static HOST: HostCallbacks = HostCallbacks {
    may_send,
    received: packet::received,
};

unsafe extern "C" {
    fn btdm_osi_funcs_register(table: *const Table) -> i32;
    fn btdm_lpclk_select_src(source: u32) -> bool;
    fn btdm_lpclk_set_div(divider: u32) -> bool;
    fn btdm_controller_set_sleep_mode(mode: u8);
    fn btdm_controller_init(mask: u32, options: *mut esp_bt_controller_config_t) -> i32;
    fn btdm_rf_bb_init_phase2();
    fn btdm_controller_enable(mode: u32) -> i32;
    fn API_vhci_host_register_callback(callbacks: *const HostCallbacks) -> i32;
    fn API_vhci_host_check_send_available() -> bool;
    fn API_vhci_host_send_packet(data: *const u8, length: u16) -> i32;

    // In the ROM: where the first values of the controller's statics are.
    static _data_start_btdm_rom: *const u8;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartError {
    /// The radio was started before, or a start has failed. Only a reset helps.
    Again,
    /// This chip has no Bluetooth.
    NoBluetooth,
    /// The factory address cannot be read.
    Address(BadAddress),
    /// The ADC feeds the random numbers. The radio needs the ADC for itself.
    AdcInUse,
    /// The closed library refused a step.
    Library { step: &'static str, code: i32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendError {
    /// The controller has not taken the packet before this one in time.
    TimedOut,
    /// Empty, or more than [`MAX_PACKET`].
    Length,
    /// The closed library refused it.
    Refused(i32),
}

/// The longest packet that a host sends: its type, 4 bytes of header, and 255 bytes.
pub const MAX_PACKET: usize = 260;

/// The controller, which runs until the next reset.
pub struct Radio(());

/// Memory that belongs to the controller, which it expects to be zero.
const ZEROED: [(usize, usize); 3] = [
    (0x3FFB_0000, 0x3FFB_6388),
    (0x3FFB_8000, 0x3FFB_9A20),
    (0x3FFB_DB28, 0x3FFB_DB5C),
];
/// Memory for the controller's statics with a first value.
const DATA: (usize, usize) = (0x3FFA_E6E0, 0x3FFA_FF10);

/// How many functions of the controller in the ROM have a newer one in this program, which is what
/// the callback `patch_apply` is for. Makes sense once the radio has started.
pub fn replaced_functions() -> usize {
    let words = (DATA.1 - DATA.0) / 4;
    // SAFETY: `start` copies the same words from here to there. Any content is a valid number.
    let (first, now) = unsafe {
        (
            core::slice::from_raw_parts(_data_start_btdm_rom.cast::<u32>(), words),
            core::slice::from_raw_parts(DATA.0 as *const u32, words),
        )
    };
    let ours = 0x4008_0000..0x4040_0000;
    let changed = |(first, now): &(&u32, &u32)| first != now && ours.contains(*now);
    first.iter().zip(now).filter(changed).count()
}

impl Radio {
    /// Switches the radio on and starts the controller. Uses stored calibration data, or measures
    /// and stores it. That can take some hundred milliseconds.
    pub fn start(cx: &ThreadCx, flash: &mut impl Flash) -> Result<(Self, Calibration), StartError> {
        static STARTED: AtomicBool = AtomicBool::new(false);
        let check = |step, code| match code {
            0 => Ok(()),
            _ => Err(StartError::Library { step, code }),
        };
        if !efuse::has_bluetooth() {
            return Err(StartError::NoBluetooth);
        }
        let address = efuse::address().map_err(StartError::Address)?;
        // The shell takes random numbers from the ADC for less than a millisecond.
        for _ in 0..20 {
            if random::noise() != Noise::Adc {
                break;
            }
            cx.sleep(Duration::from_millis(1));
        }
        if random::noise() == Noise::Adc {
            return Err(StartError::AdcInUse);
        }
        if STARTED.swap(true, Relaxed) {
            return Err(StartError::Again);
        }
        services::give_memory();

        // SAFETY: this runs only once, in a thread, and the runtime started the PLL. The addresses
        // are the controller's own memory, which our linker script leaves free. The library gets a
        // table that fits its version, and every step in the order that upstream uses.
        let calibration = unsafe {
            radio::power_on();
            (DATA.0 as *mut u8).copy_from_nonoverlapping(_data_start_btdm_rom, DATA.1 - DATA.0);
            for (start, end) in ZEROED {
                (start as *mut u8).write_bytes(0, end - start);
            }

            // The clock for sleep is the 40 MHz crystal divided by 80. The controller does not
            // sleep, but it asks for conversions.
            let clock = btdm_lpclk_select_src(0) && btdm_lpclk_set_div(80 - 1);
            check("clock", i32::from(!clock))?;
            check("callbacks", btdm_osi_funcs_register(&TABLE))?;
            btdm_controller_set_sleep_mode(0);
            // Says that the settings hold two values for scans.
            const SCAN_OPTIONS: u32 = 1 << 3 | 1 << 4;
            let mut settings = settings();
            check("init", btdm_controller_init(SCAN_OPTIONS, &mut settings))?;

            let calibration = phy::start(flash, address.0);
            random::radio_started();
            btdm_rf_bb_init_phase2();
            coex_bt_high_prio();
            check("enable", btdm_controller_enable(BLE))?;
            check("host", API_vhci_host_register_callback(&HOST))?;
            calibration
        };
        // Until the controller says so, it accepts nothing.
        let radio = Self(());
        radio
            .wait_until_ready(cx, Deadline::at(cx.now() + Duration::from_millis(1000)))
            .map_err(|_| StartError::Library {
                step: "ready",
                code: 0,
            })?;
        Ok((radio, calibration))
    }

    /// Gives a whole packet to the controller. The first byte is its type.
    pub fn send(&self, cx: &ThreadCx, packet: &[u8], deadline: Deadline) -> Result<(), SendError> {
        let timed_out = |_: TimedOut| SendError::TimedOut;
        MAY_SEND.acquire(cx, deadline).map_err(timed_out)?;
        let sent = self
            .wait_until_ready(cx, deadline)
            .map_err(timed_out)
            .and_then(|()| self.pass_on(packet));
        if sent.is_err() {
            // Nothing is on its way, so `may_send` will not come.
            MAY_SEND.release(cx);
        }
        sent
    }

    /// Like [`send`](Self::send), for an async task. `Pending` if it did not take the packet yet.
    pub(crate) fn poll_send(&self, cx: &mut Context, packet: &[u8]) -> Poll<Result<(), SendError>> {
        SENT.register(cx);
        if !MAY_SEND.try_acquire() {
            return Poll::Pending;
        }
        // SAFETY: the controller runs.
        let sent = if unsafe { API_vhci_host_check_send_available() } {
            Poll::Ready(self.pass_on(packet))
        } else {
            // As in `wait_until_ready`, this is not expected any more after `start`.
            Poll::Pending
        };
        if sent != Poll::Ready(Ok(())) {
            // Also wakes this task, so it tries again.
            may_send();
        }
        sent
    }

    /// The caller has the permit of [`MAY_SEND`], and the library has said that it is ready.
    fn pass_on(&self, packet: &[u8]) -> Result<(), SendError> {
        if packet.is_empty() || packet.len() > MAX_PACKET {
            return Err(SendError::Length);
        }
        // SAFETY: the library copies the packet before it returns, and it has room for it.
        match unsafe { API_vhci_host_send_packet(packet.as_ptr(), packet.len() as u16) } {
            0 => Ok(()),
            code => Err(SendError::Refused(code)),
        }
    }

    /// Waits for the next packet from the controller.
    pub fn receive(&self, cx: &ThreadCx, deadline: Deadline) -> Result<Packet, TimedOut> {
        packet::WAITING.acquire(cx, deadline)?;
        Ok(packet::take())
    }

    /// The library says when it is ready again after a packet, but not at the start. Later this
    /// returns at once.
    fn wait_until_ready(&self, cx: &ThreadCx, deadline: Deadline) -> Result<(), TimedOut> {
        // SAFETY: the controller runs.
        while !unsafe { API_vhci_host_check_send_available() } {
            if deadline <= Deadline::at(cx.now()) {
                return Err(TimedOut);
            }
            cx.sleep(Duration::from_millis(1));
        }
        Ok(())
    }
}

/// One permit while no packet is on its way to the controller.
static MAY_SEND: Semaphore = Semaphore::with_max(1, 1);
/// Async tasks that wait for it.
static SENT: Wake = Wake::new();

extern "C" fn may_send() {
    services::give(&MAY_SEND);
    SENT.wake();
}

/// The defaults of upstream and ESP-IDF, for Bluetooth LE only.
fn settings() -> esp_bt_controller_config_t {
    esp_bt_controller_config_t {
        controller_task_stack_size: services::STACK_SIZE as u16,
        controller_task_prio: PRIORITY,
        // For a host on a serial line, so unused.
        hci_uart_no: 1,
        hci_uart_baudrate: 921_600,
        scan_duplicate_mode: 0,
        scan_duplicate_type: 0,
        normal_adv_size: CONFIG_BTDM_SCAN_DUPL_CACHE_SIZE as u16,
        mesh_adv_size: 0,
        send_adv_reserved_size: SCAN_SEND_ADV_RESERVED_SIZE as u16,
        controller_debug_flag: BTDM_CTRL_CONTROLLER_DEBUG_FLAG,
        mode: BLE as u8,
        ble_max_conn: CONFIG_BTDM_CTRL_BLE_MAX_CONN_EFF as u8,
        // Classic Bluetooth.
        bt_max_acl_conn: 0,
        bt_sco_datapath: 0,
        auto_latency: false,
        bt_legacy_auth_vs_evt: false,
        bt_max_sync_conn: 0,
        // The crystal is within 250 ppm.
        ble_sca: 1,
        pcm_role: 0,
        pcm_polar: 0,
        pcm_fsyncshp: 0,
        // No handlers above level 3.
        hli: false,
        enc_key_sz_min: 7,
        dup_list_refresh_period: 0,
        ble_scan_backoff: false,
        ble_llcp_disc_flag: 0,
        ble_aa_check: false,
        ble_chan_ass_en: 0,
        ble_ping_en: 0,
        magic: ESP_BT_CONTROLLER_CONFIG_MAGIC_VAL,
    }
}
