# The 61 callbacks of the closed library

What each one is tested with. "Called" is what the library did on the ESP32 in
[one run](../../../benchmarks/radio-start-cee4c15a6961.txt) of `radio-start`: the start, advertising
and listening, without a connection.

- `callback-test` calls 55 of them itself and checks what each does. It has passed in the emulator
  and on the ESP32, there at commit a599c13.
- `radio-start` checks the effect of `patch_apply`: functions in the ROM have a newer one. It
  has passed on the ESP32 with that check, at commit b8c55b3.
- The `bluetooth` example prints every callback that the library uses for the first time during a
  connection. In [an hour with a Mac](../../../benchmarks/bluetooth-hour-2bf284e.txt), and while pairing, there
  was none that it had not used in its first second.

## Called: 33

| Callbacks | Tested by |
|---|---|
| `set_isr`, `set_isr_l3`, `ints_on`, `cause_sw_intr_to_core`, `is_in_isr` | `callback-test`: a handler with its argument, and the answer inside and outside of it |
| `interrupt_disable`, `interrupt_restore`, `interrupt_l3_disable`, `interrupt_l3_restore` | `callback-test`: an interrupt waits until the outer section ends |
| `semphr_create`, `semphr_take`, `semphr_give` | `callback-test`: counts, the most it holds, and waiting for the right time |
| `queue_create`, `queue_send`, `queue_send_from_isr`, `queue_recv` | `callback-test`: order, full, empty, waiting, and waking a thread from a handler |
| `task_create` | `callback-test`: argument, priority and handle |
| `malloc_internal` | `callback-test`: separate blocks, all given back, and null if there is no room |
| `read_efuse_mac`, `srand`, `rand` | `callback-test`: the factory address, and numbers that change |
| `btdm_hus_2_lpcycles` | `callback-test`: the clock for sleep has 500 kHz |
| `coex_bt_request`, `coex_bt_release`, `coex_register_bt_cb`, `coex_bb_reset_lock`, `coex_bb_reset_unlock`, `coex_schm_register_btdm_callback`, `coex_schm_status_bit_clear`, `coex_schm_status_bit_set`, `coex_wifi_channel_get`, `coex_version_get` | `callback-test`: the fixed answers, as there is no Wi-Fi |
| `patch_apply` | `radio-start` |

## Never called: 28

| Callbacks | Tested by |
|---|---|
| `task_yield`, `task_yield_from_isr`, `task_delete` | `callback-test` |
| `semphr_delete`, `semphr_take_from_isr`, `semphr_give_from_isr` | `callback-test` |
| `queue_delete`, `queue_recv_from_isr` | `callback-test` |
| `malloc`, `free` | `callback-test` |
| `btdm_lpcycles_2_hus`, `btdm_sleep_check_duration`, `btdm_sleep_enter_phase1`, `btdm_sleep_enter_phase2`, `btdm_sleep_exit_phase1`, `btdm_sleep_exit_phase2`, `btdm_sleep_exit_phase3` | `callback-test`: the controller may not sleep, so all but the first do nothing |
| `coex_bt_wakeup_request`, `coex_bt_wakeup_request_end`, `coex_schm_interval_get`, `coex_schm_curr_period_get`, `coex_schm_curr_phase_get`, `coex_register_wifi_channel_change_callback` | `callback-test`: the fixed answers |
| `mutex_create`, `mutex_delete`, `mutex_lock`, `mutex_unlock`, `custom_queue_create` | Nothing. Auris does not have them, and a call would panic with the name |
