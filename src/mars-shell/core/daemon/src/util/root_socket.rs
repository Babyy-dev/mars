use std::io;
use std::io::Read;
use std::io::Write;
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use thiserror::Error;

const DONE: &str = "ok";

#[derive(Debug, Error)]
pub(crate) enum RootFailure {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("{0}")]
    Refused(String),
    #[error("the root side gave no answer")]
    Unanswered,
}

pub(crate) fn asked(socket: &Path, request: &str, within: Duration) -> Result<(), RootFailure> {
    let mut root = UnixStream::connect(socket)?;
    root.set_read_timeout(Some(within))?;
    root.set_write_timeout(Some(within))?;
    writeln!(root, "{request}")?;
    root.shutdown(Shutdown::Write)?;
    let mut answer = String::new();
    root.read_to_string(&mut answer)?;
    match answer.trim() {
        DONE => Ok(()),
        "" => Err(RootFailure::Unanswered),
        refusal => Err(RootFailure::Refused(refusal.to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::fs;
    use std::io::BufRead;
    use std::io::BufReader;
    use std::os::unix::net::UnixListener;
    use std::process;
    use std::thread;

    use super::*;

    const WITHIN: Duration = Duration::from_secs(5);

    fn asked_and_told(case: &str, answer: &'static str) -> (String, Result<(), RootFailure>) {
        let socket = env::temp_dir().join(format!("mars-root-socket-{}-{case}", process::id()));
        fs::remove_file(&socket).ok();
        let listener = UnixListener::bind(&socket).unwrap();
        let heard = thread::spawn(move || {
            let (mut caller, _) = listener.accept().unwrap();
            let mut request = String::new();
            BufReader::new(&caller).read_line(&mut request).unwrap();
            caller.write_all(answer.as_bytes()).unwrap();
            request
        });
        let told = asked(&socket, "/sys/firmware/acpi/platform_profile quiet", WITHIN);
        fs::remove_file(&socket).unwrap();
        (heard.join().unwrap(), told)
    }

    #[test]
    fn the_request_goes_on_one_line() {
        let (heard, told) = asked_and_told("ok", "ok\n");
        assert_eq!(heard, "/sys/firmware/acpi/platform_profile quiet\n");
        assert!(told.is_ok());
    }

    #[test]
    fn a_refusal_is_the_reason() {
        let (_, told) = asked_and_told("refused", "Invalid argument\n");
        assert!(matches!(told, Err(RootFailure::Refused(reason)) if reason == "Invalid argument"));
    }

    #[test]
    fn silence_is_a_failure() {
        let (_, told) = asked_and_told("silent", "");
        assert!(matches!(told, Err(RootFailure::Unanswered)));
    }
}
