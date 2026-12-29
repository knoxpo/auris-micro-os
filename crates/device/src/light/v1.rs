//! The first version of the lights.
//!
//! A driver keeps what the program wanted apart from what the light accepted, and sends all of it with
//! each call. So the next call repairs an error. [`Wanted`] does that part for it.
use crate::Error;

/// How much light comes out, and not what the eye sees: half of it looks much brighter than half.
/// 0 is dark, and `u16::MAX` is full.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Brightness(pub u16);

impl Brightness {
    pub const FULL: Self = Self(u16::MAX);

    /// More than 100 is full.
    pub const fn percent(percent: u8) -> Self {
        let percent = if percent > 100 { 100 } else { percent };
        Self((percent as u32 * u16::MAX as u32 / 100) as u16)
    }

    /// For a driver: the step of a part that has `steps` of them above off. Only a brightness of 0 is
    /// step 0.
    pub const fn step_of(self, steps: u16) -> u16 {
        self.share(steps, u16::MAX)
    }

    /// For a driver: what is left of it for one colour of an LED, where 255 is all. It becomes 0 only if
    /// one of the two is 0.
    pub const fn of_color(self, color: u8) -> Self {
        Self(self.share(color as u16, u8::MAX as u16))
    }

    const fn share(self, part: u16, whole: u16) -> u16 {
        let share = (self.0 as u32 * part as u32 / whole as u32) as u16;
        if share == 0 && self.0 > 0 && part > 0 {
            1
        } else {
            share
        }
    }
}

/// How much of each colour, where 255 is all of it. Like the brightness, it is the light that comes out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

impl Rgb {
    pub const BLACK: Self = Self::new(0, 0, 0);
    pub const WHITE: Self = Self::new(255, 255, 255);

    pub const fn new(red: u8, green: u8, blue: u8) -> Self {
        Self { red, green, blue }
    }
}

/// `light.v1`: a light, on or off.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is no light",
    label = "this program needs a light",
    note = "choose a driver that provides `light.v1`"
)]
pub trait Light {
    /// Turns it on or off. After an error nobody knows what the light shows, and the next call that
    /// works, of any kind, brings what was wanted last.
    async fn turn(&mut self, on: bool) -> Result<(), Error>;

    /// What was last accepted. `None` before the first `turn` and after an error. Nothing measures the
    /// light itself.
    fn is_on(&self) -> Option<bool>;
}

/// `light.dim.v1`: a light with a brightness.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be dimmed",
    label = "this program needs a brightness",
    note = "choose a driver that provides `light.dim.v1`"
)]
pub trait Dim {
    /// It is full at the start. This does not turn the light on. Before the first `turn` of `Light` it
    /// is only kept. Above 0 the light never becomes dark.
    async fn set_brightness(&mut self, to: Brightness) -> Result<(), Error>;

    /// How many steps of brightness there are above off.
    fn brightness_steps(&self) -> u16;
}

/// `light.color.v1`: a light with a colour.
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no colour",
    label = "this program needs a colour",
    note = "choose a driver that provides `light.color.v1`"
)]
pub trait Color {
    /// It is white at the start. This does not turn the light on. Before the first `turn` of `Light` it
    /// is only kept.
    async fn set_color(&mut self, to: Rgb) -> Result<(), Error>;
}

/// What one light of a strip or a bank can show: `Rgb` or `Brightness`.
pub trait LightValue: Copy {
    const OFF: Self;

    /// The nearest to this colour with this brightness. A light without colours leaves the colour out.
    fn new(color: Rgb, brightness: Brightness) -> Self;
}

impl LightValue for Rgb {
    const OFF: Self = Self::BLACK;

    fn new(color: Rgb, brightness: Brightness) -> Self {
        let part = |color| brightness.of_color(color).step_of(u8::MAX as u16) as u8;
        Self::new(part(color.red), part(color.green), part(color.blue))
    }
}

impl LightValue for Brightness {
    const OFF: Self = Self(0);

    fn new(_: Rgb, brightness: Brightness) -> Self {
        brightness
    }
}

/// `light.strip.v1` with the value `Rgb`, and `light.bank.v1` with `Brightness`: many lights in a row.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a row of lights",
    label = "this program needs a strip or a bank of lights",
    note = "choose a driver that provides `light.strip.v1` or `light.bank.v1`"
)]
pub trait Lights {
    type Value: LightValue;

    fn count(&self) -> usize;

    /// How many steps of brightness each has above off.
    fn steps(&self) -> u16;

    /// Sets the lights from `first` on. The others stay as they were wanted last, which is off at the
    /// start. All of them change at once.
    ///
    /// Each call can send everything, so write many at once and not one after the other. After an error,
    /// the next call that works brings what was wanted before too. Lights that are not there are
    /// `Unsupported`, and then nothing changes.
    async fn write(&mut self, first: usize, values: &[Self::Value]) -> Result<(), Error>;

    /// Sets all lights to one value.
    async fn fill(&mut self, value: Self::Value) -> Result<(), Error>;
}

impl<T: Light> Light for &mut T {
    async fn turn(&mut self, on: bool) -> Result<(), Error> {
        (**self).turn(on).await
    }

    fn is_on(&self) -> Option<bool> {
        (**self).is_on()
    }
}

impl<T: Dim> Dim for &mut T {
    async fn set_brightness(&mut self, to: Brightness) -> Result<(), Error> {
        (**self).set_brightness(to).await
    }

    fn brightness_steps(&self) -> u16 {
        (**self).brightness_steps()
    }
}

impl<T: Color> Color for &mut T {
    async fn set_color(&mut self, to: Rgb) -> Result<(), Error> {
        (**self).set_color(to).await
    }
}

impl<T: Lights> Lights for &mut T {
    type Value = T::Value;

    fn count(&self) -> usize {
        (**self).count()
    }

    fn steps(&self) -> u16 {
        (**self).steps()
    }

    async fn write(&mut self, first: usize, values: &[T::Value]) -> Result<(), Error> {
        (**self).write(first, values).await
    }

    async fn fill(&mut self, value: T::Value) -> Result<(), Error> {
        (**self).fill(value).await
    }
}

/// For a driver of one light: what the program wants, and what the light accepted.
///
/// ```ignore
/// async fn set_brightness(&mut self, to: Brightness) -> Result<(), Error> {
///     self.wanted.brightness = to;
///     self.show() // begins with `send`, and ends with `accepted` if the light took it
/// }
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Wanted {
    pub brightness: Brightness,
    pub color: Rgb,
    on: Option<bool>,
    accepted: bool,
}

impl Wanted {
    /// Full and white, and nobody has said yet whether it is on.
    pub const NEW: Self = Self {
        brightness: Brightness::FULL,
        color: Rgb::WHITE,
        on: None,
        accepted: false,
    };

    /// For `Light::turn`. Nothing is sent yet.
    pub const fn turn(&mut self, on: bool) {
        self.on = Some(on);
    }

    /// Whether the light has to be on now. `None` before the first `turn`: then send nothing. Until
    /// [`accepted`](Self::accepted), nobody knows what the light shows, also if a task drops the call
    /// halfway.
    pub const fn send(&mut self) -> Option<bool> {
        self.accepted = false;
        self.on
    }

    /// The light took all of it.
    pub const fn accepted(&mut self) {
        self.accepted = true;
    }

    /// For `Light::is_on`.
    pub const fn is_on(&self) -> Option<bool> {
        if self.accepted { self.on } else { None }
    }
}

/// A whole strip or bank as one light, for a program that knows only a single one.
#[derive(Debug)]
pub struct AsOne<L> {
    lights: L,
    wanted: Wanted,
}

impl<L: Lights> AsOne<L> {
    pub const fn new(lights: L) -> Self {
        Self {
            lights,
            wanted: Wanted::NEW,
        }
    }

    async fn show(&mut self) -> Result<(), Error> {
        let Some(on) = self.wanted.send() else {
            return Ok(());
        };
        let value = if on {
            L::Value::new(self.wanted.color, self.wanted.brightness)
        } else {
            L::Value::OFF
        };
        self.lights.fill(value).await?;
        self.wanted.accepted();
        Ok(())
    }
}

impl<L: Lights> Light for AsOne<L> {
    async fn turn(&mut self, on: bool) -> Result<(), Error> {
        self.wanted.turn(on);
        self.show().await
    }

    fn is_on(&self) -> Option<bool> {
        self.wanted.is_on()
    }
}

impl<L: Lights> Dim for AsOne<L> {
    async fn set_brightness(&mut self, to: Brightness) -> Result<(), Error> {
        self.wanted.brightness = to;
        self.show().await
    }

    fn brightness_steps(&self) -> u16 {
        self.lights.steps()
    }
}

impl<L: Lights<Value = Rgb>> Color for AsOne<L> {
    async fn set_color(&mut self, to: Rgb) -> Result<(), Error> {
        self.wanted.color = to;
        self.show().await
    }
}
