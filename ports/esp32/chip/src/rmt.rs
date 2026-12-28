//! The remote control peripheral (RMT), which pulse capture and 1-Wire share: who has which of its
//! eight channels, and later its one interrupt.
//!
//! Not built yet. These are the facts that both drivers have to agree on. The design is in
//! proposals/io-drivers.md. Source: ESP32 Technical Reference Manual 5.9, table 6.9-1 and
//! chapter 30.

pub const BASE: usize = 0x3FF5_6000;
/// The memory of channel 0. The others follow.
pub const MEMORY: usize = 0x3FF5_6800;
/// Words of memory that each channel has. A word holds two levels.
pub const WORDS: usize = 64;

/// A channel, with its own memory and that of the channels right after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Channel {
    pub number: u8,
    /// How many channels' memory it uses. The others cannot be used then.
    pub blocks: u8,
}

/// Of each pulse input: it receives up to 256 levels.
pub const PULSES: [Channel; 2] = [
    Channel {
        number: 0,
        blocks: 2,
    },
    Channel {
        number: 2,
        blocks: 2,
    },
];

/// Of each 1-Wire bus: the one that sends, and the one that receives.
pub const ONE_WIRE: [[Channel; 2]; 2] = [
    [
        Channel {
            number: 4,
            blocks: 1,
        },
        Channel {
            number: 5,
            blocks: 1,
        },
    ],
    [
        Channel {
            number: 6,
            blocks: 1,
        },
        Channel {
            number: 7,
            blocks: 1,
        },
    ],
];

impl Channel {
    /// Of a receiver, in the GPIO matrix.
    pub const fn signal_in(self) -> u32 {
        83 + self.number as u32
    }

    /// Of a sender, in the GPIO matrix.
    pub const fn signal_out(self) -> u32 {
        87 + self.number as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_two_users_share_memory() {
        let mut seen = 0u8;
        for channel in PULSES.iter().chain(ONE_WIRE.as_flattened()) {
            for block in channel.number..channel.number + channel.blocks {
                assert_eq!(seen & 1 << block, 0, "block {block}");
                seen |= 1 << block;
            }
        }
        assert_eq!(seen, 0xFF);
    }
}
