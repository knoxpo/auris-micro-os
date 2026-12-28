// Made by auris-schema from the schema fan 1.0. Change that file, not this one.

const _: () = assert!(
    ::auris_protocol::GENERATED == 2,
    "this file is from another version of Auris. Make it again with auris-schema"
);

/// The major and the minor version of the schema.
pub const VERSION: [u8; 2] = [1, 0];

/// The scope of the lease `motor`.
pub const LEASE_MOTOR: u8 = 1;

/// The scope of the lease `lamp`.
pub const LEASE_LAMP: u8 = 4;

/// The scopes of all leases, for `Leases::new`.
pub const LEASES: [u8; 2] = [1, 4];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetSpeed {
    /// In %. At most 100.
    pub level: u8,
}

impl ::auris_protocol::Message for SetSpeed {
    const GROUP: u8 = 0x40;
    const KIND: u8 = 1;
    const MOST: usize = 5;
}

impl SetSpeed {
    fn is_kept(&self) -> bool {
        self.level <= 100
    }
}

impl ::auris_protocol::Encode for SetSpeed {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.limit(self.is_kept());
        to.put(&self.level);
    }
}

impl ::auris_protocol::Decode<'_> for SetSpeed {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            level: from.value()?,
        };
        if !message.is_kept() {
            return ::core::result::Result::Err(::auris_protocol::Wrong::OutOfRange);
        }
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetSpeedReply;

impl ::auris_protocol::Message for SetSpeedReply {
    const GROUP: u8 = 0x40;
    const KIND: u8 = 129;
    const MOST: usize = 4;
}

impl ::auris_protocol::Encode for SetSpeedReply {
    fn encode(&self, _: &mut ::auris_protocol::Writer<'_>) {
    }
}

impl ::auris_protocol::Decode<'_> for SetSpeedReply {
    fn decode(_: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        ::core::result::Result::Ok(Self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Faster {
    /// At most 10.
    pub steps: u8,
}

impl ::auris_protocol::Message for Faster {
    const GROUP: u8 = 0x40;
    const KIND: u8 = 2;
    const MOST: usize = 5;
}

impl Faster {
    fn is_kept(&self) -> bool {
        self.steps <= 10
    }
}

impl ::auris_protocol::Encode for Faster {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.limit(self.is_kept());
        to.put(&self.steps);
    }
}

impl ::auris_protocol::Decode<'_> for Faster {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            steps: from.value()?,
        };
        if !message.is_kept() {
            return ::core::result::Result::Err(::auris_protocol::Wrong::OutOfRange);
        }
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FasterReply;

impl ::auris_protocol::Message for FasterReply {
    const GROUP: u8 = 0x40;
    const KIND: u8 = 130;
    const MOST: usize = 4;
}

impl ::auris_protocol::Encode for FasterReply {
    fn encode(&self, _: &mut ::auris_protocol::Writer<'_>) {
    }
}

impl ::auris_protocol::Decode<'_> for FasterReply {
    fn decode(_: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        ::core::result::Result::Ok(Self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rename<'a> {
    /// At most 40 bytes.
    pub title: &'a str,
}

impl ::auris_protocol::Message for Rename<'_> {
    const GROUP: u8 = 0x40;
    const KIND: u8 = 3;
    const MOST: usize = 45;
}

impl Rename<'_> {
    fn is_kept(&self) -> bool {
        self.title.len() <= 40
    }
}

impl ::auris_protocol::Encode for Rename<'_> {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.limit(self.is_kept());
        to.put(&self.title);
    }
}

impl<'a> ::auris_protocol::Decode<'a> for Rename<'a> {
    fn decode(from: &mut ::auris_protocol::Reader<'a>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            title: from.value()?,
        };
        if !message.is_kept() {
            return ::core::result::Result::Err(::auris_protocol::Wrong::OutOfRange);
        }
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RenameReply;

impl ::auris_protocol::Message for RenameReply {
    const GROUP: u8 = 0x40;
    const KIND: u8 = 131;
    const MOST: usize = 4;
}

impl ::auris_protocol::Encode for RenameReply {
    fn encode(&self, _: &mut ::auris_protocol::Writer<'_>) {
    }
}

impl ::auris_protocol::Decode<'_> for RenameReply {
    fn decode(_: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        ::core::result::Result::Ok(Self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Speed {
    /// In %.
    pub level: u8,
}

impl ::auris_protocol::Record for Speed {
    const ID: u8 = 1;
    const MOST: usize = 1;
}

impl ::auris_protocol::Encode for Speed {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.put(&self.level);
    }
}

impl ::auris_protocol::Decode<'_> for Speed {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            level: from.value()?,
        };
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Title<'a> {
    /// At most 40 bytes.
    pub title: &'a str,
}

impl ::auris_protocol::Record for Title<'_> {
    const ID: u8 = 2;
    const MOST: usize = 41;
}

impl Title<'_> {
    fn is_kept(&self) -> bool {
        self.title.len() <= 40
    }
}

impl ::auris_protocol::Encode for Title<'_> {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.limit(self.is_kept());
        to.put(&self.title);
    }
}

impl<'a> ::auris_protocol::Decode<'a> for Title<'a> {
    fn decode(from: &mut ::auris_protocol::Reader<'a>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            title: from.value()?,
        };
        if !message.is_kept() {
            return ::core::result::Result::Err(::auris_protocol::Wrong::OutOfRange);
        }
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hours {
    /// In h.
    pub hours: u32,
}

impl ::auris_protocol::Record for Hours {
    const ID: u8 = 5;
    const MOST: usize = 4;
}

impl ::auris_protocol::Encode for Hours {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.put(&self.hours);
    }
}

impl ::auris_protocol::Decode<'_> for Hours {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            hours: from.value()?,
        };
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Blocked;

impl ::auris_protocol::Record for Blocked {
    const ID: u8 = 6;
    const MOST: usize = 0;
}

impl ::auris_protocol::Encode for Blocked {
    fn encode(&self, _: &mut ::auris_protocol::Writer<'_>) {
    }
}

impl ::auris_protocol::Decode<'_> for Blocked {
    fn decode(_: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        ::core::result::Result::Ok(Self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Air {
    /// In 0.1 C.
    pub inside: i16,
    /// In 0.1 C.
    pub outside: i16,
}

impl ::auris_protocol::Record for Air {
    const ID: u8 = 7;
    const MOST: usize = 4;
}

impl ::auris_protocol::Encode for Air {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.put(&self.inside);
        to.put(&self.outside);
    }
}

impl ::auris_protocol::Decode<'_> for Air {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            inside: from.value()?,
            outside: from.value()?,
        };
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Current {
    /// In mA.
    pub current: u16,
}

impl ::auris_protocol::Telemetry for Current {
    const ID: u8 = 1;
    const MOST: usize = 2;
}

impl ::auris_protocol::Encode for Current {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.put(&self.current);
    }
}

impl ::auris_protocol::Decode<'_> for Current {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            current: from.value()?,
        };
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Noise {
    /// In dB.
    pub levels: [u8; 4],
}

impl ::auris_protocol::Telemetry for Noise {
    const ID: u8 = 2;
    const MOST: usize = 4;
}

impl ::auris_protocol::Encode for Noise {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.put(&self.levels);
    }
}

impl ::auris_protocol::Decode<'_> for Noise {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            levels: from.value()?,
        };
        ::core::result::Result::Ok(message)
    }
}

/// The state records of the product.
pub enum Records {}

impl ::auris_protocol::Records for Records {
    const ALL: &'static [(u8, usize)] = &[(1, 1), (2, 41), (5, 4), (6, 0), (7, 4)];
}

/// What the device is now, with the 50 bytes of its records.
pub type State = ::auris_protocol::State<Records, 5, 50>;

/// The readings that wait for the phones.
pub type Readings = ::auris_protocol::Readings<10>;

/// The commands of the product.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command<'a> {
    SetSpeed(SetSpeed),
    Faster(Faster),
    Rename(Rename<'a>),
}

impl<'a> ::auris_protocol::Requests<'a> for Command<'a> {
    const VERSION: [u8; 2] = VERSION;

    fn rule(group: u8, kind: u8) -> ::core::option::Option<::auris_protocol::Rule> {
        let (role, lease, reply) = match (group, kind) {
            (0x40, 1) => (::auris_protocol::auris::Role::User, ::core::option::Option::Some(LEASE_MOTOR), 129),
            (0x40, 2) => (::auris_protocol::auris::Role::User, ::core::option::Option::Some(LEASE_MOTOR), 130),
            (0x40, 3) => (::auris_protocol::auris::Role::User, ::core::option::Option::None, 131),
            _ => return ::core::option::Option::None,
        };
        ::core::option::Option::Some(::auris_protocol::Rule { role, lease, reply })
    }

    fn read(
        group: u8,
        kind: u8,
        from: &mut ::auris_protocol::Reader<'a>,
    ) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        ::core::result::Result::Ok(match (group, kind) {
            (0x40, 1) => Self::SetSpeed(from.value()?),
            (0x40, 2) => Self::Faster(from.value()?),
            (0x40, 3) => Self::Rename(from.value()?),
            _ => return ::core::result::Result::Err(::auris_protocol::Wrong::Malformed),
        })
    }
}
