// Made by auris-schema from the schema every_thing 2.3. Change that file, not this one.

const _: () = assert!(
    ::auris_protocol::GENERATED == 2,
    "this file is from another version of Auris. Make it again with auris-schema"
);

/// The major and the minor version of the schema.
pub const VERSION: [u8; 2] = [2, 3];

/// The scope of the lease `motor`.
pub const LEASE_MOTOR: u8 = 9;

/// The scope of the lease `horn`.
pub const LEASE_HORN: u8 = 0;

/// The scopes of all leases, for `Leases::new`.
pub const LEASES: [u8; 2] = [9, 0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Colour {
    Red = 3,
    Green = 1,
    DarkBlue = 255,
}

impl ::core::convert::From<Colour> for u8 {
    fn from(value: Colour) -> Self {
        value as u8
    }
}

impl ::auris_protocol::Encode for Colour {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.put(&(*self as u8));
    }
}

impl ::auris_protocol::Decode<'_> for Colour {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        ::core::result::Result::Ok(match from.value::<u8>()? {
            3 => Self::Red,
            1 => Self::Green,
            255 => Self::DarkBlue,
            _ => return ::core::result::Result::Err(::auris_protocol::Wrong::OutOfRange),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Side {
    Left = 0,
    Right = 1,
}

impl ::core::convert::From<Side> for u8 {
    fn from(value: Side) -> Self {
        value as u8
    }
}

impl ::auris_protocol::Encode for Side {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.put(&(*self as u8));
    }
}

impl ::auris_protocol::Decode<'_> for Side {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        ::core::result::Result::Ok(match from.value::<u8>()? {
            0 => Self::Left,
            1 => Self::Right,
            _ => return ::core::result::Result::Err(::auris_protocol::Wrong::OutOfRange),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Wrong {
    Other = 0,
    Same = 1,
}

impl ::core::convert::From<Wrong> for u8 {
    fn from(value: Wrong) -> Self {
        value as u8
    }
}

impl ::auris_protocol::Encode for Wrong {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.put(&(*self as u8));
    }
}

impl ::auris_protocol::Decode<'_> for Wrong {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        ::core::result::Result::Ok(match from.value::<u8>()? {
            0 => Self::Other,
            1 => Self::Same,
            _ => return ::core::result::Result::Err(::auris_protocol::Wrong::OutOfRange),
        })
    }
}

/// Why the product says no. The reasons of Auris are in `auris_protocol::auris`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Reason {
    TooHot = 128,
    LidOpen = 200,
}

impl ::core::convert::From<Reason> for u8 {
    fn from(value: Reason) -> Self {
        value as u8
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Numbers {
    pub on: bool,
    /// At least 5.
    pub a: u8,
    /// From 300 to 40000.
    pub b: u16,
    /// At most 4000000000.
    pub c: u32,
    /// From -5 to 5.
    pub d: i8,
    /// At least -300.
    pub e: i16,
    /// At most -7.
    pub f: i32,
    pub side: Side,
}

impl ::auris_protocol::Message for Numbers {
    const GROUP: u8 = 0x40;
    const KIND: u8 = 1;
    const MOST: usize = 20;
}

impl Numbers {
    fn is_kept(&self) -> bool {
        self.a >= 5
            && (300..=40000).contains(&self.b)
            && self.c <= 4000000000
            && (-5..=5).contains(&self.d)
            && self.e >= -300
            && self.f <= -7
    }
}

impl ::auris_protocol::Encode for Numbers {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.limit(self.is_kept());
        to.put(&self.on);
        to.put(&self.a);
        to.put(&self.b);
        to.put(&self.c);
        to.put(&self.d);
        to.put(&self.e);
        to.put(&self.f);
        to.put(&self.side);
    }
}

impl ::auris_protocol::Decode<'_> for Numbers {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            on: from.value()?,
            a: from.value()?,
            b: from.value()?,
            c: from.value()?,
            d: from.value()?,
            e: from.value()?,
            f: from.value()?,
            side: from.value()?,
        };
        if !message.is_kept() {
            return ::core::result::Result::Err(::auris_protocol::Wrong::OutOfRange);
        }
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NumbersReply<'a> {
    /// In mm.
    pub sum: i32,
    /// At most 5 bytes.
    pub note: &'a str,
}

impl ::auris_protocol::Message for NumbersReply<'_> {
    const GROUP: u8 = 0x40;
    const KIND: u8 = 129;
    const MOST: usize = 14;
}

impl NumbersReply<'_> {
    fn is_kept(&self) -> bool {
        self.note.len() <= 5
    }
}

impl ::auris_protocol::Encode for NumbersReply<'_> {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.limit(self.is_kept());
        to.put(&self.sum);
        to.put(&self.note);
    }
}

impl<'a> ::auris_protocol::Decode<'a> for NumbersReply<'a> {
    fn decode(from: &mut ::auris_protocol::Reader<'a>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            sum: from.value()?,
            note: from.value()?,
        };
        if !message.is_kept() {
            return ::core::result::Result::Err(::auris_protocol::Wrong::OutOfRange);
        }
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Texts<'a> {
    /// At most 40 bytes.
    pub title: &'a str,
    /// At most 64 bytes.
    pub data: &'a [u8],
}

impl ::auris_protocol::Message for Texts<'_> {
    const GROUP: u8 = 0x40;
    const KIND: u8 = 2;
    const MOST: usize = 111;
}

impl Texts<'_> {
    fn is_kept(&self) -> bool {
        self.title.len() <= 40
            && self.data.len() <= 64
    }
}

impl ::auris_protocol::Encode for Texts<'_> {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.limit(self.is_kept());
        to.put(&self.title);
        to.put(&self.data);
    }
}

impl<'a> ::auris_protocol::Decode<'a> for Texts<'a> {
    fn decode(from: &mut ::auris_protocol::Reader<'a>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            title: from.value()?,
            data: from.value()?,
        };
        if !message.is_kept() {
            return ::core::result::Result::Err(::auris_protocol::Wrong::OutOfRange);
        }
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextsReply;

impl ::auris_protocol::Message for TextsReply {
    const GROUP: u8 = 0x40;
    const KIND: u8 = 130;
    const MOST: usize = 4;
}

impl ::auris_protocol::Encode for TextsReply {
    fn encode(&self, _: &mut ::auris_protocol::Writer<'_>) {
    }
}

impl ::auris_protocol::Decode<'_> for TextsReply {
    fn decode(_: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        ::core::result::Result::Ok(Self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lists {
    pub flags: [bool; 3],
    pub colours: [Colour; 2],
    /// From -100 to 100.
    pub levels: [i16; 3],
    pub one: [u32; 1],
}

impl ::auris_protocol::Message for Lists {
    const GROUP: u8 = 0x40;
    const KIND: u8 = 126;
    const MOST: usize = 19;
}

impl Lists {
    fn is_kept(&self) -> bool {
        self.levels.iter().all(|item| (-100..=100).contains(item))
    }
}

impl ::auris_protocol::Encode for Lists {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.limit(self.is_kept());
        to.put(&self.flags);
        to.put(&self.colours);
        to.put(&self.levels);
        to.put(&self.one);
    }
}

impl ::auris_protocol::Decode<'_> for Lists {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            flags: from.value()?,
            colours: from.value()?,
            levels: from.value()?,
            one: from.value()?,
        };
        if !message.is_kept() {
            return ::core::result::Result::Err(::auris_protocol::Wrong::OutOfRange);
        }
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListsReply;

impl ::auris_protocol::Message for ListsReply {
    const GROUP: u8 = 0x40;
    const KIND: u8 = 254;
    const MOST: usize = 4;
}

impl ::auris_protocol::Encode for ListsReply {
    fn encode(&self, _: &mut ::auris_protocol::Writer<'_>) {
    }
}

impl ::auris_protocol::Decode<'_> for ListsReply {
    fn decode(_: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        ::core::result::Result::Ok(Self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grown<'a> {
    pub first: u8,
    /// At least 1. Since version 2.1.
    pub second: u16,
    /// Since version 2.1.
    pub third: Colour,
    /// At most 20 bytes. Since version 2.2.
    pub fourth: &'a str,
    /// At most 4 bytes. Since version 2.3.
    pub fifth: &'a [u8],
    /// Since version 2.3.
    pub sixth: [i8; 2],
    /// Since version 2.3.
    pub seventh: bool,
}

impl ::auris_protocol::Message for Grown<'_> {
    const GROUP: u8 = 0x40;
    const KIND: u8 = 3;
    const MOST: usize = 38;
}

impl Grown<'_> {
    fn is_kept(&self) -> bool {
        self.second >= 1
            && self.fourth.len() <= 20
            && self.fifth.len() <= 4
    }
}

impl ::auris_protocol::Encode for Grown<'_> {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.limit(self.is_kept());
        to.put(&self.first);
        to.put(&self.second);
        to.put(&self.third);
        to.put(&self.fourth);
        to.put(&self.fifth);
        to.put(&self.sixth);
        to.put(&self.seventh);
    }
}

impl<'a> ::auris_protocol::Decode<'a> for Grown<'a> {
    fn decode(from: &mut ::auris_protocol::Reader<'a>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let mut message = Self {
            first: from.value()?,
            second: 500,
            third: Colour::DarkBlue,
            fourth: "it's $5",
            fifth: &[],
            sixth: [-1, -1],
            seventh: true,
        };
        if !from.is_empty() {
            message.second = from.value()?;
            message.third = from.value()?;
        }
        if !from.is_empty() {
            message.fourth = from.value()?;
        }
        if !from.is_empty() {
            message.fifth = from.value()?;
            message.sixth = from.value()?;
            message.seventh = from.value()?;
        }
        if !message.is_kept() {
            return ::core::result::Result::Err(::auris_protocol::Wrong::OutOfRange);
        }
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GrownReply;

impl ::auris_protocol::Message for GrownReply {
    const GROUP: u8 = 0x40;
    const KIND: u8 = 131;
    const MOST: usize = 4;
}

impl ::auris_protocol::Encode for GrownReply {
    fn encode(&self, _: &mut ::auris_protocol::Writer<'_>) {
    }
}

impl ::auris_protocol::Decode<'_> for GrownReply {
    fn decode(_: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        ::core::result::Result::Ok(Self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OnlyNew {
    /// Since version 2.2.
    pub level: u8,
}

impl ::auris_protocol::Message for OnlyNew {
    const GROUP: u8 = 0x40;
    const KIND: u8 = 4;
    const MOST: usize = 5;
}

impl ::auris_protocol::Encode for OnlyNew {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.put(&self.level);
    }
}

impl ::auris_protocol::Decode<'_> for OnlyNew {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let mut message = Self {
            level: 7,
        };
        if !from.is_empty() {
            message.level = from.value()?;
        }
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OnlyNewReply;

impl ::auris_protocol::Message for OnlyNewReply {
    const GROUP: u8 = 0x40;
    const KIND: u8 = 132;
    const MOST: usize = 4;
}

impl ::auris_protocol::Encode for OnlyNewReply {
    fn encode(&self, _: &mut ::auris_protocol::Writer<'_>) {
    }
}

impl ::auris_protocol::Decode<'_> for OnlyNewReply {
    fn decode(_: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        ::core::result::Result::Ok(Self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Nothing;

impl ::auris_protocol::Message for Nothing {
    const GROUP: u8 = 0x40;
    const KIND: u8 = 5;
    const MOST: usize = 4;
}

impl ::auris_protocol::Encode for Nothing {
    fn encode(&self, _: &mut ::auris_protocol::Writer<'_>) {
    }
}

impl ::auris_protocol::Decode<'_> for Nothing {
    fn decode(_: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        ::core::result::Result::Ok(Self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NothingReply;

impl ::auris_protocol::Message for NothingReply {
    const GROUP: u8 = 0x40;
    const KIND: u8 = 133;
    const MOST: usize = 4;
}

impl ::auris_protocol::Encode for NothingReply {
    fn encode(&self, _: &mut ::auris_protocol::Writer<'_>) {
    }
}

impl ::auris_protocol::Decode<'_> for NothingReply {
    fn decode(_: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        ::core::result::Result::Ok(Self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place<'a> {
    /// In mm.
    pub at: [i32; 2],
    /// At most 12 bytes.
    pub label: &'a str,
    /// Since version 2.3.
    pub moving: bool,
}

impl ::auris_protocol::Record for Place<'_> {
    const ID: u8 = 1;
    const MOST: usize = 22;
}

impl Place<'_> {
    fn is_kept(&self) -> bool {
        self.label.len() <= 12
    }
}

impl ::auris_protocol::Encode for Place<'_> {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.limit(self.is_kept());
        to.put(&self.at);
        to.put(&self.label);
        to.put(&self.moving);
    }
}

impl<'a> ::auris_protocol::Decode<'a> for Place<'a> {
    fn decode(from: &mut ::auris_protocol::Reader<'a>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let mut message = Self {
            at: from.value()?,
            label: from.value()?,
            moving: false,
        };
        if !from.is_empty() {
            message.moving = from.value()?;
        }
        if !message.is_kept() {
            return ::core::result::Result::Err(::auris_protocol::Wrong::OutOfRange);
        }
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Empty;

impl ::auris_protocol::Record for Empty {
    const ID: u8 = 126;
    const MOST: usize = 0;
}

impl ::auris_protocol::Encode for Empty {
    fn encode(&self, _: &mut ::auris_protocol::Writer<'_>) {
    }
}

impl ::auris_protocol::Decode<'_> for Empty {
    fn decode(_: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        ::core::result::Result::Ok(Self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Motor {
    /// In mA.
    pub current: i32,
}

impl ::auris_protocol::Telemetry for Motor {
    const ID: u8 = 7;
    const MOST: usize = 4;
}

impl ::auris_protocol::Encode for Motor {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.put(&self.current);
    }
}

impl ::auris_protocol::Decode<'_> for Motor {
    fn decode(from: &mut ::auris_protocol::Reader<'_>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            current: from.value()?,
        };
        ::core::result::Result::Ok(message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Debug<'a> {
    /// At most 9 bytes.
    pub utf8: &'a str,
    pub wrong: Wrong,
}

impl ::auris_protocol::Telemetry for Debug<'_> {
    const ID: u8 = 8;
    const MOST: usize = 11;
}

impl Debug<'_> {
    fn is_kept(&self) -> bool {
        self.utf8.len() <= 9
    }
}

impl ::auris_protocol::Encode for Debug<'_> {
    fn encode(&self, to: &mut ::auris_protocol::Writer<'_>) {
        to.limit(self.is_kept());
        to.put(&self.utf8);
        to.put(&self.wrong);
    }
}

impl<'a> ::auris_protocol::Decode<'a> for Debug<'a> {
    fn decode(from: &mut ::auris_protocol::Reader<'a>) -> ::core::result::Result<Self, ::auris_protocol::Wrong> {
        let message = Self {
            utf8: from.value()?,
            wrong: from.value()?,
        };
        if !message.is_kept() {
            return ::core::result::Result::Err(::auris_protocol::Wrong::OutOfRange);
        }
        ::core::result::Result::Ok(message)
    }
}

/// The state records of the product.
pub enum Records {}

impl ::auris_protocol::Records for Records {
    const ALL: &'static [(u8, usize)] = &[(1, 22), (126, 0)];
}

/// What the device is now, with the 22 bytes of its records.
pub type State = ::auris_protocol::State<Records, 2, 22>;

/// The readings that wait for the phones.
pub type Readings = ::auris_protocol::Readings<17>;

/// The commands of the product.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command<'a> {
    Numbers(Numbers),
    Texts(Texts<'a>),
    Lists(Lists),
    Grown(Grown<'a>),
    OnlyNew(OnlyNew),
    Nothing(Nothing),
}

impl<'a> ::auris_protocol::Requests<'a> for Command<'a> {
    const VERSION: [u8; 2] = VERSION;

    fn rule(group: u8, kind: u8) -> ::core::option::Option<::auris_protocol::Rule> {
        let (role, lease, reply) = match (group, kind) {
            (0x40, 1) => (::auris_protocol::auris::Role::User, ::core::option::Option::None, 129),
            (0x40, 2) => (::auris_protocol::auris::Role::Owner, ::core::option::Option::Some(LEASE_MOTOR), 130),
            (0x40, 126) => (::auris_protocol::auris::Role::User, ::core::option::Option::Some(LEASE_HORN), 254),
            (0x40, 3) => (::auris_protocol::auris::Role::User, ::core::option::Option::None, 131),
            (0x40, 4) => (::auris_protocol::auris::Role::User, ::core::option::Option::None, 132),
            (0x40, 5) => (::auris_protocol::auris::Role::Owner, ::core::option::Option::None, 133),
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
            (0x40, 1) => Self::Numbers(from.value()?),
            (0x40, 2) => Self::Texts(from.value()?),
            (0x40, 126) => Self::Lists(from.value()?),
            (0x40, 3) => Self::Grown(from.value()?),
            (0x40, 4) => Self::OnlyNew(from.value()?),
            (0x40, 5) => Self::Nothing(from.value()?),
            _ => return ::core::result::Result::Err(::auris_protocol::Wrong::Malformed),
        })
    }
}
