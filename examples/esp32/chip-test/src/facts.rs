//! What the factory wrote into the chip, and random numbers from the ADC's noise. The address is
//! right only if espflash reports the same one, so compare the two.

use auris_chip_esp32::{
    adc::Adc,
    efuse,
    random::{self, AdcNoise, NoNoise, Noise},
    reg,
};
use auris_runtime_esp32::println;

use crate::check;

pub fn run() {
    let address = efuse::address();
    match address {
        Ok(address) => println!(
            "factory address: {address}, for Bluetooth: {}",
            address.bluetooth()
        ),
        Err(error) => println!("factory address: {error:?}"),
    }
    check(address.is_ok(), "factory address with a right checksum");
    println!("Bluetooth allowed: {}", efuse::has_bluetooth());
    println!("{:?}", efuse::adc_calibration());
    numbers();
}

/// Three registers that the noise source changes: test input, power of the ADC, and its owner.
const ADC: [usize; 3] = [0x3FF4_80A8, 0x3FF4_880C, 0x3FF4_8800];
const FAST_CONTROLLER: u32 = 1 << 27;

fn registers() -> [u32; 3] {
    // SAFETY: reading them changes nothing.
    ADC.map(|address| unsafe { reg::read(address) })
}

fn refuses() -> bool {
    let mut bytes = [1; 6];
    random::noise() == Noise::Off
        && random::word() == Err(NoNoise)
        && random::fill(&mut bytes) == Err(NoNoise)
        && bytes == [0; 6]
}

fn numbers() {
    check(refuses(), "no random numbers without a noise source");
    random::radio_started();
    check(refuses(), "nor with a radio that has no clock");
    random::radio_stopped();

    let before = registers();
    // SAFETY: nothing else in this program uses the ADCs or I2S0, and the runtime has set the
    // clock.
    let source = unsafe { AdcNoise::start() };
    // SAFETY: as above.
    let second = unsafe { AdcNoise::start() };
    check(
        source.is_some() && second.is_none() && random::noise() == Noise::Adc,
        "noise from the ADC, started once",
    );
    check(Adc::new().is_none(), "no voltages meanwhile");
    looks_random();

    let owner = ADC[2];
    // SAFETY: only takes ADC1 away from the noise source for a moment, as another driver might.
    unsafe { reg::write(owner, reg::read(owner) & !FAST_CONTROLLER) };
    check(
        refuses(),
        "no random numbers once somebody else takes the ADC",
    );
    // SAFETY: gives it back.
    unsafe { reg::write(owner, reg::read(owner) | FAST_CONTROLLER) };
    check(random::word().is_ok(), "and again when it is back");

    drop(source);
    check(
        refuses() && registers() == before,
        "noise source stopped, and the ADC as before",
    );
    let adc = Adc::new();
    // SAFETY: as above.
    let source = unsafe { AdcNoise::start() };
    check(
        adc.is_some() && source.is_none() && refuses(),
        "voltages again, and no noise meanwhile",
    );
}

/// Finds a generator that is stuck or lopsided. It cannot tell real noise from numbers that only
/// look random.
fn looks_random() {
    const WORDS: u32 = 4096;
    let (mut ones, mut repeated, mut last) = ([0u32; 32], 0, 0);
    for _ in 0..WORDS {
        let Ok(word) = random::word() else {
            return check(false, "4096 random numbers");
        };
        for (bit, ones) in ones.iter_mut().enumerate() {
            *ones += word >> bit & 1;
        }
        repeated += u32::from(word == last);
        last = word;
    }
    let (least, most) = ones
        .iter()
        .fold((WORDS, 0), |(a, b), &n| (a.min(n), b.max(n)));
    println!("each bit was 1 in {least} to {most} of {WORDS} random numbers");
    // Six times the usual deviation, which is 32.
    check(
        least > WORDS / 2 - 192 && most < WORDS / 2 + 192 && repeated == 0,
        "random numbers with every bit as often 0 as 1",
    );
}
