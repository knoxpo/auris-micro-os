// Made by auris-schema from the schema auris 1.0. Change that file, not this one.

const _: () = assert!(
    ::auris_protocol::GENERATED == 2,
    "this file is from another version of Auris. Make it again with auris-schema"
);

/// The major and the minor version of the schema.
pub const VERSION: [u8; 2] = [1, 0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Role {
    None = 0,
    User = 1,
    Owner = 2,
}

impl ::core::convert::From<Role> for u8 {
    fn from(value: Role) -> Self {
        value as u8
    }
}

impl ::auris_protocol::Encode for Role {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.put(&(*self as u8));
    }
}

impl ::auris_protocol::Decode<'_> for Role {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        ::core::result::Result::Ok(match from.value::<u8>()? {
            0 => Self::None,
            1 => Self::User,
            2 => Self::Owner,
            _ => return ::core::result::Result::Err(::auris_protocol::Wrong::OutOfRange),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Reason {
    Unknown = 1,
    Malformed = 2,
    TooLarge = 3,
    Version = 4,
    NotProved = 5,
    NotAllowed = 6,
    Closed = 7,
    Blocked = 8,
    Busy = 9,
    OutOfRange = 10,
    NeedsLease = 11,
    LeaseTaken = 12,
    NotNow = 13,
    Failed = 14,
    OwnersPlace = 15,
}

impl ::core::convert::From<Reason> for u8 {
    fn from(value: Reason) -> Self {
        value as u8
    }
}

impl ::auris_protocol::Encode for Reason {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.put(&(*self as u8));
    }
}

impl ::auris_protocol::Decode<'_> for Reason {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        ::core::result::Result::Ok(match from.value::<u8>()? {
            1 => Self::Unknown,
            2 => Self::Malformed,
            3 => Self::TooLarge,
            4 => Self::Version,
            5 => Self::NotProved,
            6 => Self::NotAllowed,
            7 => Self::Closed,
            8 => Self::Blocked,
            9 => Self::Busy,
            10 => Self::OutOfRange,
            11 => Self::NeedsLease,
            12 => Self::LeaseTaken,
            13 => Self::NotNow,
            14 => Self::Failed,
            15 => Self::OwnersPlace,
            _ => return ::core::result::Result::Err(::auris_protocol::Wrong::OutOfRange),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hello {
    pub protocol: [u8; 2],
    pub schema: [u8; 2],
    /// In bytes. At least 128.
    pub largest: u16,
}

impl ::auris_protocol::Message for Hello {
    const GROUP: u8 = 0x00;
    const KIND: u8 = 1;
    const MOST: usize = 10;
}

impl Hello {
    fn is_kept(&self) -> bool {
        self.largest >= 128
    }
}

impl ::auris_protocol::Encode for Hello {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.limit(self.is_kept());
        to.put(&self.protocol);
        to.put(&self.schema);
        to.put(&self.largest);
    }
}

impl ::auris_protocol::Decode<'_> for Hello {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            protocol: from.value()?,
            schema: from.value()?,
            largest: from.value()?,
        };
        if !message.is_kept() {
            return ::core::result::Result::Err(::auris_protocol::Wrong::OutOfRange);
        }
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Welcome {
    pub protocol: [u8; 2],
    pub schema: [u8; 2],
    /// In bytes.
    pub largest: u16,
    pub remembered: Role,
}

impl ::auris_protocol::Message for Welcome {
    const GROUP: u8 = 0x00;
    const KIND: u8 = 129;
    const MOST: usize = 11;
}

impl ::auris_protocol::Encode for Welcome {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.put(&self.protocol);
        to.put(&self.schema);
        to.put(&self.largest);
        to.put(&self.remembered);
    }
}

impl ::auris_protocol::Decode<'_> for Welcome {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            protocol: from.value()?,
            schema: from.value()?,
            largest: from.value()?,
            remembered: from.value()?,
        };
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refused {
    pub reason: u8,
    /// In ms.
    pub wait: u32,
}

impl ::auris_protocol::Message for Refused {
    const GROUP: u8 = 0x00;
    const KIND: u8 = 255;
    const MOST: usize = 9;
}

impl ::auris_protocol::Encode for Refused {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.put(&self.reason);
        to.put(&self.wait);
    }
}

impl ::auris_protocol::Decode<'_> for Refused {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            reason: from.value()?,
            wait: from.value()?,
        };
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Prove<'a> {
    /// At most 256 bytes.
    pub proof: &'a [u8],
}

/// Its content never goes into a log.
impl ::core::fmt::Debug for Prove<'_> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str("Prove(..)")
    }
}

impl ::auris_protocol::Message for Prove<'_> {
    const GROUP: u8 = 0x01;
    const KIND: u8 = 1;
    const MOST: usize = 262;
}

impl Prove<'_> {
    fn is_kept(&self) -> bool {
        self.proof.len() <= 256
    }
}

impl ::auris_protocol::Encode for Prove<'_> {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.limit(self.is_kept());
        to.put(&self.proof);
    }
}

impl<'a> ::auris_protocol::Decode<'a> for Prove<'a> {
    fn decode(from: &mut ::auris_protocol::Reader<'a>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            proof: from.value()?,
        };
        if !message.is_kept() {
            return ::core::result::Result::Err(::auris_protocol::Wrong::OutOfRange);
        }
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Continue<'a> {
    /// At most 256 bytes.
    pub proof: &'a [u8],
}

/// Its content never goes into a log.
impl ::core::fmt::Debug for Continue<'_> {
    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
        f.write_str("Continue(..)")
    }
}

impl ::auris_protocol::Message for Continue<'_> {
    const GROUP: u8 = 0x01;
    const KIND: u8 = 129;
    const MOST: usize = 262;
}

impl Continue<'_> {
    fn is_kept(&self) -> bool {
        self.proof.len() <= 256
    }
}

impl ::auris_protocol::Encode for Continue<'_> {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.limit(self.is_kept());
        to.put(&self.proof);
    }
}

impl<'a> ::auris_protocol::Decode<'a> for Continue<'a> {
    fn decode(from: &mut ::auris_protocol::Reader<'a>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            proof: from.value()?,
        };
        if !message.is_kept() {
            return ::core::result::Result::Err(::auris_protocol::Wrong::OutOfRange);
        }
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Proved {
    pub role: Role,
}

impl ::auris_protocol::Message for Proved {
    const GROUP: u8 = 0x01;
    const KIND: u8 = 130;
    const MOST: usize = 5;
}

impl ::auris_protocol::Encode for Proved {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.put(&self.role);
    }
}

impl ::auris_protocol::Decode<'_> for Proved {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            role: from.value()?,
        };
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GetDevice;

impl ::auris_protocol::Message for GetDevice {
    const GROUP: u8 = 0x01;
    const KIND: u8 = 2;
    const MOST: usize = 4;
}

impl ::auris_protocol::Encode for GetDevice {
    fn encode(&self, _: &mut ::auris_protocol::Writer<'_>) {
    }
}

impl ::auris_protocol::Decode<'_> for GetDevice {
    fn decode(_: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        ::core::result::Result::Ok(Self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Device<'a> {
    pub id: [u8; 16],
    /// At most 32 bytes.
    pub product: &'a str,
    /// At most 32 bytes.
    pub name: &'a str,
    pub firmware: [u16; 3],
}

impl ::auris_protocol::Message for Device<'_> {
    const GROUP: u8 = 0x01;
    const KIND: u8 = 131;
    const MOST: usize = 92;
}

impl Device<'_> {
    fn is_kept(&self) -> bool {
        self.product.len() <= 32
            && self.name.len() <= 32
    }
}

impl ::auris_protocol::Encode for Device<'_> {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.limit(self.is_kept());
        to.put(&self.id);
        to.put(&self.product);
        to.put(&self.name);
        to.put(&self.firmware);
    }
}

impl<'a> ::auris_protocol::Decode<'a> for Device<'a> {
    fn decode(from: &mut ::auris_protocol::Reader<'a>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            id: from.value()?,
            product: from.value()?,
            name: from.value()?,
            firmware: from.value()?,
        };
        if !message.is_kept() {
            return ::core::result::Result::Err(::auris_protocol::Wrong::OutOfRange);
        }
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetName<'a> {
    /// At most 32 bytes.
    pub name: &'a str,
}

impl ::auris_protocol::Message for SetName<'_> {
    const GROUP: u8 = 0x01;
    const KIND: u8 = 3;
    const MOST: usize = 37;
}

impl SetName<'_> {
    fn is_kept(&self) -> bool {
        self.name.len() <= 32
    }
}

impl ::auris_protocol::Encode for SetName<'_> {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.limit(self.is_kept());
        to.put(&self.name);
    }
}

impl<'a> ::auris_protocol::Decode<'a> for SetName<'a> {
    fn decode(from: &mut ::auris_protocol::Reader<'a>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            name: from.value()?,
        };
        if !message.is_kept() {
            return ::core::result::Result::Err(::auris_protocol::Wrong::OutOfRange);
        }
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ForgetOthers;

impl ::auris_protocol::Message for ForgetOthers {
    const GROUP: u8 = 0x01;
    const KIND: u8 = 4;
    const MOST: usize = 4;
}

impl ::auris_protocol::Encode for ForgetOthers {
    fn encode(&self, _: &mut ::auris_protocol::Writer<'_>) {
    }
}

impl ::auris_protocol::Decode<'_> for ForgetOthers {
    fn decode(_: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        ::core::result::Result::Ok(Self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Done;

impl ::auris_protocol::Message for Done {
    const GROUP: u8 = 0x01;
    const KIND: u8 = 132;
    const MOST: usize = 4;
}

impl ::auris_protocol::Encode for Done {
    fn encode(&self, _: &mut ::auris_protocol::Writer<'_>) {
    }
}

impl ::auris_protocol::Decode<'_> for Done {
    fn decode(_: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        ::core::result::Result::Ok(Self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sync {
    pub start: u32,
    pub revision: u32,
}

impl ::auris_protocol::Message for Sync {
    const GROUP: u8 = 0x02;
    const KIND: u8 = 1;
    const MOST: usize = 12;
}

impl ::auris_protocol::Encode for Sync {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.put(&self.start);
        to.put(&self.revision);
    }
}

impl ::auris_protocol::Decode<'_> for Sync {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            start: from.value()?,
            revision: from.value()?,
        };
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Synced {
    pub start: u32,
    pub revision: u32,
}

impl ::auris_protocol::Message for Synced {
    const GROUP: u8 = 0x02;
    const KIND: u8 = 129;
    const MOST: usize = 12;
}

impl ::auris_protocol::Encode for Synced {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.put(&self.start);
        to.put(&self.revision);
    }
}

impl ::auris_protocol::Decode<'_> for Synced {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            start: from.value()?,
            revision: from.value()?,
        };
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Take {
    pub scope: u8,
    /// In ms.
    pub time: u16,
}

impl ::auris_protocol::Message for Take {
    const GROUP: u8 = 0x03;
    const KIND: u8 = 1;
    const MOST: usize = 7;
}

impl ::auris_protocol::Encode for Take {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.put(&self.scope);
        to.put(&self.time);
    }
}

impl ::auris_protocol::Decode<'_> for Take {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            scope: from.value()?,
            time: from.value()?,
        };
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Release {
    pub scope: u8,
}

impl ::auris_protocol::Message for Release {
    const GROUP: u8 = 0x03;
    const KIND: u8 = 2;
    const MOST: usize = 5;
}

impl ::auris_protocol::Encode for Release {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.put(&self.scope);
    }
}

impl ::auris_protocol::Decode<'_> for Release {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            scope: from.value()?,
        };
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Given {
    pub scope: u8,
    /// In ms.
    pub time: u16,
}

impl ::auris_protocol::Message for Given {
    const GROUP: u8 = 0x03;
    const KIND: u8 = 129;
    const MOST: usize = 7;
}

impl ::auris_protocol::Encode for Given {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.put(&self.scope);
        to.put(&self.time);
    }
}

impl ::auris_protocol::Decode<'_> for Given {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            scope: from.value()?,
            time: from.value()?,
        };
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Released {
    pub scope: u8,
}

impl ::auris_protocol::Message for Released {
    const GROUP: u8 = 0x03;
    const KIND: u8 = 130;
    const MOST: usize = 5;
}

impl ::auris_protocol::Encode for Released {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.put(&self.scope);
    }
}

impl ::auris_protocol::Decode<'_> for Released {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            scope: from.value()?,
        };
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ended {
    pub scope: u8,
}

impl ::auris_protocol::Message for Ended {
    const GROUP: u8 = 0x03;
    const KIND: u8 = 131;
    const MOST: usize = 5;
}

impl ::auris_protocol::Encode for Ended {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.put(&self.scope);
    }
}

impl ::auris_protocol::Decode<'_> for Ended {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            scope: from.value()?,
        };
        ::core::result::Result::Ok(message)
    }
}

/// What a phone can ask of Auris.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request<'a> {
    Hello(Hello),
    Prove(Prove<'a>),
    GetDevice(GetDevice),
    SetName(SetName<'a>),
    ForgetOthers(ForgetOthers),
    Sync(Sync),
    Take(Take),
    Release(Release),
}

impl<'a> ::auris_protocol::Requests<'a> for Request<'a> {
    const VERSION: [u8; 2] = VERSION;

    fn rule(group: u8, kind: u8) -> ::core::option::Option<::auris_protocol::Rule> {
        let (role, lease, reply) = match (group, kind) {
            (0x00, 1) => (::auris_protocol::auris::Role::None, ::core::option::Option::None, 129),
            (0x01, 1) => (::auris_protocol::auris::Role::None, ::core::option::Option::None, 130),
            (0x01, 2) => (::auris_protocol::auris::Role::User, ::core::option::Option::None, 131),
            (0x01, 3) => (::auris_protocol::auris::Role::Owner, ::core::option::Option::None, 132),
            (0x01, 4) => (::auris_protocol::auris::Role::Owner, ::core::option::Option::None, 132),
            (0x02, 1) => (::auris_protocol::auris::Role::User, ::core::option::Option::None, 129),
            (0x03, 1) => (::auris_protocol::auris::Role::User, ::core::option::Option::None, 129),
            (0x03, 2) => (::auris_protocol::auris::Role::User, ::core::option::Option::None, 130),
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
            (0x00, 1) => Self::Hello(from.value()?),
            (0x01, 1) => Self::Prove(from.value()?),
            (0x01, 2) => Self::GetDevice(from.value()?),
            (0x01, 3) => Self::SetName(from.value()?),
            (0x01, 4) => Self::ForgetOthers(from.value()?),
            (0x02, 1) => Self::Sync(from.value()?),
            (0x03, 1) => Self::Take(from.value()?),
            (0x03, 2) => Self::Release(from.value()?),
            _ => return ::core::result::Result::Err(::auris_protocol::Wrong::Malformed),
        })
    }
}
