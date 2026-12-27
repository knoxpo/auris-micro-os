//! The profiles: budgets for the whole flash.

#[derive(Debug)]
pub struct Profile {
    pub id: &'static str,
    /// Planned budget, to show.
    pub flash: &'static str,
    /// The smallest flash that it fits.
    pub flash_kib: u32,
    pub works: bool,
}

const fn planned(id: &'static str, flash: &'static str, flash_kib: u32) -> Profile {
    Profile {
        id,
        flash,
        flash_kib,
        works: false,
    }
}

pub static PROFILES: [Profile; 5] = [
    planned("nano", "32-256 KiB", 32),
    planned("lite", "512 KiB-1 MiB", 512),
    Profile {
        works: true,
        ..planned("micro", "2 MiB", 2 * 1024)
    },
    planned("micro-plus", "4-16 MiB", 4 * 1024),
    planned("edge", "32 MiB or more", 32 * 1024),
];

/// Finds a profile that works, or says why not.
pub fn profile(id: &str) -> Result<&'static Profile, String> {
    match PROFILES.iter().find(|p| p.id == id) {
        Some(p) if p.works => Ok(p),
        Some(_) => Err(format!(
            "the profile {id} is planned and does not work yet. Use micro"
        )),
        None => {
            let ids: Vec<_> = PROFILES.iter().map(|p| p.id).collect();
            Err(format!(
                "there is no profile {id}. The profiles are {}. Only micro works so far",
                ids.join(", ")
            ))
        }
    }
}
