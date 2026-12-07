use std::env;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader, Lines};
use tokio::net::UnixStream;
use tokio::process::{Child, Command};

const HELPER_SEAM: &str = "MARS_POLKIT_HELPER";
const HELPER_SOCKET: &str = "/run/polkit/agent-helper.socket";
const SETUID_HELPER: &str = "/usr/lib/polkit-1/polkit-agent-helper-1";

#[derive(Clone, Debug)]
pub(super) enum HelperPlace {
    Program(PathBuf),
    Socket(PathBuf),
}

impl HelperPlace {
    pub(super) fn stand_in() -> Option<HelperPlace> {
        env::var_os(HELPER_SEAM)
            .filter(|path| !path.is_empty())
            .map(|path| HelperPlace::Program(PathBuf::from(path)))
    }

    pub(super) fn system() -> HelperPlace {
        if Path::new(HELPER_SOCKET).exists() {
            HelperPlace::Socket(PathBuf::from(HELPER_SOCKET))
        } else {
            HelperPlace::Program(PathBuf::from(SETUID_HELPER))
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum HelperSaid {
    Asks { text: String, echo: bool },
    Info(String),
    Error(String),
    Gained,
    NotGained,
}

type Reader = Box<dyn AsyncRead + Send + Unpin>;
type Writer = Box<dyn AsyncWrite + Send + Unpin>;

pub(super) struct Conversation {
    lines: Lines<BufReader<Reader>>,
    answers: Writer,
    helper_process: Option<Child>,
}

pub(super) struct Abandoned {
    lines: Lines<BufReader<Reader>>,
    #[expect(
        dead_code,
        reason = "held only so that dropping it kills a spawned helper still running"
    )]
    helper_process: Option<Child>,
}

impl Abandoned {
    pub(super) async fn ended(&mut self) {
        while let Ok(Some(_)) = self.lines.next_line().await {}
    }
}

impl Conversation {
    pub(super) async fn open(
        place: &HelperPlace,
        user: &str,
        cookie: &str,
    ) -> io::Result<Conversation> {
        let mut conversation = match place {
            HelperPlace::Socket(path) => {
                let (read, write) = UnixStream::connect(path).await?.into_split();
                let mut conversation = Conversation::over(Box::new(read), Box::new(write), None);
                conversation.send_line(user).await?;
                conversation
            }
            HelperPlace::Program(path) => {
                let mut child = Command::new(path)
                    .arg(user)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .kill_on_drop(true)
                    .spawn()?;
                let stdin = child.stdin.take().expect("stdin is piped");
                let stdout = child.stdout.take().expect("stdout is piped");
                Conversation::over(Box::new(stdout), Box::new(stdin), Some(child))
            }
        };
        conversation.send_line(cookie).await?;
        Ok(conversation)
    }

    fn over(read: Reader, answers: Writer, helper_process: Option<Child>) -> Conversation {
        Conversation {
            lines: BufReader::new(read).lines(),
            answers,
            helper_process,
        }
    }

    #[must_use]
    pub(super) fn abandon(self) -> Abandoned {
        Abandoned {
            lines: self.lines,
            helper_process: self.helper_process,
        }
    }

    pub(super) async fn answer(&mut self, text: &str) -> io::Result<()> {
        self.send_line(text).await
    }

    async fn send_line(&mut self, text: &str) -> io::Result<()> {
        self.answers
            .write_all(format!("{text}\n").as_bytes())
            .await?;
        self.answers.flush().await
    }

    pub(super) async fn next_said(&mut self) -> HelperSaid {
        match self.lines.next_line().await {
            Ok(Some(line)) => said(&line),
            Ok(None) => HelperSaid::NotGained,
            Err(error) => {
                log::warn!("polkit: reading the helper: {error}");
                HelperSaid::NotGained
            }
        }
    }
}

fn said(line: &str) -> HelperSaid {
    let line = unescape(line);
    let text_after = |prefix: &str| line.strip_prefix(prefix).map(String::from);
    if let Some(text) = text_after("PAM_PROMPT_ECHO_OFF ") {
        return HelperSaid::Asks { text, echo: false };
    }
    if let Some(text) = text_after("PAM_PROMPT_ECHO_ON ") {
        return HelperSaid::Asks { text, echo: true };
    }
    if let Some(text) = text_after("PAM_ERROR_MSG ") {
        return HelperSaid::Error(text);
    }
    if let Some(text) = text_after("PAM_TEXT_INFO ") {
        return HelperSaid::Info(text);
    }
    if line.starts_with("SUCCESS") {
        return HelperSaid::Gained;
    }
    if !line.starts_with("FAILURE") {
        log::warn!("polkit: the helper said something unknown: {line:?}");
    }
    HelperSaid::NotGained
}

fn unescape(escaped: &str) -> String {
    let mut bytes = Vec::with_capacity(escaped.len());
    let mut rest = escaped.as_bytes();
    while let Some((&byte, after)) = rest.split_first() {
        rest = after;
        if byte != b'\\' {
            bytes.push(byte);
            continue;
        }
        let Some((&escaped_byte, after)) = rest.split_first() else {
            break;
        };
        rest = after;
        let octal_digits = escaped_byte.is_ascii_digit() && escaped_byte < b'8';
        if octal_digits {
            let (value, after) = octal(escaped_byte, rest);
            bytes.push(value);
            rest = after;
            continue;
        }
        bytes.push(match escaped_byte {
            b'b' => 0x08,
            b'f' => 0x0c,
            b'n' => b'\n',
            b'r' => b'\r',
            b't' => b'\t',
            b'v' => 0x0b,
            other => other,
        });
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn octal(first: u8, rest: &[u8]) -> (u8, &[u8]) {
    const MOST_DIGITS: usize = 3;
    let mut value = u32::from(first - b'0');
    let mut taken = 0;
    for &digit in rest.iter().take(MOST_DIGITS - 1) {
        if !(b'0'..b'8').contains(&digit) {
            break;
        }
        value = value * 8 + u32::from(digit - b'0');
        taken += 1;
    }
    (
        u8::try_from(value & 0xff).unwrap_or_default(),
        &rest[taken..],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompts_come_without_their_prefix() {
        assert_eq!(
            said("PAM_PROMPT_ECHO_OFF Password: "),
            HelperSaid::Asks {
                text: "Password: ".into(),
                echo: false
            }
        );
        assert_eq!(
            said("PAM_PROMPT_ECHO_ON Login:"),
            HelperSaid::Asks {
                text: "Login:".into(),
                echo: true
            }
        );
    }

    #[test]
    fn escaped_texts_read_as_pam_wrote_them() {
        assert_eq!(
            said(r#"PAM_TEXT_INFO Place your finger\n\342\200\246 \"now\""#),
            HelperSaid::Info("Place your finger\n\u{2026} \"now\"".into())
        );
        assert_eq!(
            said(r"PAM_ERROR_MSG a\\b\tc"),
            HelperSaid::Error("a\\b\tc".into())
        );
    }

    #[test]
    fn only_success_gains() {
        assert_eq!(said("SUCCESS"), HelperSaid::Gained);
        assert_eq!(said("FAILURE"), HelperSaid::NotGained);
        assert_eq!(said("SOMETHING ELSE"), HelperSaid::NotGained);
    }
}
