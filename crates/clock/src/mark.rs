//! What a program that takes the time from the cable has in its image. That way in is open to whoever has the
//! cable, so `auris ota sign` refuses it, as it refuses an open shell.

const MARK: [u8; 12] = *b"\x01AurisClock\x01";

/// Whoever reads the cable for the clock has to use this, so that it stays in the program.
pub static OPEN: [u8; 12] = MARK;

/// Whether the program in this image takes the time from the cable. The feature alone does not do that.
pub fn is_in_image(image: &[u8]) -> bool {
    image.windows(MARK.len()).any(|bytes| bytes == MARK)
}
