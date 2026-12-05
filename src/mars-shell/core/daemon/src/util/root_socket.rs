use std::io;
use std::io::ErrorKind;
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

impl RootFailure {
    #[must_use]
    pub(crate) fn is_not_set_up(&self) -> bool {
        let RootFailure::Io(error) = self else {
            return false;
        };
        matches!(
            error.kind(),
            ErrorKind::NotFound | ErrorKind::ConnectionRefused | ErrorKind::PermissionDenied
        )
    }
}

pub(crate) fn asked(socket: &Path, request: &str, within: Duration) -> Result<(), RootFailure> {
    match answered(socket, request, within)?.as_str() {
        DONE => Ok(()),
        refusal => Err(RootFailure::Refused(refusal.to_owned())),
    }
}

pub(crate) fn told(socket: &Path, request: &str, within: Duration) -> Result<String, RootFailure> {
    let answer = answered(socket, request, within)?;
    if answer == DONE {
        return Err(RootFailure::Unanswered);
    }
    match answer.split_once(' ') {
        Some((DONE, told)) => Ok(told.to_owned()),
        _ => Err(RootFailure::Refused(answer)),
    }
}

fn answered(socket: &Path, request: &str, within: Duration) -> Result<String, RootFailure> {
    let mut root = UnixStream::connect(socket)?;
    let answer = exchanged(&mut root, request, within).map_err(cut_off_is_unanswered)?;
    match answer.trim() {
        "" => Err(RootFailure::Unanswered),
        answer => Ok(answer.to_owned()),
    }
}

fn exchanged(root: &mut UnixStream, request: &str, within: Duration) -> io::Result<String> {
    root.set_read_timeout(Some(within))?;
    root.set_write_timeout(Some(within))?;
    writeln!(root, "{request}")?;
    root.shutdown(Shutdown::Write)?;
    let mut answer = String::new();
    root.read_to_string(&mut answer)?;
    Ok(answer)
}

fn cut_off_is_unanswered(error: io::Error) -> RootFailure {
    match error.kind() {
        ErrorKind::ConnectionReset | ErrorKind::BrokenPipe => RootFailure::Unanswered,
        _ => RootFailure::Io(error),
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

    fn root_answering<T>(
        case: &str,
        answer: &'static str,
        ask: impl FnOnce(&Path) -> T,
    ) -> (String, T) {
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
        let asked = ask(&socket);
        fs::remove_file(&socket).unwrap();
        (heard.join().unwrap(), asked)
    }

    fn asked_and_told(case: &str, answer: &'static str) -> (String, Result<String, RootFailure>) {
        root_answering(case, answer, |socket| {
            told(socket, "/sys/firmware/acpi/platform_profile quiet", WITHIN)
        })
    }

    fn asked_only(case: &str, answer: &'static str) -> Result<(), RootFailure> {
        let (_, outcome) = root_answering(case, answer, |socket| asked(socket, "on", WITHIN));
        outcome
    }

    #[test]
    fn asked_takes_only_the_bare_ok() {
        assert!(asked_only("asked-ok", "ok\n").is_ok());
        assert!(matches!(
            asked_only("asked-told", "ok but not quite\n"),
            Err(RootFailure::Refused(reason)) if reason == "ok but not quite"
        ));
    }

    #[test]
    fn the_request_goes_on_one_line() {
        let (heard, told) = asked_and_told("ok", "ok {}\n");
        assert_eq!(heard, "/sys/firmware/acpi/platform_profile quiet\n");
        assert!(told.is_ok());
    }

    #[test]
    fn what_follows_ok_is_the_answer() {
        let (_, told) = asked_and_told("told", "ok {\"on\":true}\n");
        assert!(matches!(told, Ok(answer) if answer == "{\"on\":true}"));
    }

    #[test]
    fn a_bare_ok_tells_nothing_so_it_is_unanswered() {
        let (_, told) = asked_and_told("bare", "ok\n");
        assert!(matches!(told, Err(RootFailure::Unanswered)));
    }

    #[test]
    fn a_refusal_is_the_reason() {
        let (_, told) = asked_and_told("refused", "Invalid argument\n");
        assert!(matches!(told, Err(RootFailure::Refused(reason)) if reason == "Invalid argument"));
    }

    #[test]
    fn a_missing_or_dead_socket_is_not_set_up() {
        let socket = env::temp_dir().join(format!("mars-root-socket-{}-dead", process::id()));
        fs::remove_file(&socket).ok();
        let missing = told(&socket, "status", WITHIN).unwrap_err();
        assert!(missing.is_not_set_up());
        drop(UnixListener::bind(&socket).unwrap());
        let refused = told(&socket, "status", WITHIN).unwrap_err();
        fs::remove_file(&socket).unwrap();
        assert!(refused.is_not_set_up());
    }

    #[test]
    fn a_refusal_or_silence_is_no_reach_failure() {
        let (_, refused) = asked_and_told("reached", "Invalid argument\n");
        assert!(!refused.unwrap_err().is_not_set_up());
        let (_, silent) = asked_and_told("reached-silent", "");
        assert!(!silent.unwrap_err().is_not_set_up());
    }

    #[test]
    fn a_connection_cut_before_the_request_was_read_is_unanswered() {
        let socket = env::temp_dir().join(format!("mars-root-socket-{}-cut", process::id()));
        fs::remove_file(&socket).ok();
        let listener = UnixListener::bind(&socket).unwrap();
        let cut = thread::spawn(move || drop(listener.accept().unwrap()));
        let told = told(&socket, "status", WITHIN);
        cut.join().unwrap();
        fs::remove_file(&socket).unwrap();
        let failure = told.unwrap_err();
        assert!(matches!(failure, RootFailure::Unanswered));
        assert!(!failure.is_not_set_up());
    }

    #[test]
    fn silence_is_a_failure() {
        let (_, told) = asked_and_told("silent", "");
        assert!(matches!(told, Err(RootFailure::Unanswered)));
    }
}
