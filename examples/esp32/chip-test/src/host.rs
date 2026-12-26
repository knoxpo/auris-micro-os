//! What needs a computer at the other end of the serial line. `scripts/chip_test.py` sends one
//! letter for each step.

use auris_boot::Flash;
use auris_chip_esp32::{
    clock::{self, Speed},
    console::Console,
    cpu,
    flash::RomFlash,
    interrupt::Source,
    serial, timer,
};
use auris_runtime_esp32::{interrupt, interrupt::Level, println};

use crate::{SCRATCH, check, wait_us};

const AMOUNT: u32 = 65_536;
/// More than fits in both buffers.
const TOO_MUCH: u32 = 2_000;

/// The bytes that the computer sends.
struct Expected(u32);

impl Expected {
    fn next(&mut self) -> u8 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as u8
    }
}

/// The cycle counter, continued beyond 32 bits. Only right if `now` is called often enough.
struct Cycles(u64);

impl Cycles {
    fn now(&mut self) -> u64 {
        let passed = cpu::cycles().wrapping_sub(self.0 as u32);
        self.0 += u64::from(passed);
        self.0
    }
}

pub fn run() {
    interrupt::connect(Source::SERIAL, Level::Two, serial::on_interrupt);
    serial::start();
    serial::take_lost();
    println!("waiting for the host");
    let mut cycles = Cycles(cpu::cycles().into());
    let mut last = timer::now();
    let mut found = false;
    loop {
        let now = (cycles.now(), timer::now());
        let Some(command) = serial::read() else {
            if !found && now.1 - last > 3_000_000 {
                println!("nobody there: serial input and the outside clock were NOT tested");
                return;
            }
            if now.1 - last > 600_000_000 {
                check(false, "the host stays until the end");
                return;
            }
            continue;
        };
        (found, last) = (true, now.1);
        match command {
            b'c' => println!("clock {} {}.", now.0, now.1),
            b'r' => receive(false),
            b'e' => receive(true),
            b'm' => late_interrupt(),
            b'b' => late_program(),
            b'd' => damaged(),
            b's' => speed(Speed::Mhz160),
            b'f' => speed(Speed::Mhz240),
            b'q' => return,
            b'x' => {
                check(false, "the host was content");
                return;
            }
            other => {
                println!("unexpected byte {other:#04x}");
                check(false, "only known commands arrive");
            }
        }
    }
}

fn speed(speed: Speed) {
    clock::set(speed);
    println!("speed {} MHz", speed.mhz());
}

/// Takes bytes until none came for this long.
fn take(quiet_us: u64, mut each: impl FnMut(u8)) -> u32 {
    let (mut count, mut last) = (0, timer::now());
    while timer::now() - last < quiet_us {
        while let Some(byte) = serial::read() {
            each(byte);
            count += 1;
            last = timer::now();
        }
    }
    count
}

fn receive(with_flash: bool) {
    println!("ready");
    // SAFETY: nothing else uses flash, and handlers in flash are held back below.
    let mut flash = unsafe { RomFlash::new() };
    let mut expected = Expected(1);
    let (mut count, mut wrong, mut erased) = (0, 0, 0);
    let from = timer::now();
    let mut last = from;
    while count < AMOUNT && timer::now() - last < 1_000_000 {
        while let Some(byte) = serial::read() {
            wrong += u32::from(byte != expected.next());
            count += 1;
            last = timer::now();
        }
        if with_flash && count > 0 && erased < 40 {
            let held = interrupt::hold_flash_handlers();
            erased += u32::from(flash.erase_sector(SCRATCH).is_ok());
            interrupt::release_flash_handlers(held);
        }
    }
    let ms = (last - from) / 1_000;
    let lost = serial::take_lost();
    println!("received {count} bytes in {ms} ms, {wrong} wrong, {erased} flash erases, {lost:?}");
    check(
        count == AMOUNT && wrong == 0 && lost == Default::default() && (erased == 40) == with_flash,
        if with_flash {
            "serial input at full speed while flash is erased"
        } else {
            "serial input at full speed"
        },
    );
}

/// The interrupt comes too late, so the hardware runs full. The bytes from before and after that
/// must still be right.
fn late_interrupt() {
    println!("ready");
    let mut kept = [0; TOO_MUCH as usize];
    let mut count = 0;
    let mut waited = 0;
    while count == 0 && waited < 2_000 {
        wait_us(1_000);
        waited += 1;
        if let Some(byte) = serial::read() {
            kept[0] = byte;
            count = 1;
        }
    }
    cpu::masked(|| wait_us(50_000));
    take(200_000, |byte| {
        if let Some(place) = kept.get_mut(count) {
            *place = byte;
        }
        count += 1;
    });
    let lost = serial::take_lost();
    let mut expected = Expected(1);
    let sent = [(); TOO_MUCH as usize].map(|()| expected.next());
    let kept = &kept[..count.min(kept.len())];
    let same = |(a, b): &(&u8, &u8)| a == b;
    let before = kept.iter().zip(&sent).take_while(same).count();
    let after = kept.iter().rev().zip(sent.iter().rev());
    let after = after.take_while(same).count();
    println!(
        "received {count} of {TOO_MUCH} bytes, {before} right before the gap and {after} after it, {lost:?}"
    );
    check(
        lost.fifo_full == 1 && lost.buffer_full == 0,
        "bytes lost in the hardware are reported",
    );
    check(
        (1..sent.len()).contains(&count) && before > 0 && after > 0 && before + after >= count,
        "all bytes around the gap are right",
    );
}

/// The program takes nothing for too long, so the buffer runs full.
fn late_program() {
    println!("ready");
    wait_us(1_000_000);
    let mut expected = Expected(1);
    let mut wrong = 0;
    let count = take(100_000, |byte| wrong += u32::from(byte != expected.next()));
    let lost = serial::take_lost();
    println!("received {count} of {TOO_MUCH} bytes, {wrong} wrong, {lost:?}");
    check(
        count == serial::BUFFER as u32
            && wrong == 0
            && lost.buffer_full == TOO_MUCH - count
            && lost.fifo_full == 0,
        "bytes that the program left too long are counted",
    );
}

/// The board listens at half the speed.
fn damaged() {
    println!("ready");
    Console::flush();
    Console::set_clock(2 * clock::PERIPHERAL_HZ);
    let count = take(1_000_000, |_| ());
    Console::set_clock(clock::PERIPHERAL_HZ);
    let lost = serial::take_lost();
    println!("received {count} bytes at the wrong speed, {lost:?}");
    check(lost.damaged > 0, "damaged bytes are reported");
}
