// Made by auris-schema from the schema lamp 1.1. Change that file, not this one.

const _: () = assert!(
    ::auris_protocol::GENERATED == 2,
    "this file is from another version of Auris. Make it again with auris-schema"
);

/// The major and the minor version of the schema.
pub const VERSION: [u8; 2] = [1, 1];

/// The scope of the lease `light`.
pub const LEASE_LIGHT: u8 = 1;

/// The scopes of all leases, for `Leases::new`.
pub const LEASES: [u8; 1] = [1];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Mode {
    Off = 0,
    Steady = 1,
    Blink = 2,
}

impl ::core::convert::From<Mode> for u8 {
    fn from(value: Mode) -> Self {
        value as u8
    }
}

impl ::auris_protocol::Encode for Mode {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.put(&(*self as u8));
    }
}

impl ::auris_protocol::Decode<'_> for Mode {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        ::core::result::Result::Ok(match from.value::<u8>()? {
            0 => Self::Off,
            1 => Self::Steady,
            2 => Self::Blink,
            _ => return ::core::result::Result::Err(::auris_protocol::Wrong::OutOfRange),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetLight {
    /// In %. At most 100.
    pub level: u8,
    /// In ms. Since version 1.1.
    pub fade_ms: u16,
}

impl ::auris_protocol::Message for SetLight {
    const GROUP: u8 = 0x40;
    const KIND: u8 = 1;
    const MOST: usize = 7;
}

impl SetLight {
    fn is_kept(&self) -> bool {
        self.level <= 100
    }
}

impl ::auris_protocol::Encode for SetLight {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.limit(self.is_kept());
        to.put(&self.level);
        to.put(&self.fade_ms);
    }
}

impl ::auris_protocol::Decode<'_> for SetLight {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let mut message = Self {
            level: from.value()?,
            fade_ms: 0,
        };
        if !from.is_empty() {
            message.fade_ms = from.value()?;
        }
        if !message.is_kept() {
            return ::core::result::Result::Err(::auris_protocol::Wrong::OutOfRange);
        }
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetLightReply;

impl ::auris_protocol::Message for SetLightReply {
    const GROUP: u8 = 0x40;
    const KIND: u8 = 129;
    const MOST: usize = 4;
}

impl ::auris_protocol::Encode for SetLightReply {
    fn encode(&self, _: &mut ::auris_protocol::Writer<'_>) {
    }
}

impl ::auris_protocol::Decode<'_> for SetLightReply {
    fn decode(_: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        ::core::result::Result::Ok(Self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Light {
    pub mode: Mode,
    /// In %.
    pub level: u8,
}

impl ::auris_protocol::Record for Light {
    const ID: u8 = 1;
    const MOST: usize = 2;
}

impl ::auris_protocol::Encode for Light {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.put(&self.mode);
        to.put(&self.level);
    }
}

impl ::auris_protocol::Decode<'_> for Light {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            mode: from.value()?,
            level: from.value()?,
        };
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Supply {
    /// In mV.
    pub voltage: u16,
    /// In 0.1 C.
    pub temperature: i16,
}

impl ::auris_protocol::Telemetry for Supply {
    const ID: u8 = 1;
    const MOST: usize = 4;
}

impl ::auris_protocol::Encode for Supply {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.put(&self.voltage);
        to.put(&self.temperature);
    }
}

impl ::auris_protocol::Decode<'_> for Supply {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            voltage: from.value()?,
            temperature: from.value()?,
        };
        ::core::result::Result::Ok(message)
    }
}

/// The state records of the product.
pub enum Records {}

impl ::auris_protocol::Records for Records {
    const ALL: &'static [(u8, usize)] = &[(1, 2)];
}

/// What the device is now, with the 2 bytes of its records.
pub type State = ::auris_protocol::State<Records, 1, 2>;

/// The readings that wait for the phones.
pub type Readings = ::auris_protocol::Readings<10>;

/// The commands of the product.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    SetLight(SetLight),
}

impl ::auris_protocol::Requests<'_> for Command {
    const VERSION: [u8; 2] = VERSION;

    fn rule(group: u8, kind: u8) -> ::core::option::Option<::auris_protocol::Rule> {
        let (role, lease, reply) = match (group, kind) {
            (0x40, 1) => (::auris_protocol::auris::Role::User, ::core::option::Option::Some(LEASE_LIGHT), 129),
            _ => return ::core::option::Option::None,
        };
        ::core::option::Option::Some(::auris_protocol::Rule { role, lease, reply })
    }

    fn read(
        group: u8,
        kind: u8,
        from: &mut ::auris_protocol::Reader<'_>,
    ) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        ::core::result::Result::Ok(match (group, kind) {
            (0x40, 1) => Self::SetLight(from.value()?),
            _ => return ::core::result::Result::Err(::auris_protocol::Wrong::Malformed),
        })
    }
}
