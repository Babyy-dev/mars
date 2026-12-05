use std::io;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

const SOCKET: &str = "mars-nightlight.sock";
const ANSWER_WAIT: Duration = Duration::from_millis(500);

pub(super) enum Told {
    Reload,
    Preview(u16),
    Switch(bool),
}

impl Told {
    fn line(&self) -> String {
        match self {
            Told::Reload => "reload\n".into(),
            Told::Preview(kelvin) => format!("preview {kelvin}\n"),
            Told::Switch(true) => "on\n".into(),
            Told::Switch(false) => "off\n".into(),
        }
    }
}

pub(super) fn tell(runtime: &Path, told: &Told) -> io::Result<()> {
    let mut stream = UnixStream::connect(runtime.join(SOCKET))?;
    stream.set_read_timeout(Some(ANSWER_WAIT))?;
    stream.set_write_timeout(Some(ANSWER_WAIT))?;
    stream.write_all(told.line().as_bytes())?;
    let mut answer = [0_u8; 16];
    let read = stream.read(&mut answer)?;
    if read == 0 {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "mars-nightlight closed without an answer",
        ));
    }
    Ok(())
}
