//! A changing address, as the Bluetooth standard makes it from a key, written down here once more. The
//! function of the host for that, `generate_resolvable_address`, has two parts of its address in another
//! order than its own function that recognises one.

/// The three high bytes are any number, and the three low ones are that number, encrypted.
pub fn changing_address(key: [u8; 16], number: u8) -> [u8; 6] {
    // A random address whose highest bits are 01 is one that changes.
    let high = [number, 0x5A, 0x40];
    let mut block = [0; 16];
    for (to, from) in block[13..].iter_mut().zip(high.iter().rev()) {
        *to = *from;
    }
    let mut key = key;
    key.reverse();
    let block = encrypt(key, block);
    [block[15], block[14], block[13], high[0], high[1], high[2]]
}

fn times_2(n: u8) -> u8 {
    (n << 1) ^ ((n >> 7) * 0x1B)
}

/// The table of AES, calculated.
fn table() -> [u8; 256] {
    let mut table = [0; 256];
    let (mut p, mut q) = (1_u8, 1_u8);
    loop {
        // Times 3, and divided by 3, so the two are always inverse to each other.
        p ^= times_2(p);
        q ^= q << 1;
        q ^= q << 2;
        q ^= q << 4;
        q ^= (q >> 7) * 0x09;
        let turns = (1..=4).map(|n| q.rotate_left(n)).fold(q, |a, b| a ^ b);
        table[usize::from(p)] = turns ^ 0x63;
        if p == 1 {
            break;
        }
    }
    table[0] = 0x63;
    table
}

/// AES with a key of 128 bits.
fn encrypt(mut key: [u8; 16], mut block: [u8; 16]) -> [u8; 16] {
    let table = table();
    let change = |n: u8| table[usize::from(n)];
    let mix = |block: &mut [u8; 16], key: &[u8; 16]| {
        block.iter_mut().zip(key).for_each(|(b, k)| *b ^= k);
    };
    mix(&mut block, &key);
    let mut round_number = 1;
    for round in 1..=10 {
        let changed = block.map(change);
        block = std::array::from_fn(|n| changed[(n + 4 * (n % 4)) % 16]);
        if round < 10 {
            for column in block.as_chunks_mut::<4>().0 {
                let old = [column[0], column[1], column[2], column[3]];
                let all = old.iter().fold(0, |a, b| a ^ b);
                for n in 0..4 {
                    column[n] ^= all ^ times_2(old[n] ^ old[(n + 1) % 4]);
                }
            }
        }
        for n in 0..4 {
            key[n] ^= change(key[12 + (n + 1) % 4]);
        }
        key[0] ^= round_number;
        round_number = times_2(round_number);
        for n in 4..16 {
            key[n] ^= key[n - 4];
        }
        mix(&mut block, &key);
    }
    block
}

/// The example in the standard for AES, FIPS 197, appendix C.1, from memory.
pub fn check() {
    let key = std::array::from_fn(|n| n as u8);
    let block = std::array::from_fn(|n| n as u8 * 0x11);
    let expected = 0x69C4E0D8_6A7B0430_D8CDB780_70B4C55A_u128;
    assert_eq!(encrypt(key, block), expected.to_be_bytes());
}
