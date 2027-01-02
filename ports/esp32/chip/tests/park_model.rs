//! All orders in which the two cores can take the steps of a stop. This is a model of `Park` in
//! `src/second_core.rs` and of `auris_park` in the runtime package, and not that code: both need the chip.
#![allow(clippy::pedantic)]
use std::collections::HashSet;

/// How many stops core 0 makes.
const STOPS: u8 = 3;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
struct State {
    request: u8,
    answer: u8,
    go: u8,
    /// The interrupt that core 0 raises.
    raised: bool,
    /// Core 0: 0 asks, 1 raises, 2 waits for the answer, 3 clears, 4 uses flash, 5 lets core 1 go on.
    zero: u8,
    stops: u8,
    /// Core 1: 0 runs from flash, 1 reads `request`, 2 reads `go` and decides, 3 answers.
    one: u8,
    /// What core 1 has read of `request`.
    read: u8,
}

fn core_0(mut s: State) -> Option<State> {
    match s.zero {
        0 if s.stops == STOPS => return None,
        0 => s.request += 1,
        1 => s.raised = true,
        2 if s.answer != s.request => return Some(s),
        2 => {}
        3 => s.raised = false,
        4 => {}
        _ => {
            s.go = s.request;
            s.stops += 1;
        }
    }
    s.zero = (s.zero + 1) % 6;
    Some(s)
}

fn core_1(mut s: State) -> State {
    match s.one {
        0 if s.raised => s.one = 1,
        0 => {}
        1 => {
            s.read = s.request;
            s.one = 2;
        }
        2 => s.one = if s.read == s.go { 0 } else { 3 },
        _ => {
            s.answer = s.read;
            s.one = 1;
        }
    }
    s
}

#[test]
fn core_1_is_never_in_flash_while_core_0_uses_it() {
    let mut seen = HashSet::new();
    let mut open = vec![State::default()];
    let mut back = vec![];
    while let Some(state) = open.pop() {
        if !seen.insert(state) {
            continue;
        }
        assert!(state.zero != 4 || state.one != 0, "core 1 runs from flash");
        for next in [core_0(state), Some(core_1(state))].into_iter().flatten() {
            back.push((next, state));
            open.push(next);
        }
    }
    assert!(seen.len() > 50, "{} states", seen.len());

    // From each state, the cores can still get to the end: all stops made, and core 1 back in flash.
    let mut good: HashSet<State> = seen
        .iter()
        .copied()
        .filter(|s| s.stops == STOPS && s.one == 0)
        .collect();
    assert!(!good.is_empty());
    loop {
        let before = good.len();
        for (to, from) in &back {
            if good.contains(to) {
                good.insert(*from);
            }
        }
        if good.len() == before {
            break;
        }
    }
    assert_eq!(
        good.len(),
        seen.len(),
        "the cores can wait for each other for ever"
    );
}
