//! What a program with a shell has in its image, so that no release can have an open one by accident.

#[repr(C)]
pub struct Mark {
    mark: [u8; 12],
    /// 1 is a shell that is open to whoever has the cable. There is no other kind yet.
    kind: u8,
}

const MARK: [u8; 12] = *b"\x01AurisShell\x01";

pub static OPEN: Mark = Mark {
    mark: MARK,
    kind: 1,
};

/// Whether the program in this image has a shell, of whatever kind.
///
/// Turning on the feature is not enough for that. A program that never starts its shell does not hold
/// the code of it, nor the mark.
pub fn is_in_image(image: &[u8]) -> bool {
    image.windows(MARK.len()).any(|bytes| bytes == MARK)
}
