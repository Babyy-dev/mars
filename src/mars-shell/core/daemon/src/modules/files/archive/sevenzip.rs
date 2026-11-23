use std::ffi::OsStr;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use rustix::fs::{CWD, RenameFlags};
use rustix::process::{Resource, Rlimit};
use serde_json::{Value, json};

use super::child::{Picks, Refusal, refusal};
use crate::util::helper::wire_path;

const TOOL: &str = "7z";
const SIGNATURE: &[u8] = b"7z\xBC\xAF\x27\x1C";
const WORK_FOLDER: &str = ".unpacking";
const FILE_SIZE_SIGNAL: i32 = 25;
const MS_PER_DAY: i64 = 86_400_000;

#[must_use]
pub(super) fn is_seven_zip(archive: &Path) -> bool {
    let mut start = [0_u8; SIGNATURE.len()];
    fs::File::open(archive)
        .and_then(|mut file| file.read_exact(&mut start))
        .is_ok_and(|()| start == SIGNATURE)
}

fn run(args: &[&OsStr], password: &str) -> Result<Output, Refusal> {
    let mut child = Command::new(TOOL)
        .args(args)
        .env("TZ", "UTC0")
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| refusal("missing", format!("{TOOL}: {error}")))?;
    if let Some(mut stdin) = child.stdin.take()
        && let Err(error) = writeln!(stdin, "{password}")
    {
        log::debug!("archives: {TOOL} took no password: {error}");
    }
    let output = child
        .wait_with_output()
        .map_err(|error| refusal("failed", error.to_string()))?;
    if output.status.success() {
        return Ok(output);
    }
    if output.status.signal() == Some(FILE_SIZE_SIGNAL) {
        return Err(refusal("bomb", "The archive unpacks to more than it says"));
    }
    let said = String::from_utf8_lossy(&output.stderr);
    if said.to_lowercase().contains("wrong password") {
        return Err(refusal("encrypted", "The password doesn't open it"));
    }
    let last = said.lines().rev().find(|line| !line.trim().is_empty());
    Err(refusal(
        "unreadable",
        last.unwrap_or("The archive can't be read").trim(),
    ))
}

pub(super) fn listed(archive: &Path, password: &str) -> Result<Vec<Value>, Refusal> {
    let output = run(
        &[
            OsStr::new("l"),
            OsStr::new("-slt"),
            OsStr::new("-ba"),
            OsStr::new("-sccUTF-8"),
            OsStr::new("--"),
            archive.as_os_str(),
        ],
        password,
    )?;
    let text = String::from_utf8_lossy(&output.stdout);
    Ok(text.split("\n\n").filter_map(entry_of).collect())
}

fn entry_of(block: &str) -> Option<Value> {
    let field = |key: &str| {
        block.lines().find_map(|line| {
            let value = line.strip_prefix(key)?.strip_prefix(" =")?;
            Some(value.strip_prefix(' ').unwrap_or(value))
        })
    };
    let name = field("Path").filter(|name| !name.is_empty())?;
    let attributes = field("Attributes").unwrap_or_default();
    let mode = attributes.split_whitespace().nth(1).unwrap_or_default();
    let kind = if mode.starts_with('l') {
        "link"
    } else if mode.starts_with('d') || attributes.starts_with('D') {
        "folder"
    } else {
        "file"
    };
    let size = field("Size").and_then(|size| size.parse::<u64>().ok());
    let modified_ms = field("Modified").and_then(utc_ms).unwrap_or(0);
    let encrypted = field("Encrypted") == Some("+");
    Some(json!([
        wire_path(Path::new(name)),
        kind,
        size,
        modified_ms,
        encrypted
    ]))
}

fn utc_ms(text: &str) -> Option<i64> {
    let (date, time) = text.split_once(' ')?;
    let mut ymd = date.split('-').map(str::parse::<i64>);
    let (year, month, day) = (ymd.next()?.ok()?, ymd.next()?.ok()?, ymd.next()?.ok()?);
    let (clock, fraction) = time.split_once('.').unwrap_or((time, "0"));
    let mut hms = clock.split(':').map(str::parse::<i64>);
    let (hour, minute, second) = (hms.next()?.ok()?, hms.next()?.ok()?, hms.next()?.ok()?);
    let millis = format!("{fraction:0<3}")[..3].parse::<i64>().ok()?;
    let seconds = hour * 3_600 + minute * 60 + second;
    Some(days_from_civil(year, month, day) * MS_PER_DAY + seconds * 1_000 + millis)
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

pub(super) fn extracted(
    archive: &Path,
    password: &str,
    picks: &Picks,
    limit: u64,
) -> Result<Value, Refusal> {
    rustix::process::setrlimit(
        Resource::Fsize,
        Rlimit {
            current: Some(limit),
            maximum: Some(limit),
        },
    )
    .map_err(|error| refusal("failed", error.to_string()))?;
    let out = format!("-o{WORK_FOLDER}");
    let mut args: Vec<&OsStr> = ["x", "-bd", "-y", "-spd", "-sccUTF-8", out.as_str(), "--"]
        .into_iter()
        .map(OsStr::new)
        .collect();
    args.push(archive.as_os_str());
    args.extend(picks.inner.iter().map(OsStr::new));
    run(&args, password)?;
    let work = PathBuf::from(WORK_FOLDER);
    let moves: Vec<(PathBuf, PathBuf)> = if picks.inner.is_empty() {
        let from = work.join(&picks.strip);
        fs::read_dir(&from)?
            .map(|found| {
                found.map(|found| (from.join(found.file_name()), found.file_name().into()))
            })
            .collect::<Result<_, _>>()?
    } else {
        picks
            .inner
            .iter()
            .filter_map(|pick| Some((work.join(pick), PathBuf::from(picks.landing(pick)?))))
            .collect()
    };
    let mut entries = 0_u64;
    for (from, to) in moves {
        if from.symlink_metadata().is_err() {
            continue;
        }
        if let Some(parent) = to.parent().filter(|parent| !parent.as_os_str().is_empty()) {
            fs::create_dir_all(parent)?;
        }
        match to.symlink_metadata() {
            Ok(meta) if meta.is_dir() => fs::remove_dir_all(&to)?,
            Ok(_) => fs::remove_file(&to)?,
            Err(_) => {}
        }
        rustix::fs::renameat_with(CWD, &from, CWD, &to, RenameFlags::NOREPLACE)
            .map_err(std::io::Error::from)?;
        entries += 1;
    }
    fs::remove_dir_all(&work)?;
    Ok(json!({"bytes": 0, "entries": entries, "refused": 0}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listing_times_are_read_as_utc() {
        assert_eq!(utc_ms("1970-01-01 00:00:00"), Some(0));
        assert_eq!(
            utc_ms("2026-11-23 17:26:48.7798912"),
            Some(1_795_454_808_779)
        );
    }

    #[test]
    fn blocks_become_wire_entries() {
        let block = "Path = d/b.txt\nSize = 5\nPacked Size = \nModified = 1970-01-01 00:00:01\nAttributes = A -rw-r--r--\nCRC = \nEncrypted = +";
        assert_eq!(
            entry_of(block),
            Some(json!([
                wire_path(Path::new("d/b.txt")),
                "file",
                5,
                1_000,
                true
            ]))
        );
        let folder = "Path = d\nSize = 0\nAttributes = D drwxr-xr-x\nEncrypted = -";
        assert_eq!(entry_of(folder).unwrap()[1], "folder");
    }
}
