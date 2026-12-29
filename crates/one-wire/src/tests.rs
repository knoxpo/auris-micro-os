extern crate std;

use std::{vec, vec::Vec};

use crate::{
    Address, Bus, Error, Search, checksum,
    simulated::{Device, Line},
};

fn device(serial: u64) -> Device {
    let bytes = serial.to_le_bytes();
    Device::new(0x28, bytes[..6].try_into().unwrap(), 0)
}

fn all<const N: usize>(line: &mut Line<N>) -> Vec<[u8; 8]> {
    let mut search = Search::new();
    let mut found = Vec::new();
    while let Some(address) = search.next(line).unwrap() {
        found.push(address.bytes());
        assert!(found.len() <= N, "it finds more than there are");
    }
    assert_eq!(search.next(line), Ok(None), "it does not start again");
    found
}

/// The example in application note 27 of the maker, and the common check value of this checksum.
#[test]
fn the_checksum_is_that_of_the_maker() {
    let address = [0x02, 0x1C, 0xB8, 0x01, 0x00, 0x00, 0x00, 0xA2];
    assert_eq!(checksum(&address[..7]), 0xA2);
    assert_eq!(checksum(&address), 0);
    assert_eq!(checksum(b"123456789"), 0xA1);
    assert_eq!(Address::new(address).unwrap().family(), 0x02);
}

#[test]
fn every_wrong_bit_of_an_address_is_noticed() {
    let right = device(0x1234_5678_9ABC).address();
    for bit in 0..64 {
        let mut wrong = right;
        wrong[bit / 8] ^= 1 << (bit % 8);
        assert_eq!(Address::new(wrong), Err(Error::Checksum), "bit {bit}");
    }
    assert_eq!(Address::new([0; 8]), Err(Error::Checksum));
}

#[test]
fn the_search_finds_every_device_once() {
    assert_eq!(all(&mut Line::new([device(5)])), [device(5).address()]);
    // Neighbours, the ends, and some in between.
    let serials = [0, 1, 2, 3, 0xFFFF_FFFF_FFFF, 0x8000_0000_0000, 77, 0x5555];
    let devices = serials.map(device);
    let mut expected: Vec<_> = devices.iter().map(Device::address).collect();
    let mut found = all(&mut Line::new(devices));
    found.sort();
    expected.sort();
    assert_eq!(found, expected);
}

/// 200 boards with devices that nobody chose.
#[test]
fn the_search_finds_any_devices() {
    let mut seed = 1u64;
    let mut random = move || {
        seed = seed.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(11);
        seed >> 16
    };
    for _ in 0..200 {
        let devices: [Device; 5] = core::array::from_fn(|_| device(random()));
        let mut expected: Vec<_> = devices.iter().map(Device::address).collect();
        let mut found = all(&mut Line::new(devices));
        found.sort();
        expected.sort();
        assert_eq!(found, expected);
    }
}

#[test]
fn a_search_goes_on_after_other_work_and_after_an_error() {
    let devices = [1, 2, 3].map(device);
    let expected = all(&mut Line::new(devices.clone()));
    let mut line = Line::new(devices);
    let mut search = Search::new();
    let mut found = vec![search.next(&mut line).unwrap().unwrap().bytes()];
    line.select(None).unwrap();
    line.shorted = true;
    assert_eq!(search.next(&mut line), Err(Error::Shorted));
    line.shorted = false;
    while let Some(address) = search.next(&mut line).unwrap() {
        found.push(address.bytes());
    }
    assert_eq!(found, expected);
}

/// Whichever bit arrives wrong, there is an error or an address of a device that is there. With two
/// devices, a wrong bit can lead to the other one.
#[test]
fn a_wrong_bit_gives_no_wrong_address() {
    let devices = [device(0xA5), device(0x5A00)];
    let real = devices.each_ref().map(Device::address);
    let mut errors = 0;
    for flip in 1..=8 + 3 * 64 {
        let mut line = Line::new(devices.clone());
        line.flip = flip;
        match Search::new().next(&mut line) {
            Ok(found) => assert!(real.contains(&found.unwrap().bytes()), "bit {flip}"),
            Err(error) => {
                assert!(matches!(error, Error::Disturbed | Error::Checksum));
                errors += 1;
            }
        }
    }
    // The rest are zeros that both devices seemed to have, and the search goes the right way.
    assert!(errors > 100, "{errors}");
}

#[test]
fn nobody_there_is_an_error() {
    assert_eq!(Search::new().next(&mut Line::new([])), Err(Error::NoDevice));
    // They answer the reset and are gone after it.
    struct Gone;
    impl Bus for Gone {
        fn reset(&mut self) -> Result<(), Error> {
            Ok(())
        }
        fn exchange(&mut self, bits: u8, _: u8) -> Result<u8, Error> {
            Ok(bits)
        }
    }
    assert_eq!(Search::new().next(&mut Gone), Err(Error::Disturbed));
    let mut bytes = [0; 2];
    assert_eq!(Gone.read(&mut bytes), Ok(()));
    assert_eq!(bytes, [0xFF; 2]);
}

#[test]
fn only_the_chosen_device_answers() {
    let mut devices = [device(1), device(2)];
    devices[0].raw = 0x0123;
    devices[1].raw = 0x0456;
    let addresses = devices
        .each_ref()
        .map(|d| Address::new(d.address()).unwrap());
    let mut line = Line::new(devices);
    line.select(None).unwrap();
    line.write(&[0x44]).unwrap();
    for (address, low) in addresses.iter().zip([0x23, 0x56]) {
        line.select(Some(address)).unwrap();
        line.write(&[0xBE]).unwrap();
        let mut memory = [0; 9];
        line.read(&mut memory).unwrap();
        assert_eq!((memory[0], checksum(&memory)), (low, 0));
    }
}

#[test]
fn a_write_that_the_line_does_not_show_is_an_error() {
    let mut line = Line::new([device(1)]);
    line.reset().unwrap();
    line.shorted = true;
    assert_eq!(line.write(&[0x00]), Ok(()), "a 0 looks the same");
    assert_eq!(line.write(&[0x01]), Err(Error::Disturbed));
}
