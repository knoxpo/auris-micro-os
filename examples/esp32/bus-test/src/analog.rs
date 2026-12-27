//! The ADC on pins that only have the chip's own pulls.

use auris_chip_esp32::{
    adc::{Adc, Attenuation},
    efuse,
    pin::{Pin, Pull},
    timer,
};
use auris_runtime_esp32::println;

use crate::{check, wait_us};

const ATTENUATIONS: [Attenuation; 4] = [
    Attenuation::None,
    Attenuation::Db2_5,
    Attenuation::Db6,
    Attenuation::Db11,
];

pub fn run() {
    let mut adc = Adc::new().expect("nothing else has the ADC");
    check(Adc::new().is_none(), "the ADC has only one owner");
    let source = adc.calibration().source();
    println!(
        "calibration: {source:?}, from {:?}",
        efuse::adc_calibration()
    );

    let (mut low, mut high, mut digital) = (true, true, true);
    for number in [32, 33] {
        let pin = Pin::new(number).expect("exists");
        for attenuation in ATTENUATIONS {
            let input = adc.input(pin, Pull::Down).expect("is on ADC1");
            wait_us(100);
            let down = adc.read(&input, attenuation);
            let input = adc.input(pin, Pull::Up).expect("is on ADC1");
            wait_us(100);
            let up = adc.read(&input, attenuation);
            println!("pin {number}, {attenuation:?}: {down:?} with pull-down, {up:?} with pull-up");
            low &= matches!(down, Ok(0..100));
            high &= matches!(up, Ok(4000..));
        }
        for pull in [Pull::Up, Pull::Down, Pull::Up] {
            pin.input(pull);
            wait_us(50);
            digital &= pin.read() == (pull == Pull::Up);
        }
        pin.input(Pull::None);
    }
    check(low, "pins that are pulled down read as almost nothing");
    check(high, "pins that are pulled up read as almost the maximum");
    check(digital, "the same pins as digital inputs again");

    // Nothing is known about these, so they are only shown.
    for number in 34..40 {
        let pin = Pin::new(number).expect("exists");
        let input = adc.input(pin, Pull::None).expect("is on ADC1");
        let from = timer::now();
        let reading = adc.read(&input, Attenuation::Db11);
        let took = timer::now() - from;
        let voltage = reading.map(|r| adc.calibration().millivolts(r, Attenuation::Db11));
        println!("open pin {number}: {reading:?}, {voltage:?} mV, in {took} us");
        pin.input(Pull::None);
    }
    check(
        Pin::new(25).is_some_and(|pin| adc.input(pin, Pull::None).is_none()),
        "no pin of ADC2",
    );
    drop(adc);
    check(Adc::new().is_some(), "the ADC again after it was dropped");
}
