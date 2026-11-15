use std::env;
use std::fmt::Write;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use sha1::{Digest, Sha1};

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum HttpErr {
    Status(u16),
    Offline(String),
}

pub(crate) trait Http: Send + Sync {
    fn get(&self, url: &str) -> Result<Vec<u8>, HttpErr>;
}

#[cfg(test)]
pub(crate) struct Offline;

#[cfg(test)]
impl Http for Offline {
    fn get(&self, _url: &str) -> Result<Vec<u8>, HttpErr> {
        Err(HttpErr::Offline(
            "no network in this core (MARS_CORE_HTTP_REPLAY unset)".into(),
        ))
    }
}

pub(crate) struct Replay(pub PathBuf);

const CURL_ARGS: [&str; 10] = [
    "-sSL",
    "--connect-timeout",
    "8",
    "--max-time",
    "30",
    "--max-filesize",
    "8388608",
    "-A",
    "mars-media/1.0",
    "-w",
];
const STATUS_FORMAT: &str = "%{http_code}";
const STATUS_DIGITS: usize = 3;

pub(crate) struct Curl {
    program: PathBuf,
}

impl Curl {
    fn new() -> Curl {
        Curl {
            program: PathBuf::from("curl"),
        }
    }
}

impl Http for Curl {
    fn get(&self, url: &str) -> Result<Vec<u8>, HttpErr> {
        let output = Command::new(&self.program)
            .args(CURL_ARGS)
            .arg(STATUS_FORMAT)
            .arg(url)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| HttpErr::Offline(format!("curl: {e}")))?;
        if !output.status.success() {
            let why = String::from_utf8_lossy(&output.stderr);
            return Err(HttpErr::Offline(format!("curl: {}", why.trim())));
        }
        let mut body = output.stdout;
        let split = body.len().saturating_sub(STATUS_DIGITS);
        let status: u16 = String::from_utf8_lossy(&body[split..]).parse().unwrap_or(0);
        body.truncate(split);
        if status == 200 {
            Ok(body)
        } else {
            Err(HttpErr::Status(status))
        }
    }
}

#[must_use]
pub(crate) fn url_file(url: &str) -> String {
    let mut h = Sha1::new();
    h.update(url.as_bytes());
    format!("{}.json", hex(&h.finalize()))
}

#[must_use]
pub(crate) fn hex(bytes: &[u8]) -> String {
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
}

#[must_use]
pub(crate) fn from_env() -> Box<dyn Http> {
    match env::var_os("MARS_CORE_HTTP_REPLAY").filter(|v| !v.is_empty()) {
        Some(dir) => Box::new(Replay(PathBuf::from(dir))),
        None => Box::new(Curl::new()),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Quoting {
    Path,
    Form,
}

#[must_use]
pub(crate) fn quote(s: &str, quoting: Quoting) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-' | b'~' => {
                out.push(char::from(b));
            }
            b'/' if quoting == Quoting::Path => out.push('/'),
            b' ' if quoting == Quoting::Form => out.push('+'),
            _ => write!(out, "%{b:02X}").expect("writing to a String can't fail"),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn fake_curl(dir: &std::path::Path, status: &str) -> Curl {
        let program = dir.join("curl");
        let script = format!(
            "#!/bin/sh\necho \"$@\" > '{}/args'\nprintf 'body{status}'\n",
            dir.display()
        );
        fs::write(&program, script).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        Curl { program }
    }

    #[test]
    fn curl_passes_url_timeouts_and_agent_and_maps_status() {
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
}
