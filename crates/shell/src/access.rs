//! Who the shell of a program belongs to.

use crate::message::{MAX_NAME, PUBLIC_KEY_LEN, is_visible};

/// Those for updates.
type Others = [(u32, [u8; PUBLIC_KEY_LEN])];

/// Who the shell belongs to. [`Access::new`] makes it.
pub struct Access {
    product: &'static str,
    keys: &'static [(u32, &'static [u8; PUBLIC_KEY_LEN])],
}

impl Access {
    /// `product` has 1 to 32 visible ASCII characters, and the prompt shows it. `env!("CARGO_PKG_NAME")` is the
    /// name of the project. If that is longer, write a shorter one here.
    ///
    /// `keys` are the public keys of those who may use the shell of a release, each with the ID that it was made
    /// with. No two have the same ID. `auris ota key lamp-shell --id 2` makes one. It has to be another key than
    /// those for updates: one of `update::Product` does not open the shell.
    ///
    /// A development build is open and does not look at them, so the list may be empty there. A release with
    /// `release = "signed"` needs at least one.
    ///
    /// ```ignore
    /// const ACCESS: Access = Access::new(
    ///     env!("CARGO_PKG_NAME"),
    ///     &[(2, include_bytes!("../lamp-shell.pub"))],
    /// );
    /// ```
    ///
    /// In a `const`, a wrong name or an ID that comes twice does not compile:
    ///
    /// ```compile_fail,E0080
    /// use auris_shell::Access;
    ///
    /// const ACCESS: Access = Access::new("a name that has more than 32 characters", &[]);
    /// ```
    ///
    /// # Panics
    /// The same, if the compiler does not work it out.
    pub const fn new(
        product: &'static str,
        keys: &'static [(u32, &'static [u8; PUBLIC_KEY_LEN])],
    ) -> Self {
        assert!(
            is_name(product),
            "the product of a shell has 1 to 32 visible ASCII characters. Write a shorter name here"
        );
        let mut at = 0;
        while at < keys.len() {
            let mut other = 0;
            while other < at {
                assert!(
                    keys[at].0 != keys[other].0,
                    "two keys of a shell have the same ID. `auris ota key <name> --id <N>` makes one with another"
                );
                other += 1;
            }
            at += 1;
        }
        Self { product, keys }
    }

    #[doc(hidden)]
    #[inline(always)]
    pub const fn product(&self) -> &'static str {
        self.product
    }

    #[doc(hidden)]
    #[inline(always)]
    pub const fn has_keys(&self) -> bool {
        !self.keys.is_empty()
    }

    /// The key with this ID, unless it is also one of `others`, which are those for updates.
    #[doc(hidden)]
    pub fn key(&self, id: u32, others: &Others) -> Option<&'static [u8; PUBLIC_KEY_LEN]> {
        let (_, key) = self.keys.iter().find(|(known, _)| *known == id)?;
        others.iter().all(|(_, other)| other != *key).then_some(key)
    }

    /// Whether there are keys, and none of them opens the shell, because all are for updates.
    #[doc(hidden)]
    pub fn has_only(&self, others: &Others) -> bool {
        self.has_keys()
            && self
                .keys
                .iter()
                .all(|(id, _)| self.key(*id, others).is_none())
    }
}

/// Whether a shell can have this name.
pub const fn is_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    let mut good = !bytes.is_empty() && bytes.len() <= MAX_NAME;
    let mut at = 0;
    while at < bytes.len() {
        good &= is_visible(bytes[at]);
        at += 1;
    }
    good
}
