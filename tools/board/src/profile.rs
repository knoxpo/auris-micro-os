//! The profiles: budgets for the whole flash.

#[derive(Debug)]
pub struct Profile {
    pub id: &'static str,
    /// Budget, to show. For Nano, smaller ones are planned too, for chips that run programs straight
    /// from flash.
    pub flash: &'static str,
    /// What it works with, the largest first. Nothing for a profile that is only planned.
    pub sizes: &'static [FlashSize],
}

/// How much flash a project of this profile uses.
#[derive(Debug, PartialEq, Eq)]
pub struct FlashSize {
    /// As in the settings, such as 1MB.
    pub id: &'static str,
    pub kib: u32,
    /// The name of the flash layout. A layout belongs to one size.
    pub layout: &'static str,
    /// Flash for volumes, behind the profile. Only on chips that have so much more.
    pub volumes_kib: u32,
}

const fn size(id: &'static str, kib: u32, layout: &'static str) -> FlashSize {
    FlashSize {
        id,
        kib,
        layout,
        volumes_kib: 0,
    }
}

const fn planned(id: &'static str, flash: &'static str) -> Profile {
    Profile {
        id,
        flash,
        sizes: &[],
    }
}

pub static PROFILES: [Profile; 5] = [
    Profile {
        id: "nano",
        flash: "256 KiB",
        sizes: &[size("256KB", 256, "nano")],
    },
    Profile {
        id: "lite",
        flash: "512 KiB-1 MiB",
        sizes: &[
            size("1MB", 1024, "lite-1m"),
            size("512KB", 512, "lite-512k"),
        ],
    },
    Profile {
        id: "micro",
        flash: "2 MiB",
        sizes: &[FlashSize {
            volumes_kib: 2 * 1024,
            ..size("2MB", 2 * 1024, "micro")
        }],
    },
    planned("micro-plus", "4-16 MiB"),
    planned("edge", "32 MiB or more"),
];

impl Profile {
    pub fn works(&self) -> bool {
        !self.sizes.is_empty()
    }

    /// The size that the settings name. They can leave it out if there is only one.
    pub fn size(&self, given: Option<&str>) -> Result<&'static FlashSize, String> {
        let ids: Vec<_> = self.sizes.iter().map(|s| s.id).collect();
        match (given, self.sizes) {
            (Some(given), sizes) => sizes.iter().find(|s| s.id == given).ok_or_else(|| {
                format!(
                    "the profile {} takes {} of flash, not {given}",
                    self.id,
                    ids.join(" or ")
                )
            }),
            (None, [only]) => Ok(only),
            (None, _) => Err(format!(
                "the profile {} needs a flash_size, which is {}",
                self.id,
                ids.join(" or ")
            )),
        }
    }

    /// For people: the profile, and its size if that is a choice.
    pub fn with_size(&self, size: &FlashSize) -> String {
        match self.sizes {
            [_] => self.id.into(),
            _ => format!("{} with {} of flash", self.id, size.id),
        }
    }
}

/// Such as `nano, lite or micro`.
fn list(ids: &[&str], last: &str) -> String {
    match ids {
        [first @ .., end] if !first.is_empty() => format!("{} {last} {end}", first.join(", ")),
        _ => ids.concat(),
    }
}

/// Finds a profile that works, or says why not.
pub fn profile(id: &str) -> Result<&'static Profile, String> {
    let ids = |works: bool| -> Vec<_> {
        let profiles = PROFILES.iter().filter(|p| !works || p.works());
        profiles.map(|p| p.id).collect()
    };
    match PROFILES.iter().find(|p| p.id == id) {
        Some(p) if p.works() => Ok(p),
        Some(_) => Err(format!(
            "the profile {id} is planned and does not work yet. Use {}",
            list(&ids(true), "or")
        )),
        None => Err(format!(
            "there is no profile {id}. The profiles are {}. Only {} work so far",
            ids(false).join(", "),
            list(&ids(true), "and")
        )),
    }
}
