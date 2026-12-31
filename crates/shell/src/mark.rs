//! What a program with a shell has in its image, so that no release can have an open one by accident.

#[repr(C)]
struct Mark {
    mark: [u8; 12],
    kind: u8,
}

const MARK: [u8; 12] = *b"\x01AurisShell\x01";

static OPEN: Mark = Mark {
    mark: MARK,
    kind: 1,
};
static SIGNED: Mark = Mark {
    mark: MARK,
    kind: 2,
};
static WITHOUT_KEY: Mark = Mark {
    mark: MARK,
    kind: 3,
};

/// What kind of shell a program has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Open to whoever has the cable. So is every kind that this version of the package does not know.
    Open,
    /// It asks for a signature, but its list of keys is empty, so nobody can use it.
    WithoutKey,
    /// It asks for a signature.
    Signed,
}

/// Whoever starts a shell calls this, and has the mark in the program then.
#[inline(always)]
pub(crate) fn leave(kind: Kind) {
    core::hint::black_box(match kind {
        Kind::Open => &OPEN,
        Kind::WithoutKey => &WITHOUT_KEY,
        Kind::Signed => &SIGNED,
    });
}

/// Leaves a mark in the program that says that its shell has no key. The compiler has to see that the list
/// of keys is not empty, or it keeps the call and the mark. So this can only refuse too much.
#[doc(hidden)]
#[inline(always)]
pub fn leave_without_key() {
    leave(Kind::WithoutKey);
}

/// The kind of shell that the program in this image has. If there are marks of several kinds, the most
/// open one counts.
///
/// Turning on the feature is not enough for a mark. A program that never starts its shell does not hold
/// the code of it, nor the mark.
pub fn kind_in_image(image: &[u8]) -> Option<Kind> {
    let mut found = None;
    for (at, bytes) in image.windows(MARK.len()).enumerate() {
        if bytes != MARK {
            continue;
        }
        found = match (image.get(at + MARK.len()), found) {
            (Some(2), None | Some(Kind::Signed)) => Some(Kind::Signed),
            (Some(2 | 3), found) if found != Some(Kind::Open) => Some(Kind::WithoutKey),
            _ => Some(Kind::Open),
        };
    }
    found
}
