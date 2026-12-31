//! A thread is found by its number, but only if it is one of those that were asked for.

#[allow(dead_code, reason = "shared with the other tests")]
mod sim;

use auris_kernel::*;

fn wait(cx: ThreadCx) -> ! {
    loop {
        cx.sleep(Duration::from_millis(1000));
    }
}
fn end(cx: ThreadCx) -> ! {
    cx.exit()
}

static STACKS: [Stack<1024>; 3] = [const { Stack::new() }; 3];
static PANEL: Thread = Thread::new("panel", Priority::new(5), &STACKS[0], wait);
static SHORT: Thread = Thread::new("short", Priority::new(6), &STACKS[1], end);
/// Never started, with the name of one that is.
static OTHER: Thread = Thread::new("panel", Priority::new(5), &STACKS[2], wait);

static OWN: [&Thread; 2] = [&PANEL, &SHORT];

#[test]
fn only_a_thread_of_the_list_is_found() {
    sim::boot_with(&OWN, |cx| {
        cx.sleep(Duration::from_millis(1));
        let number = |name| (0..MAX_THREADS).find(|&n| info(n).is_some_and(|i| i.name == name));
        let panel = number("panel").unwrap();
        assert_eq!(number("short"), None, "it has ended");
        for n in 0..MAX_THREADS + 2 {
            assert_eq!(find(&OWN, n).is_some(), n == panel, "{n}");
            assert_eq!(find(&[&OTHER], n), None, "{n}");
        }
        for system in ["idle", "test"] {
            assert!(number(system).is_some_and(|n| find(&OWN, n).is_none()));
        }
        let level = || info(panel).unwrap().priority.level();
        assert_eq!(level(), 5);
        find(&OWN, panel)
            .unwrap()
            .set_priority(cx, Priority::new(9));
        assert_eq!(level(), 9);
    });
}
