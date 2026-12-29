//! The examples of `drivers/serial-lines.md`.

#[rustfmt::skip]
use auris::{Deadline, Duration, ThreadCx, println, wiring::{Uart, UartError}};
#[rustfmt::skip]
use auris::embedded_io::{Read, ReadExactError, Write};

pub fn ask(cx: &ThreadCx, line: &mut Uart) -> Result<(), UartError> {
    let deadline = Deadline::at(cx.now() + Duration::from_millis(500));
    line.write(cx, b"VERSION\r\n", deadline)?;
    let mut answer = [0; 64];
    let count = line.read(cx, &mut answer, deadline)?;
    println!("{:?}", &answer[..count]);
    Ok(())
}

pub fn first_four(cx: &ThreadCx, line: &mut Uart) -> Result<[u8; 4], ReadExactError<UartError>> {
    let mut line = line.in_thread(cx, Duration::from_millis(200));
    line.write_all(b"VERSION\r\n")?;
    let mut first = [0; 4];
    line.read_exact(&mut first)?;
    Ok(first)
}
