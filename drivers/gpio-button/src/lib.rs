//! A button on a pin: when it is pressed, let go, or held for long. Contacts bounce, so a change
//! counts only once the level has stayed the same for a while.
//!
//! [`Button::poll`] does not wait. Call it every few milliseconds with the time. Uses no heap and
//! no buffer.
#![no_std]
#![forbid(unsafe_code)]

use embedded_hal::digital::InputPin;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Pressed,
    /// Still held, after the time for a long press. Comes once, between the other two.
    LongPressed,
    Released,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// It was never seen free. A button that is stuck, or held during a reset, must not start
    /// anything, so nothing counts before it is free once.
    Unknown,
    Free,
    /// Pressed since this time.
    Pressed(u64),
    LongPressed,
}

#[derive(Debug)]
pub struct Button<P> {
    input: P,
    active_low: bool,
    debounce_us: u64,
    long_press_us: u64,
    /// Whether the contact was closed at the last look, and since when it has looked the same.
    seen: Option<(bool, u64)>,
    state: State,
}

impl<P: InputPin> Button<P> {
    /// `active_low` if pressed means low. With `long_press_ms` 0, no press is a long one.
    pub const fn new(input: P, active_low: bool, debounce_ms: u32, long_press_ms: u32) -> Self {
        Self {
            input,
            active_low,
            debounce_us: debounce_ms as u64 * 1000,
            long_press_us: long_press_ms as u64 * 1000,
            seen: None,
            state: State::Unknown,
        }
    }

    /// Looks at the pin. `now_us` is any clock in microseconds that never goes back.
    pub fn poll(&mut self, now_us: u64) -> Result<Option<Event>, P::Error> {
        let closed = self.input.is_high()? != self.active_low;
        let since = match self.seen {
            Some((before, since)) if before == closed => since,
            _ => now_us,
        };
        self.seen = Some((closed, since));
        let steady = now_us.saturating_sub(since) >= self.debounce_us;
        let (state, event) = match (self.state, closed) {
            (State::Unknown, false) if steady => (State::Free, None),
            (State::Free, true) if steady => (State::Pressed(since), Some(Event::Pressed)),
            (State::Pressed(_) | State::LongPressed, false) if steady => {
                (State::Free, Some(Event::Released))
            }
            (State::Pressed(start), true)
                if self.long_press_us != 0
                    && now_us.saturating_sub(start) >= self.long_press_us =>
            {
                (State::LongPressed, Some(Event::LongPressed))
            }
            (state, _) => (state, None),
        };
        self.state = state;
        Ok(event)
    }

    /// As of the last [`poll`](Self::poll), without the bouncing.
    pub fn is_pressed(&self) -> bool {
        matches!(self.state, State::Pressed(_) | State::LongPressed)
    }

    /// Free, and also at the last look. Nothing comes from [`poll`](Self::poll) until the pin changes, so
    /// nobody has to look before that.
    pub fn is_at_rest(&self) -> bool {
        matches!((self.state, self.seen), (State::Free, Some((false, _))))
    }

    /// Whether the pin is low while the button is pressed.
    pub fn is_active_low(&self) -> bool {
        self.active_low
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use std::{vec, vec::Vec};

    use embedded_hal::digital::{ErrorKind, ErrorType};

    use super::{Event::*, *};

    /// A pin with a level that the test sets, or `None` if it cannot be read.
    struct Pin(Option<bool>);
    impl ErrorType for Pin {
        type Error = ErrorKind;
    }
    impl InputPin for Pin {
        fn is_high(&mut self) -> Result<bool, ErrorKind> {
            self.0.ok_or(ErrorKind::Other)
        }
        fn is_low(&mut self) -> Result<bool, ErrorKind> {
            self.is_high().map(|high| !high)
        }
    }

    /// Looks every 5 ms, and notes each event with its time in ms. `levels` are what the pin
    /// changes to and when.
    fn events(mut button: Button<Pin>, levels: &[(u64, bool)], end_ms: u64) -> Vec<(u64, Event)> {
        let mut found = Vec::new();
        for ms in (0..end_ms).step_by(5) {
            if let Some((_, high)) = levels.iter().rev().find(|(at, _)| *at <= ms) {
                button.input.0 = Some(*high);
            }
            let event = button.poll(ms * 1000).unwrap();
            assert_eq!(
                button.is_pressed(),
                match event.or(found.last().map(|(_, event)| *event)) {
                    Some(Pressed | LongPressed) => true,
                    Some(Released) | None => false,
                }
            );
            found.extend(event.map(|event| (ms, event)));
        }
        found
    }

    fn button(high: bool) -> Button<Pin> {
        Button::new(Pin(Some(high)), true, 50, 1000)
    }

    #[test]
    fn press_and_release_once_each() {
        let levels = [(200, false), (400, true)];
        let expected = vec![(250, Pressed), (450, Released)];
        assert_eq!(events(button(true), &levels, 2000), expected);
        // The other way round, for a button that pulls the pin up.
        let up = Button::new(Pin(Some(false)), false, 50, 1000);
        let levels = [(200, true), (400, false)];
        assert_eq!(events(up, &levels, 2000), expected);
    }

    #[test]
    fn bouncing_contacts_count_once() {
        let mut levels = Vec::new();
        // Each level lasts only 10 ms, in both directions.
        for (start, last) in [(200, false), (500, true)] {
            for i in 0..7 {
                levels.push((start + 10 * i, last ^ (i % 2 == 1)));
            }
        }
        let expected = vec![(310, Pressed), (610, Released)];
        assert_eq!(events(button(true), &levels, 1000), expected);
    }

    #[test]
    fn short_disturbances_are_no_press() {
        let levels = [(200, false), (245, true), (300, false), (345, true)];
        assert_eq!(events(button(true), &levels, 2000), []);
        // Nor do they end one.
        let levels = [(200, false), (400, true), (445, false)];
        let expected = vec![(250, Pressed), (1200, LongPressed)];
        assert_eq!(events(button(true), &levels, 2000), expected);
    }

    #[test]
    fn a_long_press_comes_once_and_ends() {
        let levels = [(200, false), (3000, true), (3200, false), (3400, true)];
        let expected = vec![
            (250, Pressed),
            (1200, LongPressed),
            (3050, Released),
            (3250, Pressed),
            (3450, Released),
        ];
        assert_eq!(events(button(true), &levels, 5000), expected);
        let never = Button::new(Pin(Some(true)), true, 50, 0);
        let expected = vec![(250, Pressed)];
        assert_eq!(events(never, &[(200, false)], 60_000), expected);
    }

    #[test]
    fn held_at_the_start_does_nothing_until_it_was_free() {
        assert_eq!(events(button(false), &[], 60_000), []);
        let levels = [(2000, true), (2500, false)];
        let expected = vec![(2550, Pressed)];
        assert_eq!(events(button(false), &levels, 3000), expected);
        // A contact that opens for a moment while it is held was not let go.
        let levels = [(100, true), (110, false)];
        assert_eq!(events(button(false), &levels, 10_000), []);
    }

    #[test]
    fn a_pin_that_fails_is_an_error_and_no_event() {
        let mut button = button(true);
        assert_eq!(button.poll(0), Ok(None));
        button.input.0 = None;
        assert_eq!(button.poll(1000), Err(ErrorKind::Other));
        assert!(!button.is_pressed());
    }

    #[test]
    fn at_rest_only_a_change_can_bring_an_event() {
        let mut button = button(true);
        // Not before it was seen free for long enough.
        assert!(!button.is_at_rest());
        button.poll(0).unwrap();
        assert!(!button.is_at_rest());
        button.poll(50_000).unwrap();
        assert!(button.is_at_rest());
        // Nothing comes, however late somebody looks.
        assert_eq!(button.poll(u64::MAX / 2).unwrap(), None);
        // From the first look at a closed contact until it is free again, somebody has to look.
        let start = u64::MAX / 2 + 5_000;
        for (ms, high) in [(0, false), (50, false), (1050, false), (1100, true)] {
            button.input.0 = Some(high);
            button.poll(start + ms * 1000).unwrap();
            assert!(!button.is_at_rest(), "{ms}");
        }
        button.poll(start + 1_150_000).unwrap();
        assert!(button.is_at_rest());
    }
}
