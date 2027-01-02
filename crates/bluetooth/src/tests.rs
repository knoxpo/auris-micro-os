//! The transport against a link that only writes down what it gets.

extern crate std;

use std::{
    collections::VecDeque,
    future::Future,
    pin::pin,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering::SeqCst},
    },
    vec,
    vec::Vec,
};

use bt_hci::{
    cmd::{
        controller_baseband::{HostBufferSize, Reset},
        le::LeRand,
    },
    data::{AclBroadcastFlag, AclPacket, AclPacketBoundary},
    param::ConnHandle,
};

use super::*;

mod device;
mod packets;

/// The time is whatever a test says.
struct Clock(AtomicU64);
embassy_time_driver::time_driver_impl!(static CLOCK: Clock = Clock(AtomicU64::new(1_000)));
impl embassy_time_driver::Driver for Clock {
    fn now(&self) -> u64 {
        self.0.load(SeqCst)
    }
    fn schedule_wake(&self, _: u64, _: &Waker) {
        unreachable!("the transport only reads the clock")
    }
}

#[derive(Default)]
struct Wires {
    incoming: RefCell<VecDeque<Vec<u8>>>,
    sent: RefCell<Vec<Vec<u8>>>,
    busy: Cell<bool>,
    no_random: Cell<bool>,
}

impl Link for &Wires {
    const CONNECTIONS: usize = 1;
    type Packet = Vec<u8>;
    fn poll_receive(&self, _: &mut Context) -> Poll<Vec<u8>> {
        match self.incoming.borrow_mut().pop_front() {
            Some(packet) => Poll::Ready(packet),
            None => Poll::Pending,
        }
    }
    fn poll_send(&self, _: &mut Context, packet: &[u8]) -> Poll<Result<(), Refused>> {
        if self.busy.get() {
            return Poll::Pending;
        }
        self.sent.borrow_mut().push(packet.into());
        Poll::Ready(Ok(()))
    }
    fn fill_random(&self, bytes: &mut [u8]) -> Result<(), Refused> {
        if self.no_random.get() {
            return Err(Refused);
        }
        bytes.copy_from_slice(b"surprise");
        Ok(())
    }
}

impl Wires {
    fn arrives(&self, packet: &[u8]) {
        self.incoming.borrow_mut().push_back(packet.into());
    }
    fn sent(&self) -> Vec<Vec<u8>> {
        self.sent.take()
    }
}

/// Polls twice, because the transport once gives way to other tasks.
fn poll<T>(future: impl Future<Output = T>) -> Option<T> {
    let mut future = pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    match future.as_mut().poll(&mut cx) {
        Poll::Pending => match future.poll(&mut cx) {
            Poll::Ready(value) => Some(value),
            Poll::Pending => None,
        },
        Poll::Ready(value) => Some(value),
    }
}

/// The next packet for the host, without its type. `None` if it has to wait.
fn read(hci: &Hci<&Wires>) -> Option<Result<Vec<u8>, Error>> {
    let mut rx = [0; 259];
    let result = poll(hci.read(&mut rx))?.map(|_| ());
    Some(result.map(|()| {
        let length = if rx[0] == DATA {
            5 + rx[3] as usize
        } else {
            3 + rx[2] as usize
        };
        rx[..length].into()
    }))
}

fn write(hci: &Hci<&Wires>, packet: &impl HostToControllerPacket) {
    assert_eq!(poll(hci.write(packet)), Some(Ok(())));
}

const BUFFER_SIZE_DONE: [u8; 7] = [4, 0x0E, 4, 5, 0x33, 0x0C, 0];
const LIMIT_DONE: [u8; 7] = [4, 0x0E, 4, 5, 0x31, 0x0C, 0];
const LIMIT: [u8; 5] = [1, 0x31, 0x0C, 1, 1];

#[test]
fn the_buffers_are_ours_and_the_limit_is_on_before_the_host_goes_on() {
    let wires = Wires::default();
    let hci = Hci::new(&wires);
    write(&hci, &HostBufferSize::new(255, 0, 1, 0));
    assert_eq!(
        wires.sent(),
        [[1, 0x33, 0x0C, 7, 251, 0, 0, 8, 0, 0, 0].to_vec()]
    );
    wires.arrives(&BUFFER_SIZE_DONE);
    // Gives up while the driver is busy, and goes on with the same step.
    wires.busy.set(true);
    assert_eq!(read(&hci), None);
    wires.busy.set(false);
    assert_eq!(read(&hci), None);
    assert_eq!(wires.sent(), [LIMIT]);
    wires.arrives(&LIMIT_DONE);
    // To the host, this is the answer to its own command.
    assert_eq!(read(&hci), Some(Ok(BUFFER_SIZE_DONE.into())));
}

#[test]
fn a_controller_without_the_limit_is_an_error() {
    for packet in [
        [4, 0x0E, 4, 1, 0x33, 0x0C, 0x12],
        [4, 0x0E, 4, 1, 0x31, 0x0C, 0x12],
        [4, 0x0F, 4, 0x12, 1, 0x31, 0x0C],
    ] {
        let wires = Wires::default();
        wires.arrives(&packet);
        assert_eq!(read(&Hci::new(&wires)), Some(Err(Error::FlowControl(0x12))));
    }
}

#[test]
fn each_packet_is_paid_for_after_the_host_has_used_it() {
    let wires = Wires::default();
    let hci = Hci::new(&wires);
    // Connection 0x123, with flags above it.
    let data = [2, 0x23, 0x21, 2, 0, 7, 8];
    wires.arrives(&data);
    wires.arrives(&data);
    assert_eq!(read(&hci), Some(Ok(data.into())));
    assert_eq!(wires.sent(), Vec::<Vec<u8>>::new());
    wires.busy.set(true);
    assert_eq!(read(&hci), None);
    wires.busy.set(false);
    let paid = vec![1, 0x35, 0x0C, 5, 1, 0x23, 0x01, 1, 0];
    assert_eq!(read(&hci), Some(Ok(data.into())));
    assert_eq!(wires.sent(), core::slice::from_ref(&paid));
    // An answer to that would confuse the host.
    wires.arrives(&[4, 0x0E, 4, 5, 0x35, 0x0C, 2]);
    assert_eq!(read(&hci), None);
    assert_eq!(wires.sent(), [paid]);
    assert_eq!(hci.credits_refused(), 1);
}

#[test]
fn random_numbers_come_from_the_link() {
    let wires = Wires::default();
    let hci = Hci::new(&wires);
    write(&hci, &LeRand::new());
    let answer = [&[4, 0x0E, 12, 1, 0x18, 0x20, 0], &b"surprise"[..]].concat();
    assert_eq!(read(&hci), Some(Ok(answer)));
    assert_eq!(read(&hci), None);
    wires.no_random.set(true);
    write(&hci, &LeRand::new());
    let answer = [&[4, 0x0E, 12, 1, 0x18, 0x20, 3][..], &[0; 8]].concat();
    assert_eq!(read(&hci), Some(Ok(answer)));
    assert_eq!(wires.sent(), Vec::<Vec<u8>>::new());
}

#[test]
fn a_question_for_a_random_number_wakes_the_reader() {
    struct Woken(AtomicBool);
    impl std::task::Wake for Woken {
        fn wake(self: Arc<Self>) {
            self.0.store(true, SeqCst);
        }
    }
    let wires = Wires::default();
    let hci = &Hci::new(&wires);
    let woken = Arc::new(Woken(AtomicBool::new(false)));
    let mut rx = [0; 259];
    let mut reading = pin!(hci.read(&mut rx));
    let waker = woken.clone().into();
    let mut cx = Context::from_waker(&waker);
    assert!(reading.as_mut().poll(&mut cx).is_pending());
    assert!(!woken.0.load(SeqCst));
    write(hci, &LeRand::new());
    assert!(woken.0.load(SeqCst));
    assert!(reading.poll(&mut cx).is_ready());
}

#[test]
fn everything_else_passes_unchanged() {
    let wires = Wires::default();
    let hci = Hci::new(&wires);
    let data = [7; 251];
    let handle = ConnHandle::new(1);
    write(
        &hci,
        &AclPacket::new(
            handle,
            AclPacketBoundary::FirstNonFlushable,
            AclBroadcastFlag::PointToPoint,
            &data,
        ),
    );
    write(&hci, &Reset::new());
    let sent = wires.sent();
    assert_eq!(sent[0], [&[2, 1, 0, 251, 0], &data[..]].concat());
    assert_eq!(sent[1], [1, 3, 0x0C, 0]);
    // The longest event there is.
    let event = [&[4, 0xFF, 255], &[9; 255][..]].concat();
    wires.arrives(&event);
    assert_eq!(read(&hci), Some(Ok(event)));
    wires.arrives(&[4, 0xFF, 255, 0]);
    assert_eq!(read(&hci), Some(Err(Error::Packet)));
}

#[test]
fn a_reset_forgets_what_was_left_to_do() {
    let wires = Wires::default();
    let hci = Hci::new(&wires);
    wires.arrives(&[2, 1, 0, 0, 0]);
    assert!(read(&hci).is_some());
    write(&hci, &LeRand::new());
    write(&hci, &Reset::new());
    assert_eq!(read(&hci), None);
    assert_eq!(wires.sent(), [[1, 3, 0x0C, 0]]);
}

/// How a request to pair can arrive: the bits that mark the start of a message, and its parts.
const REQUEST: [u8; 11] = [7, 0, 6, 0, 1, 3, 0, 0x2D, 16, 1, 1];

fn data(mark: u8, bytes: &[u8]) -> Vec<u8> {
    [&[2, 1, mark << 4, bytes.len() as u8, 0], bytes].concat()
}

#[test]
fn a_request_to_pair_only_passes_while_that_is_allowed() {
    let wires = Wires::default();
    let hci = Hci::new(&wires);
    let arrives = |mark, bytes: &[u8]| {
        wires.arrives(&data(mark, bytes));
        read(&hci).unwrap().unwrap()[5..].to_vec()
    };
    let refused = [&[7, 0, 6, 0, 0xFF], &REQUEST[5..]].concat();
    for mark in [0, 2] {
        assert_eq!(arrives(mark, &REQUEST), refused);
        // The kind of the message is only in the next packet, so the channel changes.
        assert_eq!(arrives(mark, &REQUEST[..4]), [7, 0, 0, 0]);
        assert_eq!(arrives(1, &REQUEST[4..]), REQUEST[4..]);
        assert_eq!(arrives(mark, &REQUEST[..5]), refused[..5]);
    }
    let now = Instant::now();
    hci.allow_pairing_until(now + embassy_time::Duration::from_micros(1));
    assert_eq!(arrives(2, &REQUEST), REQUEST);
    CLOCK.0.fetch_add(1, SeqCst);
    assert_eq!(arrives(2, &REQUEST), refused);
    hci.allow_pairing_until(Instant::MAX);
    assert_eq!(arrives(2, &REQUEST), REQUEST);
    hci.allow_pairing_until(Instant::MIN);
    assert_eq!(arrives(2, &REQUEST), refused);
}

#[test]
fn nothing_but_a_request_to_pair_is_changed() {
    let wires = Wires::default();
    let hci = Hci::new(&wires);
    let mut others = vec![
        data(1, &REQUEST),
        data(2, &[]),
        data(2, &REQUEST[..3]),
        // Other messages for pairing, which are longer or shorter.
        data(2, &[65, 0, 6, 0, 0x0C]),
        data(2, &[17, 0, 6, 0, 3]),
        data(2, &[2, 0, 6, 0, 5, 8]),
        // About values: the shortest of a kind, the start of a longer one, and a limit that is high enough.
        data(2, &[3, 0, 4, 0, 0x0A, 1, 0]),
        data(2, &[7, 0, 4, 0, 0x06, 1]),
        data(2, &[3, 0, 4, 0, 2, 23, 0]),
        data(2, &[3, 0, 4, 0, 3, 0, 1]),
        data(2, &[5, 0, 4, 0, 1, 0x0A, 1, 0, 1]),
        data(2, &[3, 0, 4, 0, 0x20, 1, 0]),
        // Find groups, with a short UUID.
        data(2, &[7, 0, 4, 0, 0x10, 1, 0, 0xFF, 0xFF, 0, 0x28]),
        // The same as a bad one, but in the middle of a message.
        data(1, &[3, 0, 4, 0, 2, 0, 0]),
    ];
    // The same length on other channels.
    others
        .extend([4, 5, 0x40].map(|channel| data(2, &[7, 0, channel, 0, 1, 3, 0, 0x2D, 16, 1, 1])));
    for packet in others {
        wires.arrives(&packet);
        assert_eq!(read(&hci), Some(Ok(packet)));
    }
}

#[test]
fn a_message_about_values_that_would_break_the_host_does_not_reach_it() {
    let wires = Wires::default();
    let hci = Hci::new(&wires);
    let arrives = |bytes: &[u8]| {
        wires.arrives(&data(2, bytes));
        read(&hci).unwrap().unwrap()[5..].to_vec()
    };
    for kind in [2, 3] {
        for low in [0, 3, 22] {
            assert_eq!(
                arrives(&[3, 0, 4, 0, kind, low, 0]),
                [3, 0, 4, 0, kind, 23, 0]
            );
        }
    }
    let bad: [&[u8]; 14] = [
        &[0, 0, 4, 0],
        &[1, 0, 4, 0, 2],
        // Longer than it says.
        &[2, 0, 4, 0, 2, 0, 0],
        &[6, 0, 4, 0, 6, 1, 0, 9, 0, 0],
        &[4, 0, 4, 0, 8, 1, 0, 9],
        &[2, 0, 4, 0, 0x0A, 1],
        &[2, 0, 4, 0, 0x52, 1],
        &[1, 0, 4, 0, 0x18],
        &[4, 0, 4, 0, 1, 0x0A, 1, 0],
        &[1, 0, 4, 0, 0x20],
        &[2, 0, 4, 0, 0x20, 1],
        // Find groups, with a long UUID. Not too short, but the host reads one byte too many.
        &[21, 0, 4, 0, 0x10, 1, 0, 0xFF, 0xFF],
        // The limit is not whole, and the kind is not there. The rest would come in the next packet.
        &[3, 0, 4, 0, 2, 0],
        &[3, 0, 4, 0],
    ];
    for bytes in bad {
        let dropped = [&bytes[..2], &[0, 0], &bytes[4..]].concat();
        assert_eq!(arrives(bytes), dropped);
    }
}

#[test]
fn a_device_takes_questions_but_no_answers() {
    let wires = Wires::default();
    let hci = device::device(&wires);
    for kind in 0..=0xFF {
        let bytes = [7, 0, 4, 0, kind, 23, 0, 23, 0, 23, 0];
        wires.arrives(&data(2, &bytes));
        let channel = if kind % 2 == 0 { 4 } else { 0 };
        let mut expected = data(2, &bytes);
        expected[7] = channel;
        assert_eq!(read(&hci), Some(Ok(expected)), "{kind:#04x}");
        // The program reads each one.
        hci.has_read(ConnHandle::new(1), false);
    }
}
