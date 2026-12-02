use std::env;
use std::fmt::Write;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use sha1::{Digest, Sha1};

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum HttpErr {
    #[error("HTTP {0}")]
    Status(u16),
    #[error("over {0} bytes")]
    TooLarge(u64),
    #[error("{0}")]
    Offline(String),
    #[error("{0}")]
    Broken(String),
}

pub trait Http: Send + Sync {
    fn get(&self, url: &str) -> Result<Vec<u8>, HttpErr>;

    fn get_with_secret_header(&self, url: &str, header: &str) -> Result<Vec<u8>, HttpErr>;
}

pub struct Offline;

impl Http for Offline {
    fn get(&self, _url: &str) -> Result<Vec<u8>, HttpErr> {
        Err(HttpErr::Offline(
            "no network in this core (MARS_CORE_HTTP_REPLAY unset)".into(),
        ))
    }

    fn get_with_secret_header(&self, url: &str, _header: &str) -> Result<Vec<u8>, HttpErr> {
        self.get(url)
    }
}

pub struct Replay(pub PathBuf);

const CURL: &str = "curl";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(8);
const DEFAULT_MAX_TIME: Duration = Duration::from_secs(30);
const DEFAULT_MAX_BYTES: u64 = 8 * 1024 * 1024;
pub const DEFAULT_AGENT: &str = "mars-media/1.0";
const WEB_PROTOCOLS: &str = "=http,https";
const SECURE_PROTOCOL: &str = "=https";
const MAX_FILE_BYTES_EXIT: i32 = 63;
const COULD_NOT_CONNECT: [i32; 3] = [6, 7, 28];
const STALLED_BELOW_BYTES_PER_SECOND: u32 = 1024;
const STATUS_FORMAT: &str = "%{http_code}";
const STATUS_DIGITS: usize = 3;
const OK: u16 = 200;

#[derive(Clone, Copy)]
pub struct Request<'a> {
    url: &'a str,
    agent: &'a str,
    max_time: Duration,
    max_bytes: u64,
    protocols: &'a str,
    headers: &'a [&'a str],
    secret_header: Option<&'a str>,
    kept_copy: Option<&'a Path>,
    stall_time: Option<Duration>,
}

impl<'a> Request<'a> {
    #[must_use]
    pub fn new(url: &'a str, agent: &'a str) -> Request<'a> {
        Request {
            url,
            agent,
            max_time: DEFAULT_MAX_TIME,
            max_bytes: DEFAULT_MAX_BYTES,
            protocols: WEB_PROTOCOLS,
            headers: &[],
            secret_header: None,
            kept_copy: None,
            stall_time: None,
        }
    }

    #[must_use]
    pub fn within(self, max_time: Duration) -> Request<'a> {
        Request { max_time, ..self }
    }

    #[must_use]
    pub fn up_to(self, max_bytes: u64) -> Request<'a> {
        Request { max_bytes, ..self }
    }

    #[must_use]
    pub fn https_only(self) -> Request<'a> {
        Request {
            protocols: SECURE_PROTOCOL,
            ..self
        }
    }

    #[must_use]
    pub fn with_headers(self, headers: &'a [&'a str]) -> Request<'a> {
        Request { headers, ..self }
    }

    #[must_use]
    pub fn with_secret_header(self, header: &'a str) -> Request<'a> {
        Request {
            secret_header: Some(header),
            ..self
        }
    }

    #[must_use]
    pub fn unless_unchanged_since(self, kept_copy: &'a Path) -> Request<'a> {
        Request {
            kept_copy: Some(kept_copy),
            ..self
        }
    }

    #[must_use]
    pub fn given_up_when_stalled_for(self, stall_time: Duration) -> Request<'a> {
        Request {
            stall_time: Some(stall_time),
            ..self
        }
    }

    fn command(&self, program: &Path, into: Option<&Path>) -> Command {
        let mut command = Command::new(program);
        command
            .args(["-sSL", "--proto", self.protocols])
            .arg("--connect-timeout")
            .arg(CONNECT_TIMEOUT.as_secs().to_string())
            .arg("--max-time")
            .arg(self.max_time.as_secs().to_string())
            .arg("--max-filesize")
            .arg(self.max_bytes.to_string())
            .args(["-A", self.agent]);
        if let Some(stall_time) = self.stall_time {
            command
                .arg("--speed-limit")
                .arg(STALLED_BELOW_BYTES_PER_SECOND.to_string())
                .arg("--speed-time")
                .arg(stall_time.as_secs().to_string());
        }
        if self.protocols == SECURE_PROTOCOL {
            command.args(["--proto-redir", SECURE_PROTOCOL]);
        }
        for header in self.headers {
            command.args(["-H", header]);
        }
        if self.secret_header.is_some() {
            command.args(["-H", "@-"]);
        }
        if let Some(kept_copy) = self.kept_copy {
            command.arg("--remote-time");
            if kept_copy.exists() {
                command.arg("--time-cond").arg(kept_copy);
            }
        }
        command.args(["-w", STATUS_FORMAT]);
        if let Some(into) = into {
            command.arg("-o").arg(into);
        }
        command
            .arg(self.url)
            .stdin(if self.secret_header.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        super::stop_with_core(&mut command);
        command
    }

    pub fn get(&self) -> Result<Vec<u8>, HttpErr> {
        self.get_via(Path::new(CURL))
    }

    fn get_via(&self, program: &Path) -> Result<Vec<u8>, HttpErr> {
        let output = self.ran(self.command(program, None))?;
        answer(&output, self.max_bytes)
    }

    fn ran(&self, mut command: Command) -> Result<Output, HttpErr> {
        use std::io::Write as _;
        let mut child = command.spawn().map_err(|error| curl_unavailable(&error))?;
        let handed_over = match (self.secret_header, child.stdin.take()) {
            (Some(header), Some(mut stdin)) => stdin.write_all(secret_line(header).as_bytes()),
            _ => Ok(()),
        };
        let output = child
            .wait_with_output()
            .map_err(|error| curl_unavailable(&error))?;
        handed_over.map_err(|error| secret_header_not_read(&output, &error))?;
        Ok(output)
    }

    async fn ran_async(&self, command: Command) -> Result<Output, HttpErr> {
        use tokio::io::AsyncWriteExt as _;
        let mut child = tokio::process::Command::from(command)
            .kill_on_drop(true)
            .spawn()
            .map_err(|error| curl_unavailable(&error))?;
        let handed_over = match (self.secret_header, child.stdin.take()) {
            (Some(header), Some(mut stdin)) => {
                stdin.write_all(secret_line(header).as_bytes()).await
            }
            _ => Ok(()),
        };
        let output = child
            .wait_with_output()
            .await
            .map_err(|error| curl_unavailable(&error))?;
        handed_over.map_err(|error| secret_header_not_read(&output, &error))?;
        Ok(output)
    }

    pub async fn get_async(&self) -> Result<Vec<u8>, HttpErr> {
        let output = self.ran_async(self.command(Path::new(CURL), None)).await?;
        answer(&output, self.max_bytes)
    }

    pub async fn save(&self, into: &Path) -> Result<(), HttpErr> {
        let saved = self
            .ran_async(self.command(Path::new(CURL), Some(into)))
            .await
            .and_then(|output| answer(&output, self.max_bytes).map(drop));
        if saved.is_err() {
            tokio::fs::remove_file(into).await.ok();
        }
        saved
    }
}

#[must_use]
fn secret_line(header: &str) -> String {
    format!("{header}\n")
}

#[must_use]
fn curl_unavailable(error: &io::Error) -> HttpErr {
    HttpErr::Offline(format!("curl: {error}"))
}

#[must_use]
fn secret_header_not_read(output: &Output, error: &io::Error) -> HttpErr {
    HttpErr::Broken(format!(
        "curl did not read the secret header ({error}): {}",
        String::from_utf8_lossy(&output.stderr).trim()
    ))
}

fn answer(output: &Output, max_bytes: u64) -> Result<Vec<u8>, HttpErr> {
    if output.status.code() == Some(MAX_FILE_BYTES_EXIT) {
        return Err(HttpErr::TooLarge(max_bytes));
    }
    if !output.status.success() {
        let why = format!("curl: {}", String::from_utf8_lossy(&output.stderr).trim());
        return Err(match output.status.code() {
            Some(code) if COULD_NOT_CONNECT.contains(&code) => HttpErr::Offline(why),
            _ => HttpErr::Broken(why),
        });
    }
    let mut body = output.stdout.clone();
    let split = body.len().saturating_sub(STATUS_DIGITS);
    let status: u16 = String::from_utf8_lossy(&body[split..]).parse().unwrap_or(0);
    body.truncate(split);
    if status == OK {
        Ok(body)
    } else {
        Err(HttpErr::Status(status))
    }
}

pub struct Curl {
    program: PathBuf,
    agent: &'static str,
    max_time: Duration,
    max_bytes: u64,
    protocols: &'static str,
    stall_time: Option<Duration>,
}

impl Curl {
    #[must_use]
    pub fn new(agent: &'static str) -> Curl {
        Curl {
            program: PathBuf::from(CURL),
            agent,
            max_time: DEFAULT_MAX_TIME,
            max_bytes: DEFAULT_MAX_BYTES,
            protocols: WEB_PROTOCOLS,
            stall_time: None,
        }
    }

    #[must_use]
    pub fn within(self, max_time: Duration) -> Curl {
        Curl { max_time, ..self }
    }

    #[must_use]
    pub fn up_to(self, max_bytes: u64) -> Curl {
        Curl { max_bytes, ..self }
    }

    #[must_use]
    pub fn https_only(self) -> Curl {
        Curl {
            protocols: SECURE_PROTOCOL,
            ..self
        }
    }

    #[must_use]
    pub fn given_up_when_stalled_for(self, stall_time: Duration) -> Curl {
        Curl {
            stall_time: Some(stall_time),
            ..self
        }
    }

    #[must_use]
    fn request<'curl>(&'curl self, url: &'curl str) -> Request<'curl> {
        Request {
            max_time: self.max_time,
            max_bytes: self.max_bytes,
            protocols: self.protocols,
            stall_time: self.stall_time,
            ..Request::new(url, self.agent)
        }
    }
}

impl Http for Curl {
    fn get(&self, url: &str) -> Result<Vec<u8>, HttpErr> {
        self.request(url).get_via(&self.program)
    }

    fn get_with_secret_header(&self, url: &str, header: &str) -> Result<Vec<u8>, HttpErr> {
        self.request(url)
            .https_only()
            .with_secret_header(header)
            .get_via(&self.program)
    }
}

#[must_use]
pub fn url_file(url: &str) -> String {
    let mut h = Sha1::new();
    h.update(url.as_bytes());
    format!("{}.json", hex(&h.finalize()))
}

#[must_use]
pub fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        write!(out, "{b:02x}").expect("writing to a String can't fail");
    }
    out
}

impl Http for Replay {
    fn get(&self, url: &str) -> Result<Vec<u8>, HttpErr> {
        let path = self.0.join(url_file(url));
        let Ok(text) = fs::read_to_string(&path) else {
            return Err(HttpErr::Offline(format!("not recorded: {url}")));
        };
        let v: serde_json::Value = serde_json::from_str(&text)
            .map_err(|e| HttpErr::Offline(format!("{}: {e}", path.display())))?;
        match v["status"].as_u64() {
            Some(200) => Ok(v["body"].as_str().unwrap_or("").as_bytes().to_vec()),
            Some(code) => Err(u16::try_from(code).map_or_else(
                |_| HttpErr::Offline(format!("{}: status {code}", path.display())),
                HttpErr::Status,
            )),
            None => Err(HttpErr::Offline(
                v["error"].as_str().unwrap_or("offline").to_string(),
            )),
        }
    }

    fn get_with_secret_header(&self, url: &str, _header: &str) -> Result<Vec<u8>, HttpErr> {
        Err(HttpErr::Offline(format!("not recorded signed in: {url}")))
    }
}

#[must_use]
pub fn from_env() -> Box<dyn Http> {
    match env::var_os("MARS_CORE_HTTP_REPLAY").filter(|v| !v.is_empty()) {
        Some(dir) => Box::new(Replay(PathBuf::from(dir))),
        None => Box::new(Curl::new(DEFAULT_AGENT)),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quoting {
    Path,
    FileUri,
    Form,
}

#[must_use]
pub fn quote(s: &str, quoting: Quoting) -> String {
    quote_bytes(s.as_bytes(), quoting)
}

#[must_use]
pub fn quote_bytes(bytes: &[u8], quoting: Quoting) -> String {
    let mut out = String::new();
    for &b in bytes {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-' | b'~' => {
                out.push(char::from(b));
            }
            b'/' if quoting == Quoting::Path => out.push('/'),
            b'/' | b'!' | b'$' | b'&' | b'\'' | b'(' | b')' | b'*' | b'+' | b',' | b':' | b'='
            | b'@'
                if quoting == Quoting::FileUri =>
            {
                out.push(char::from(b));
            }
            b' ' if quoting == Quoting::Form => out.push('+'),
            _ => write!(out, "%{b:02X}").expect("writing to a String can't fail"),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::sync::{Mutex, MutexGuard, PoisonError};

    use super::*;

    static FAKE_CURLS: Mutex<()> = Mutex::new(());

    fn one_fake_curl_at_a_time() -> MutexGuard<'static, ()> {
        FAKE_CURLS.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn fake_curl(dir: &Path, status: &str) -> Curl {
        let program = dir.join("curl");
        let script = format!(
            "#!/bin/sh\necho \"$@\" > '{0}/args'\ncat > '{0}/stdin'\nprintf 'body{status}'\n",
            dir.display()
        );
        fs::write(&program, script).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        Curl {
            program,
            ..Curl::new(DEFAULT_AGENT)
        }
    }

    #[test]
    fn curl_passes_url_timeouts_and_agent_and_maps_status() {
        let _one_at_a_time = one_fake_curl_at_a_time();
        let dir = env::temp_dir().join(format!("mars-curl-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let ok = fake_curl(&dir, "200");
        assert_eq!(ok.get("https://x.test/a").unwrap(), b"body");
        let args = fs::read_to_string(dir.join("args")).unwrap();
        for part in [
            "--connect-timeout 8",
            "--max-time 30",
            "-A mars-media/1.0",
            "-w %{http_code}",
            "https://x.test/a",
        ] {
            assert!(args.contains(part), "{part} missing from {args}");
        }
        let missing = fake_curl(&dir, "404");
        assert_eq!(missing.get("https://x.test/b"), Err(HttpErr::Status(404)));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_secret_header_reaches_curl_on_stdin_never_in_its_arguments() {
        let _one_at_a_time = one_fake_curl_at_a_time();
        let dir = env::temp_dir().join(format!("mars-curl-secret-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let curl = fake_curl(&dir, "200");
        let answer =
            curl.get_with_secret_header("https://x.test/a", "Authorization: Bearer sekrit");
        assert_eq!(answer.unwrap(), b"body");
        let args = fs::read_to_string(dir.join("args")).unwrap();
        assert!(!args.contains("sekrit"), "{args}");
        assert!(
            args.contains("-H @-") && args.contains("--proto =https"),
            "{args}"
        );
        let stdin = fs::read_to_string(dir.join("stdin")).unwrap();
        assert_eq!(stdin, "Authorization: Bearer sekrit\n");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_configured_curl_asks_with_its_own_agent_limits_and_protocols() {
        let _one_at_a_time = one_fake_curl_at_a_time();
        let dir = env::temp_dir().join(format!("mars-curl-configured-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let configured = Curl {
            agent: "thumbs/1",
            ..fake_curl(&dir, "200")
        }
        .https_only()
        .within(Duration::from_mins(2))
        .up_to(1000)
        .given_up_when_stalled_for(Duration::from_mins(1));
        configured.get("https://x.test/a").unwrap();
        let args = fs::read_to_string(dir.join("args")).unwrap();
        for part in [
            "--proto =https",
            "--proto-redir =https",
            "--max-time 120",
            "--max-filesize 1000",
            "--speed-time 60",
            "-A thumbs/1",
        ] {
            assert!(args.contains(part), "{part} missing from {args}");
        }
        let plain = fake_curl(&dir, "200");
        plain.get("http://x.test/a").unwrap();
        let args = fs::read_to_string(dir.join("args")).unwrap();
        assert!(
            args.contains("--proto =http,https") && !args.contains("--proto-redir"),
            "{args}"
        );
        assert!(!args.contains("--speed-time"), "{args}");
        fs::remove_dir_all(&dir).unwrap();
    }
}
