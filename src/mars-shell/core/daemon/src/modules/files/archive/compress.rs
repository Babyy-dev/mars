use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::Duration;

use serde_json::{Value, json};

use super::child::{Refusal, refusal, shown_names, tool_refusal};
use super::note::{ArchiveNote, Ticker, fraction_of};
use crate::util::helper_child::Request;
use crate::util::wire_path::{path_from_wire, wire_path};
use mars_fetch::stop_with_core;

const TAR: &str = "bsdtar";
const TOOL_PREFIX: &[u8] = b"bsdtar: ";
const LATE_EXIT_NOTE: &[u8] = b"Error exit delayed from previous errors";
const SAID_AFTER: &[u8] = b": ";
const CANNOT_STAT: &[u8] = b"Cannot stat: ";
const FROM_HERE: &str = "./";
const DROP_FROM_HERE: &str = ",^\\./,,";
const UNMADE: &str = "The archive couldn't be made";
const LEFT_SOME_OUT: i32 = 1;
const LOOK_EVERY: Duration = Duration::from_millis(250);
const NEARLY_DONE: f64 = 0.99;
const END_RECORD: &[u8] = b"PK\x05\x06";
const END_RECORD_BYTES: usize = 22;
const NO_COMMENT: [u8; 2] = [0, 0];

struct Skipped {
    item: Option<PathBuf>,
    msg: String,
}

pub(crate) fn compress(request: Request) {
    match compressed(&request) {
        Ok(skipped) => request.done(json!({ "skipped": skipped })),
        Err(refused) => request.fail(refused.code, &refused.msg),
    }
}

fn compressed(request: &Request) -> Result<Vec<Value>, Refusal> {
    let folder = path_from_wire(&request.args["folder"])
        .ok_or_else(|| refusal("bad_request", "folder: a path"))?;
    let output = path_from_wire(&request.args["output"])
        .ok_or_else(|| refusal("bad_request", "output: a path"))?;
    let names: Vec<PathBuf> = request.args["names"]
        .as_array()
        .filter(|names| !names.is_empty())
        .and_then(|names| names.iter().map(path_from_wire).collect())
        .ok_or_else(|| refusal("bad_request", "names: one or more paths"))?;
    let expected = request.args["bytes"].as_u64().unwrap_or(0);
    let mut command = Command::new(TAR);
    command
        .args(["-c", "--format", "zip", "-s", DROP_FROM_HERE, "-f"])
        .arg(&output)
        .arg("--")
        .args(names.iter().map(|name| from_here(name)))
        .current_dir(&folder)
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    stop_with_core(&mut command);
    let mut child = command
        .spawn()
        .map_err(|error| refusal("missing", format!("{TAR}: {error}")))?;
    let said = said_by(&mut child);
    let status = followed(request, &mut child, expected);
    let lines = said
        .join()
        .map_err(|_| refusal("failed", format!("{TAR}: its errors couldn't be read")))??;
    let skipped: Vec<Skipped> = lines
        .iter()
        .map(|line| skipped(&folder, &names, line))
        .collect();
    let said = String::from_utf8_lossy(&lines.join(&b'\n')).into_owned();
    let status = status?;
    if !matches!(ends_with_its_directory(&output), Ok(true)) {
        return Err(tool_refusal(&said, UNMADE));
    }
    let packed =
        shown_names(&output, None, &mut |_| {}).map_err(|_| tool_refusal(&said, UNMADE))?;
    if packed.is_empty() || !whole(status, &skipped) {
        return Err(tool_refusal(&said, UNMADE));
    }
    File::open(&output)?.sync_all()?;
    Ok(skipped
        .iter()
        .map(|skipped| skipped.wire(&folder))
        .collect())
}

fn whole(status: ExitStatus, skipped: &[Skipped]) -> bool {
    if status.success() {
        return true;
    }
    status.code() == Some(LEFT_SOME_OUT)
        && !skipped.is_empty()
        && skipped.iter().all(|skipped| skipped.item.is_some())
}

fn ends_with_its_directory(output: &Path) -> io::Result<bool> {
    let mut zip = File::open(output)?;
    let Some(start) = zip.metadata()?.len().checked_sub(END_RECORD_BYTES as u64) else {
        return Ok(false);
    };
    zip.seek(SeekFrom::Start(start))?;
    let mut end = [0_u8; END_RECORD_BYTES];
    zip.read_exact(&mut end)?;
    Ok(end.starts_with(END_RECORD) && end.ends_with(&NO_COMMENT))
}

fn from_here(name: &Path) -> OsString {
    let mut led = OsString::from(FROM_HERE);
    led.push(name);
    led
}

fn said_by(child: &mut Child) -> std::thread::JoinHandle<io::Result<Vec<Vec<u8>>>> {
    let mut stderr = child.stderr.take().expect("the tool's stderr is piped");
    std::thread::spawn(move || {
        let mut said = Vec::new();
        stderr.read_to_end(&mut said)?;
        Ok(said
            .split(|byte| *byte == b'\n')
            .filter_map(|line| line.strip_prefix(TOOL_PREFIX))
            .filter(|line| *line != LATE_EXIT_NOTE)
            .map(<[u8]>::to_vec)
            .collect())
    })
}

fn followed(request: &Request, child: &mut Child, expected: u64) -> io::Result<ExitStatus> {
    let io_file = PathBuf::from(format!("/proc/{}/io", child.id()));
    let mut ticker = Ticker::new();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        std::thread::sleep(LOOK_EVERY);
        let fraction = fraction_of(bytes_read(&io_file), expected).min(NEARLY_DONE);
        if ticker.due(fraction) {
            request.note(ArchiveNote::progress(fraction).wire());
        }
    }
}

fn bytes_read(io_file: &Path) -> u64 {
    fs::read_to_string(io_file)
        .ok()
        .and_then(|counters| {
            counters
                .lines()
                .find_map(|line| line.strip_prefix("rchar:"))
                .and_then(|bytes| bytes.trim().parse().ok())
        })
        .unwrap_or(0)
}

fn skipped(folder: &Path, names: &[PathBuf], line: &[u8]) -> Skipped {
    let left_out =
        refused_by_the_writer(names, line).or_else(|| gone_before_the_start(names, line));
    match left_out {
        Some((path, why)) => Skipped {
            item: Some(folder.join(OsStr::from_bytes(path))),
            msg: String::from_utf8_lossy(why).into_owned(),
        },
        None => Skipped {
            item: None,
            msg: String::from_utf8_lossy(line).into_owned(),
        },
    }
}

fn refused_by_the_writer<'line>(
    names: &[PathBuf],
    line: &'line [u8],
) -> Option<(&'line [u8], &'line [u8])> {
    (0..line.len())
        .filter(|end| line[*end..].starts_with(SAID_AFTER))
        .find_map(|end| {
            let path = &line[..end];
            let why = line[end + SAID_AFTER.len()..]
                .strip_prefix(path)?
                .strip_prefix(SAID_AFTER)?;
            names
                .iter()
                .any(|name| within(path, name))
                .then_some((path, why))
        })
}

fn within(path: &[u8], name: &Path) -> bool {
    path.strip_prefix(name.as_os_str().as_bytes())
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(b"/"))
}

fn gone_before_the_start<'line>(
    names: &[PathBuf],
    line: &'line [u8],
) -> Option<(&'line [u8], &'line [u8])> {
    let line = line.strip_prefix(FROM_HERE.as_bytes())?;
    names.iter().find_map(|name| {
        let name = name.as_os_str().as_bytes();
        let why = line.strip_prefix(name)?.strip_prefix(SAID_AFTER)?;
        why.starts_with(CANNOT_STAT)
            .then_some((&line[..name.len()], why))
    })
}

impl Skipped {
    fn wire(&self, folder: &Path) -> Value {
        let path = self.item.as_deref().unwrap_or(folder);
        json!({ "path": wire_path(path), "msg": self.msg })
    }
}

#[must_use]
pub(crate) fn wire_args(folder: &Path, names: &[OsString], output: &Path, bytes: u64) -> Value {
    let names: Vec<Value> = names
        .iter()
        .map(|name| wire_path(Path::new(name)).into())
        .collect();
    json!({
        "folder": wire_path(folder),
        "names": names,
        "output": wire_path(output),
        "bytes": bytes,
    })
}

#[cfg(test)]
mod tests {
    use std::os::unix::ffi::OsStringExt;
    use std::os::unix::process::ExitStatusExt;

    use super::*;

    fn ours(names: &[&str]) -> Vec<PathBuf> {
        names.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn a_pipe_the_writer_refused_or_an_item_gone_before_the_start_is_left_out() {
        let names = ours(&["p", "gone", "a: b"]);
        let pipe = skipped(
            Path::new("/"),
            &names,
            b"p/x: y: p/x: y: zip format cannot archive named pipes",
        );
        assert_eq!(pipe.item.as_deref(), Some(Path::new("/p/x: y")));
        assert_eq!(pipe.msg, "zip format cannot archive named pipes");
        let gone = skipped(Path::new("/"), &names, b"./gone: Cannot stat: No such file");
        assert_eq!(gone.item.as_deref(), Some(Path::new("/gone")));
        assert_eq!(gone.msg, "Cannot stat: No such file");
        let colon = skipped(
            Path::new("/"),
            &names,
            b"a: b: a: b: cannot archive sockets",
        );
        assert_eq!(colon.item.as_deref(), Some(Path::new("/a: b")));
        let raw = skipped(
            Path::new("/"),
            &ours(&["p"]),
            b"p/\xff: p/\xff: cannot archive sockets",
        );
        assert_eq!(
            raw.item.as_deref().map(|item| item.as_os_str().as_bytes()),
            Some(&b"/p/\xff"[..])
        );
    }

    #[test]
    fn any_other_line_is_about_the_folder() {
        let names = ours(&["p", "secret"]);
        for line in [
            &b"Write error"[..],
            b"Can't open `secret': denied",
            b"./p/sub/x: Cannot stat: Permission denied",
            b"./p/f: Read error",
            b"q/x: q/x: zip format cannot archive named pipes",
        ] {
            let shown = skipped(Path::new("/"), &names, line);
            assert_eq!(shown.item, None);
            assert_eq!(
                shown.wire(Path::new("/"))["path"],
                json!(wire_path(Path::new("/")))
            );
        }
    }

    #[test]
    fn a_failed_run_counts_only_when_each_line_names_an_item_it_left_out() {
        let names = ours(&["p"]);
        let failed = ExitStatus::from_raw(1 << 8);
        let left_out = skipped(Path::new("/"), &names, b"p/x: p/x: cannot archive");
        let unnamed = skipped(Path::new("/"), &names, b"./p/sub/x: Cannot stat: EIO");
        let good = std::slice::from_ref(&left_out);
        assert!(whole(failed, good));
        assert!(!whole(failed, &[]));
        assert!(!whole(ExitStatus::from_raw(2 << 8), good));
        assert!(!whole(ExitStatus::from_raw(9), good));
        assert!(!whole(failed, &[left_out, unnamed]));
        assert!(whole(ExitStatus::from_raw(0), &[]));
    }

    #[test]
    fn every_name_reaches_the_tool_as_a_path_here() {
        assert_eq!(from_here(Path::new("@a")), OsString::from("./@a"));
        assert_eq!(from_here(Path::new("-b")), OsString::from("./-b"));
        let raw = OsString::from_vec(vec![b'c', 0xff]);
        assert_eq!(
            from_here(Path::new(&raw)),
            OsString::from_vec(b"./c\xff".to_vec())
        );
    }
}
