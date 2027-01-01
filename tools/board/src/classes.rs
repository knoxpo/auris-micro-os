//! The kinds of devices that this Auris knows, and what it can make of a driver.

/// Which trait each interface is, and what Auris can turn into what.
pub struct Classes {
    pub traits: &'static [(&'static str, &'static str)],
    pub bridges: &'static [Bridge],
}

/// Something in `auris::device` that makes one kind of device from another.
pub struct Bridge {
    pub from: &'static str,
    pub makes: &'static [&'static str],
    /// A function that takes the driver.
    pub with: &'static str,
    /// Whether the result still has everything else that the driver has.
    pub keeps: bool,
}

/// Those of `auris::device`.
pub const CLASSES: Classes = Classes {
    traits: &[
        ("light.v1", "light::v1::Light"),
        ("light.dim.v1", "light::v1::Dim"),
        ("light.color.v1", "light::v1::Color"),
        (
            "light.strip.v1",
            "light::v1::Lights<Value = ::auris::device::light::v1::Rgb>",
        ),
        (
            "light.bank.v1",
            "light::v1::Lights<Value = ::auris::device::light::v1::Brightness>",
        ),
        ("sensor.light.v1", "light_sensor::v1::LightSensor"),
        (
            "sensor.light.continuous.v1",
            "light_sensor::v1::ContinuousLight",
        ),
        (
            "sensor.temperature.v1",
            "temperature::v1::TemperatureSensor",
        ),
        ("sensor.humidity.v1", "humidity::v1::HumiditySensor"),
        ("sensor.climate.v1", "climate::v1::ClimateSensor"),
        ("sensor.distance.v1", "distance::v1::DistanceSensor"),
    ],
    bridges: &[
        Bridge {
            from: "light.strip.v1",
            makes: &["light.v1", "light.dim.v1", "light.color.v1"],
            with: "light::v1::AsOne::new",
            keeps: false,
        },
        Bridge {
            from: "light.bank.v1",
            makes: &["light.v1", "light.dim.v1"],
            with: "light::v1::AsOne::new",
            keeps: false,
        },
    ],
};

/// What a program gets from a device.
#[derive(Debug, PartialEq, Eq)]
pub struct Given {
    /// In `auris::device`.
    pub traits: Vec<&'static str>,
    /// Goes around the driver.
    pub with: Option<&'static str>,
}

/// Why there is nothing.
#[derive(Debug, PartialEq, Eq)]
pub enum Missing {
    /// Auris knows nothing of what the driver provides.
    NothingKnown,
    /// The driver does not have the class, and Auris cannot make it.
    Class,
}

impl Classes {
    fn trait_of(&self, interface: &str) -> Option<&'static str> {
        let (_, found) = self.traits.iter().find(|(name, _)| *name == interface)?;
        Some(found)
    }

    /// Without a class, it is everything that the driver provides. What Auris does not know is left out.
    pub fn give(&self, provides: &[String], class: Option<&str>) -> Result<Given, Missing> {
        let has = |name: &str| provides.iter().any(|p| p == name);
        let known = || provides.iter().filter_map(|p| self.trait_of(p));
        let made_from = |class: &str| {
            let fits = |b: &&Bridge| has(b.from) && b.makes.contains(&class);
            self.bridges.iter().find(fits)
        };
        match class {
            Some(class) if !has(class) => {
                let Some(bridge) = made_from(class) else {
                    // Without any interface, a newer Auris would not help.
                    return Err(match provides.is_empty() || known().next().is_some() {
                        true => Missing::Class,
                        false => Missing::NothingKnown,
                    });
                };
                let mut traits: Vec<_> = known().filter(|_| bridge.keeps).collect();
                traits.extend(bridge.makes.iter().filter_map(|m| self.trait_of(m)));
                Ok(Given {
                    traits,
                    with: Some(bridge.with),
                })
            }
            // Also if the driver has it: without its trait, the program could not use it.
            Some(class) if self.trait_of(class).is_none() => Err(Missing::NothingKnown),
            _ if known().next().is_none() => Err(Missing::NothingKnown),
            _ => Ok(Given {
                traits: known().collect(),
                with: None,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wrong name would only show in a project that uses it.
    #[test]
    fn every_bridge_leads_from_and_to_something_known() {
        for bridge in CLASSES.bridges {
            for name in bridge.makes.iter().chain([&bridge.from]) {
                assert!(CLASSES.trait_of(name).is_some(), "{name}");
            }
        }
    }

    #[test]
    fn a_strip_is_a_strip_or_one_light_and_never_both() {
        let strip = &["light.strip.v1".to_owned()][..];
        let as_strip = CLASSES.give(strip, None).unwrap();
        assert_eq!((as_strip.traits.len(), as_strip.with), (1, None));
        assert_eq!(CLASSES.give(strip, Some("light.strip.v1")), Ok(as_strip));
        let as_one = CLASSES.give(strip, Some("light.color.v1")).unwrap();
        assert_eq!(
            as_one.traits,
            ["light::v1::Light", "light::v1::Dim", "light::v1::Color"]
        );
        assert!(as_one.with.is_some());
        assert_eq!(
            CLASSES.give(strip, Some("light.bank.v1")),
            Err(Missing::Class)
        );
        let bank = &["light.bank.v1".to_owned()][..];
        assert_eq!(
            CLASSES.give(bank, Some("light.color.v1")),
            Err(Missing::Class)
        );
    }

    #[test]
    fn what_auris_does_not_know_is_left_out() {
        let has = ["light.laser.v1", "light.v1"].map(str::to_owned);
        let given = CLASSES.give(&has, None).unwrap();
        assert_eq!(given.traits, ["light::v1::Light"]);
        assert_eq!(
            CLASSES.give(&has, Some("light.laser.v1")),
            Err(Missing::NothingKnown)
        );
        assert_eq!(CLASSES.give(&has[..1], None), Err(Missing::NothingKnown));
        let class = Some("light.v1");
        assert_eq!(CLASSES.give(&has[..1], class), Err(Missing::NothingKnown));
    }
}
