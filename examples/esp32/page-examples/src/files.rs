//! The examples of `sdk/storage.md` that are not in `examples/esp32/files`.

use auris::ThreadCx;

use crate::storage::{self, Error, Files};

pub fn again(cx: &ThreadCx) -> Result<Files, Error> {
    let data = storage::volume!("data").format(cx)?;
    Ok(data)
}

pub fn without_files(cx: &ThreadCx, data: [u8; 4], mut buf: [u8; 4]) -> Result<[u8; 4], Error> {
    let volume = storage::volume!("data");
    volume.erase(cx, 0, 4096)?;
    volume.write(cx, 0, &data)?;
    volume.read(cx, 0, &mut buf)?;
    Ok(buf)
}
