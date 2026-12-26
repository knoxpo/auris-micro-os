//! Finds the packets that may get lost.

/// Whether this packet of the Bluetooth host interface only says what other devices advertise.
/// They advertise again, so nothing goes wrong without it.
pub(crate) fn is_advertising_report(packet: &[u8]) -> bool {
    const EVENT: u8 = 0x04;
    const LE_EVENT: u8 = 0x3E;
    const ADVERTISING_REPORT: u8 = 0x02;
    // The type, the event, its length, and which of the LE events it is.
    matches!(packet, [EVENT, LE_EVENT, _, ADVERTISING_REPORT, ..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_advertising_reports_may_get_lost() {
        assert!(is_advertising_report(&[4, 0x3E, 12, 2, 1, 0]));
        for other in [
            // A new connection, and changed values of one.
            &[4, 0x3E, 19, 1, 0][..],
            &[4, 0x3E, 10, 3, 0],
            // The answer to a command, and the end of a connection.
            &[4, 0x0E, 4, 2, 3, 12, 0],
            &[4, 0x05, 4, 2, 0, 0, 0x13],
            // Data of a connection that looks similar.
            &[2, 0x3E, 0, 2, 0],
            &[4, 0x3E, 0],
            &[],
        ] {
            assert!(!is_advertising_report(other), "{other:x?}");
        }
    }
}
