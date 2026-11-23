use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::Path;
use std::process::{Output, Stdio};
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

use super::row::{Can, Kind, Row};
use crate::mailbox::CmdError;
use crate::modules::files::places::{self, DeviceKind};

const SCHEMES: &[&str] = &["smb", "sftp", "ftp", "dav", "davs", "nfs", "afp"];
const CONNECT_LIMIT: Duration = Duration::from_secs(20);
const DISCONNECT_LIMIT: Duration = Duration::from_secs(10);
const LIST_LIMIT: Duration = Duration::from_secs(2);
const NEEDS_LOGIN: &str = "needs_login";
const STALLED: &str = "stalled";
const TIMEOUT: &str = "timeout";
const FAILED: &str = "failed";
const GIO: &str = "gio";
const PROMPT_END: &str = ": ";
const READ_CHUNK: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Prompt {
    User,
    Domain,
    Password,
}

impl Prompt {
    fn asked_in(output: &str) -> Option<Prompt> {
        let last_line = output.rsplit('\n').next()?;
        if !last_line.ends_with(PROMPT_END) {
            return None;
        }
        match last_line.split([' ', ':']).next()? {
            "User" => Some(Prompt::User),
            "Domain" => Some(Prompt::Domain),
            "Password" => Some(Prompt::Password),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Prompt::User => "user",
            Prompt::Domain => "domain",
            Prompt::Password => "password",
        }
    }
}

#[derive(Deserialize)]
pub(super) struct Login {
    uri: String,
    user: Option<String>,
    domain: Option<String>,
    password: Option<String>,
    #[serde(default)]
    anonymous: bool,
}

impl Login {
    fn answer(&self, prompt: Prompt) -> Option<&str> {
        match prompt {
            Prompt::User => self.user.as_deref(),
            Prompt::Domain => self.domain.as_deref(),
            Prompt::Password => self.password.as_deref(),
        }
    }
}

fn mount_names() -> io::Result<BTreeSet<String>> {
    Ok(fs::read_dir(places::gvfs_folder())?
        .flatten()
        .filter_map(|found| found.file_name().into_string().ok())
        .collect())
}

async fn mount_names_within_limit() -> Result<BTreeSet<String>, CmdError> {
    let reading = tokio::task::spawn_blocking(mount_names);
    match tokio::time::timeout(LIST_LIMIT, reading).await {
        Ok(Ok(Ok(names))) => Ok(names),
        Ok(Ok(Err(error))) if error.kind() == io::ErrorKind::NotFound => Ok(BTreeSet::new()),
        Ok(Ok(Err(error))) => Err(CmdError::new(
            FAILED,
            format!("reading gvfs mounts: {error}"),
        )),
        Ok(Err(panicked)) => Err(CmdError::new(
            FAILED,
            format!("reading gvfs mounts: {panicked}"),
        )),
        Err(_) => Err(CmdError::new(TIMEOUT, "gvfs mounts did not answer".into())),
    }
}

fn row(name: &str) -> Row {
    let device = places::gvfs_device(name, places::gvfs_folder().join(name));
    let kind = match device.kind {
        DeviceKind::Phone => Kind::Phone,
        DeviceKind::Network | DeviceKind::Drive => Kind::Network,
    };
    let mut row = Row::new(name.to_string(), device.name, kind);
    row.path = Some(device.path.to_string_lossy().into_owned());
    row.mounted = true;
    row.can = Can {
        unmount: true,
        ..Can::default()
    };
    row
}

pub(super) async fn rows() -> Result<Vec<Row>, CmdError> {
    let names = mount_names_within_limit().await?;
    Ok(names.iter().map(|name| row(name)).collect())
}

fn needs_login(prompt: Prompt, again: bool) -> CmdError {
    CmdError::new(
        NEEDS_LOGIN,
        format!("the share asks for a {}", prompt.name()),
    )
    .with_detail(json!({"asks": prompt.name(), "again": again}))
}

async fn answer_prompts(
    mut said: ChildStdout,
    mut stdin: ChildStdin,
    login: &Login,
) -> Result<(), CmdError> {
    let io_failed = |error: io::Error| CmdError::new(FAILED, format!("talking to gio: {error}"));
    let mut output = String::new();
    let mut asked = Vec::new();
    let mut chunk = [0_u8; READ_CHUNK];
    loop {
        let read = said.read(&mut chunk).await.map_err(io_failed)?;
        if read == 0 {
            return Ok(());
        }
        output.push_str(&String::from_utf8_lossy(&chunk[..read]));
        let Some(prompt) = Prompt::asked_in(&output) else {
            continue;
        };
        output.clear();
        if asked.contains(&prompt) {
            return Err(needs_login(prompt, true));
        }
        asked.push(prompt);
        let answer = login
            .answer(prompt)
            .ok_or_else(|| needs_login(prompt, false))?;
        stdin
            .write_all(format!("{answer}\n").as_bytes())
            .await
            .map_err(io_failed)?;
    }
}

fn gio(args: &[&OsStr]) -> Command {
    let mut command = Command::new(GIO);
    command
        .arg("mount")
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    command
}

fn spawned(command: &mut Command) -> Result<Child, CmdError> {
    command
        .spawn()
        .map_err(|error| CmdError::unavailable(format!("starting gio: {error}")))
}

fn finished(output: io::Result<Output>) -> Result<(), CmdError> {
    let output = output.map_err(|error| CmdError::new(FAILED, format!("gio: {error}")))?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr).trim().to_string();
    Err(CmdError::new(FAILED, said))
}

async fn mount(login: &Login) -> Result<(), CmdError> {
    let mut args: Vec<&OsStr> = Vec::new();
    if login.anonymous {
        args.push(OsStr::new("-a"));
    }
    args.push(OsStr::new(&login.uri));
    let mut child = spawned(&mut gio(&args))?;
    let said = child.stdout.take().expect("gio's stdout is piped");
    let stdin = child.stdin.take().expect("gio's stdin is piped");
    answer_prompts(said, stdin, login).await?;
    finished(child.wait_with_output().await)
}

fn check_scheme(uri: &str) -> Result<(), CmdError> {
    let scheme = uri.split_once("://").map(|(scheme, _)| scheme);
    match scheme {
        Some(scheme) if SCHEMES.contains(&scheme) => Ok(()),
        _ => Err(CmdError::bad_request(format!(
            "a share address starts with one of {}://",
            SCHEMES.join("://, ")
        ))),
    }
}

pub(super) async fn connect(login: Login) -> Result<Value, CmdError> {
    check_scheme(&login.uri)?;
    let before = mount_names_within_limit().await?;
    tokio::time::timeout(CONNECT_LIMIT, mount(&login))
        .await
        .map_err(|_| CmdError::new(TIMEOUT, format!("{} did not answer", login.uri)))??;
    let after = mount_names_within_limit().await?;
    let Some(name) = after.difference(&before).next() else {
        return Err(CmdError::new(FAILED, "gio mounted nothing new".into()));
    };
    Ok(json!({"path": places::gvfs_folder().join(name)}))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Letting {
    Ask,
    Force,
}

async fn unmount(path: &Path, letting: Letting) -> Option<Result<(), CmdError>> {
    let mut args = vec![OsStr::new("-u")];
    if letting == Letting::Force {
        args.push(OsStr::new("-f"));
    }
    args.push(path.as_os_str());
    let child = match spawned(&mut gio(&args)) {
        Ok(child) => child,
        Err(refused) => return Some(Err(refused)),
    };
    let output = tokio::time::timeout(DISCONNECT_LIMIT, child.wait_with_output()).await;
    output.ok().map(finished)
}

pub(super) async fn disconnect(path: &str) -> Result<Value, CmdError> {
    let path = Path::new(path);
    let is_a_share = path.parent() == Some(places::gvfs_folder().as_path())
        && path.file_name().is_some_and(|name| name != "..");
    if !is_a_share {
        return Err(CmdError::bad_request(format!(
            "{} is not a connected share",
            path.display()
        )));
    }
    let done = match unmount(path, Letting::Ask).await {
        Some(done) => done,
        None => unmount(path, Letting::Force)
            .await
            .unwrap_or_else(|| Err(CmdError::new(STALLED, "the share does not let go".into()))),
    };
    done.map(|()| json!({}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_prompts_gio_prints() {
        let asked = |output: &str| Prompt::asked_in(output);
        let user =
            "Authentication Required\nEnter user and password for share “p” on “nas”:\nUser [me]: ";
        assert_eq!(asked(user), Some(Prompt::User));
        assert_eq!(asked("Domain [WORKGROUP]: "), Some(Prompt::Domain));
        assert_eq!(asked("Password: "), Some(Prompt::Password));
        assert_eq!(
            asked("Enter user and password for share “p” on “nas”:\n"),
            None
        );
        assert_eq!(asked("Choice: "), None);
    }

    #[test]
    fn only_share_schemes_are_mounted() {
        assert!(check_scheme("smb://nas/photos").is_ok());
        assert!(check_scheme("sftp://me@box/").is_ok());
        for bad in ["file:///", "-a", "nas/photos", "mtp://phone"] {
            assert!(check_scheme(bad).is_err(), "{bad}");
        }
    }
}
