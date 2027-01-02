//! The factory data: both copies, damage, and a power cut while it is written.

use std::convert::Infallible;

use auris_boot::{Flash, Region};
use auris_pairing::{
    CODE_RECORD, DeviceId, FACTORY_DATA, factory_data, from_factory_data, read_factory_data,
};

const SECTOR: usize = 4096;
const START: usize = 2 * SECTOR;

struct Memory(Vec<u8>);

impl Flash for Memory {
    type Error = Infallible;

    fn read(&mut self, offset: u32, buf: &mut [u8]) -> Result<(), Infallible> {
        assert!(offset.is_multiple_of(4) && buf.len().is_multiple_of(4));
        buf.copy_from_slice(&self.0[offset as usize..][..buf.len()]);
        Ok(())
    }

    fn program(&mut self, _: u32, _: &[u8]) -> Result<(), Infallible> {
        unreachable!("a device never writes its factory data")
    }

    fn erase_sector(&mut self, _: u32) -> Result<(), Infallible> {
        unreachable!("a device never writes its factory data")
    }
}

fn identity(n: u8) -> (DeviceId, [u8; CODE_RECORD]) {
    let record = std::array::from_fn(|at| n.wrapping_mul(at as u8));
    (DeviceId::from_random([n; 16]).unwrap(), record)
}

fn copy(n: u8) -> [u8; FACTORY_DATA] {
    let (device, record) = identity(n);
    factory_data(device, &record)
}

fn read(first: &[u8], second: &[u8]) -> Option<(DeviceId, [u8; CODE_RECORD])> {
    let mut memory = Memory(vec![0xFF; 6 * SECTOR]);
    memory.0[START..][..first.len()].copy_from_slice(first);
    memory.0[START + SECTOR..][..second.len()].copy_from_slice(second);
    let region = Region {
        start: START as u32,
        end: (START + 2 * SECTOR) as u32,
    };
    let mut record = [0; CODE_RECORD];
    let device = read_factory_data(&mut memory, region, SECTOR as u32, &mut record).unwrap();
    device.map(|device| (device, record))
}

#[test]
fn either_copy_is_enough() {
    let good = copy(7);
    assert_eq!(FACTORY_DATA, 272);
    assert_eq!(read(&good, &good), Some(identity(7)));
    assert_eq!(read(&good, &[]), Some(identity(7)));
    assert_eq!(read(&[], &good), Some(identity(7)));
    assert_eq!(read(&[], &[]), None);
    assert_eq!(read(&[0; SECTOR], &[0; SECTOR]), None);
}

#[test]
fn every_damaged_byte_is_noticed() {
    let good = copy(7);
    for at in 0..FACTORY_DATA {
        let mut bad = good;
        bad[at] ^= 0x10;
        assert_eq!(from_factory_data(&bad), None, "{at}");
        assert_eq!(read(&bad, &good), Some(identity(7)));
        assert_eq!(read(&bad, &bad), None);
    }
}

/// The first write of a device, cut after each byte. There is never half an identity.
#[test]
fn a_cut_leaves_nothing_or_all() {
    let good = copy(9);
    for length in 0..FACTORY_DATA {
        assert_eq!(read(&good[..length], &[]), None);
        assert_eq!(read(&good, &good[..length]), Some(identity(9)));
    }
}
