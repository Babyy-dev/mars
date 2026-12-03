use std::io;
use std::io::Read;
use std::io::Write;
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use thiserror::Error;

pub(super) const SOCKET: &str = "run/mars/power.sock";
const ANSWER_WITHIN: Duration = Duration::from_secs(5);
const WRITTEN: &str = "ok";

#[derive(Debug, Error)]
pub(super) enum WriteFailure {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("{0}")]
    Refused(String),
    #[error("the root side gave no answer")]
    Unanswered,
}

pub(super) fn write(socket: &Path, file: &Path, value: &str) -> Result<(), WriteFailure> {
    let mut root = UnixStream::connect(socket)?;
    root.set_read_timeout(Some(ANSWER_WITHIN))?;
    root.set_write_timeout(Some(ANSWER_WITHIN))?;
    writeln!(root, "{} {value}", file.display())?;
    root.shutdown(Shutdown::Write)?;
    let mut answer = String::new();
    root.read_to_string(&mut answer)?;
    match answer.trim() {
        WRITTEN => Ok(()),
        "" => Err(WriteFailure::Unanswered),
        refusal => Err(WriteFailure::Refused(refusal.to_owned())),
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

    fn asked_and_told(case: &str, answer: &'static str) -> (String, Result<(), WriteFailure>) {
        let socket = env::temp_dir().join(format!("mars-power-root-{}-{case}", process::id()));
        fs::remove_file(&socket).ok();
        let listener = UnixListener::bind(&socket).unwrap();
        let asked = thread::spawn(move || {
            let (mut caller, _) = listener.accept().unwrap();
            let mut request = String::new();
            BufReader::new(&caller).read_line(&mut request).unwrap();
            caller.write_all(answer.as_bytes()).unwrap();
            request
        });
        let told = write(
            &socket,
            Path::new("/sys/firmware/acpi/platform_profile"),
            "quiet",
        );
        fs::remove_file(&socket).unwrap();
        (asked.join().unwrap(), told)
    }

    #[test]
    fn asks_for_the_file_and_value_on_one_line() {
        let (asked, told) = asked_and_told("ok", "ok\n");
        assert_eq!(asked, "/sys/firmware/acpi/platform_profile quiet\n");
        assert!(told.is_ok());
    }

    #[test]
    fn a_refusal_is_the_reason() {
        let (_, told) = asked_and_told("refused", "Invalid argument\n");
        assert!(matches!(told, Err(WriteFailure::Refused(reason)) if reason == "Invalid argument"));
    }

    #[test]
    fn silence_is_a_failure() {
        let (_, told) = asked_and_told("silent", "");
        assert!(matches!(told, Err(WriteFailure::Unanswered)));
    }
}
