use std::io;
use std::io::Error as IoError;
use std::os::fd::OwnedFd;
use std::process::{ExitStatus, Stdio};
use std::time::Duration;

use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::unix::pipe::Receiver;
use tokio::process::{Child, ChildStdin, Command};
use tokio::time;

use super::secret::Secret;

const PASSWD: &str = "passwd";
const LOCALE: &str = "LC_ALL";
const PLAIN_LOCALE: &str = "C";
const ANSWER_WITHIN: Duration = Duration::from_secs(20);
const REST_WITHIN: Duration = Duration::from_millis(200);
const READ_BYTES: usize = 512;
const PROMPT_END: char = ':';
const LINE_END: u8 = b'\n';
const PASSWD_PREFIX: &str = "passwd: ";
const UNCHANGED_NOTE: &str = "password unchanged";
const PAM_AUTH_FAILURES: [&str; 2] = [
    "Authentication failure",
    "Authentication token manipulation error",
];

#[derive(Debug, Error)]
pub(super) enum PasswordError {
    #[error("passwd didn't start: {0}")]
    NotStarted(IoError),
    #[error("The current password is wrong")]
    WrongCurrent,
    #[error("{0}")]
    Refused(String),
    #[error("passwd stopped answering")]
    Stalled,
    #[error("talking to passwd failed: {0}")]
    Talk(#[from] IoError),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Prompt {
    Current,
    New,
    Again,
}

impl Prompt {
    fn of(asked: &str) -> Option<Prompt> {
        let asked = asked.trim_end();
        if !asked.ends_with(PROMPT_END) {
            return None;
        }
        let asked = asked.to_ascii_lowercase();
        if asked.contains("current") {
            Some(Prompt::Current)
        } else if asked.contains("retype") || asked.contains("again") {
            Some(Prompt::Again)
        } else if asked.contains("new") {
            Some(Prompt::New)
        } else {
            None
        }
    }
}

pub(super) struct NewPassword<'a> {
    pub current: &'a Secret,
    pub new: &'a Secret,
}

pub(super) async fn change(passwords: &NewPassword<'_>) -> Result<(), PasswordError> {
    let (mut child, said) = started().map_err(PasswordError::NotStarted)?;
    let mut talk = Talk {
        stdin: child.stdin.take().expect("passwd's stdin was piped"),
        said,
        tail: String::new(),
        notes: Vec::new(),
        answered: Vec::new(),
    };
    loop {
        tokio::select! {
            status = child.wait() => {
                let status = status?;
                talk.hear_the_rest().await;
                return talk.verdict(status);
            }
            heard = talk.heard_more() => {
                if !heard? {
                    break;
                }
                talk.answer_prompt(passwords).await?;
            }
        }
    }
    let status = ended(&mut child).await?;
    talk.verdict(status)
}

fn started() -> io::Result<(Child, Receiver)> {
    let (reader, writer) = io::pipe()?;
    let child = Command::new(PASSWD)
        .env(LOCALE, PLAIN_LOCALE)
        .stdin(Stdio::piped())
        .stdout(Stdio::from(writer.try_clone()?))
        .stderr(Stdio::from(writer))
        .kill_on_drop(true)
        .spawn()?;
    let said = Receiver::from_owned_fd(OwnedFd::from(reader))?;
    Ok((child, said))
}

async fn ended(child: &mut Child) -> Result<ExitStatus, PasswordError> {
    time::timeout(ANSWER_WITHIN, child.wait())
        .await
        .map_err(|_| PasswordError::Stalled)?
        .map_err(PasswordError::Talk)
}

struct Talk {
    stdin: ChildStdin,
    said: Receiver,
    tail: String,
    notes: Vec<String>,
    answered: Vec<Prompt>,
}

impl Talk {
    async fn heard_more(&mut self) -> Result<bool, PasswordError> {
        let mut chunk = [0_u8; READ_BYTES];
        let read = time::timeout(ANSWER_WITHIN, self.said.read(&mut chunk))
            .await
            .map_err(|_| PasswordError::Stalled)??;
        if read == 0 {
            return Ok(false);
        }
        self.tail.push_str(&String::from_utf8_lossy(&chunk[..read]));
        while let Some(end) = self.tail.find(char::from(LINE_END)) {
            let line: String = self.tail.drain(..=end).collect();
            let line = line.trim();
            if !line.is_empty() {
                self.notes.push(line.to_string());
            }
        }
        Ok(true)
    }

    async fn hear_the_rest(&mut self) {
        while let Ok(Ok(true)) = time::timeout(REST_WITHIN, self.heard_more()).await {}
    }

    async fn answer_prompt(&mut self, passwords: &NewPassword<'_>) -> Result<(), PasswordError> {
        let Some(prompt) = Prompt::of(&self.tail) else {
            return Ok(());
        };
        if self.answered.contains(&prompt) {
            return Err(PasswordError::Refused(self.last_note()));
        }
        let answer = match prompt {
            Prompt::Current => passwords.current,
            Prompt::New | Prompt::Again => passwords.new,
        };
        let line = answer.ended_by(LINE_END);
        self.stdin.write_all(line.as_bytes()).await?;
        self.stdin.flush().await?;
        self.answered.push(prompt);
        self.tail.clear();
        Ok(())
    }

    fn verdict(&self, status: ExitStatus) -> Result<(), PasswordError> {
        if status.success() {
            return Ok(());
        }
        let note = self.last_note();
        if self.answered.last() == Some(&Prompt::Current) && is_auth_failure(&note) {
            return Err(PasswordError::WrongCurrent);
        }
        Err(PasswordError::Refused(note))
    }

    fn last_note(&self) -> String {
        let note = self
            .notes
            .iter()
            .rev()
            .map(String::as_str)
            .map(|note| note.strip_prefix(PASSWD_PREFIX).unwrap_or(note))
            .find(|note| *note != UNCHANGED_NOTE)
            .unwrap_or("passwd refused the change");
        note.to_string()
    }
}

fn is_auth_failure(note: &str) -> bool {
    PAM_AUTH_FAILURES.contains(&note)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompts_are_told_apart_by_their_words() {
        assert_eq!(Prompt::of("Current password: "), Some(Prompt::Current));
        assert_eq!(Prompt::of("New password: "), Some(Prompt::New));
        assert_eq!(Prompt::of("Retype new password: "), Some(Prompt::Again));
        assert_eq!(Prompt::of("Changing password for alice."), None);
        assert_eq!(Prompt::of("BAD PASSWORD: it is too short"), None);
    }

    #[test]
    fn only_pam_auth_failures_mean_a_wrong_current_password() {
        assert!(is_auth_failure("Authentication token manipulation error"));
        assert!(is_auth_failure("Authentication failure"));
        assert!(!is_auth_failure("Authentication token lock busy"));
        assert!(!is_auth_failure(
            "Have exhausted maximum number of retries for service"
        ));
    }
}
