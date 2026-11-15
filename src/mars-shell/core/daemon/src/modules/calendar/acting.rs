use std::fs;
use std::io;
use std::io::Write;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::process::Command;
use std::process::Stdio;

use thiserror::Error;

use super::cache_dir;
use super::calendars;
use super::calendars::Calendar;
use super::config_path;

const CALENDAR_MARK: &[u8] = b"BEGIN:VCALENDAR";
const MARK_WITHIN: usize = 4096;
const NAME_WITHIN: usize = 65536;
const STALL_SECONDS: &str = "20";
const CURL_ARGS: [&str; 11] = [
    "-sSfL",
    "--connect-timeout",
    STALL_SECONDS,
    "--speed-limit",
    "1",
    "--speed-time",
    STALL_SECONDS,
    "-A",
    "mars-shell",
    "--proto",
    "=http,https",
];
const PRIVATE_FILE: u32 = 0o600;
const PRIVATE_DIR: u32 = 0o700;

#[derive(Debug, Error)]
pub(super) enum AddError {
    #[error("Already added")]
    AlreadyAdded,
    #[error("That link isn't a calendar")]
    NotACalendar,
    #[error("Couldn't open that link")]
    Unreachable,
}

#[derive(Debug, Error)]
enum DownloadError {
    #[error("not a calendar")]
    NotACalendar,
    #[error("curl: {0}")]
    Fetch(String),
    #[error("keeping it: {0}")]
    Keep(#[from] io::Error),
}

#[derive(Debug, Error)]
#[error("Couldn't reach your calendars")]
pub(super) struct RefreshError;

fn configured() -> Vec<Calendar> {
    calendars::configured(&fs::read_to_string(config_path()).unwrap_or_default())
}

fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parked = path.with_extension("tmp");
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(PRIVATE_FILE)
        .open(&parked)?;
    file.write_all(bytes)?;
    fs::rename(parked, path)
}

fn save(calendars: &[Calendar]) -> io::Result<()> {
    let path = config_path();
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    write_private(&path, calendars::config_text(calendars).as_bytes())
}

fn fetch(url: &str) -> Result<Vec<u8>, DownloadError> {
    let output = Command::new("curl")
        .args(CURL_ARGS)
        .arg(url)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| DownloadError::Fetch(error.to_string()))?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        let why = String::from_utf8_lossy(&output.stderr);
        Err(DownloadError::Fetch(why.trim().to_string()))
    }
}

fn download(url: &str) -> Result<Vec<u8>, DownloadError> {
    let data = fetch(url)?;
    let start = &data[..data.len().min(MARK_WITHIN)];
    if !start
        .windows(CALENDAR_MARK.len())
        .any(|window| window == CALENDAR_MARK)
    {
        return Err(DownloadError::NotACalendar);
    }
    let dir = cache_dir();
    fs::DirBuilder::new()
        .recursive(true)
        .mode(PRIVATE_DIR)
        .create(&dir)?;
    let path = dir.join(calendars::cache_name(url));
    if fs::read(&path).ok().as_deref() != Some(data.as_slice()) {
        write_private(&path, &data)?;
    }
    Ok(data)
}

pub(super) fn add(url: &str) -> Result<(), AddError> {
    let have = configured();
    if have.iter().any(|calendar| calendar.url == url) {
        return Err(AddError::AlreadyAdded);
    }
    let data = download(url).map_err(|error| {
        log::warn!("calendar: adding one: {error}");
        match error {
            DownloadError::NotACalendar => AddError::NotACalendar,
            DownloadError::Fetch(_) | DownloadError::Keep(_) => AddError::Unreachable,
        }
    })?;
    let head = String::from_utf8_lossy(&data[..data.len().min(NAME_WITHIN)]);
    let added = Calendar {
        url: url.to_string(),
        color: calendars::least_used_color(&have).to_string(),
        name: calendars::name_in(&head),
    };
    let mut kept = have;
    kept.push(added);
    save(&kept).map_err(|error| {
        log::warn!("calendar: keeping the list: {error}");
        AddError::Unreachable
    })
}

pub(super) fn remove(id: &str) -> io::Result<bool> {
    let (gone, kept): (Vec<Calendar>, Vec<Calendar>) = configured()
        .into_iter()
        .partition(|calendar| calendars::cache_name(&calendar.url).trim_end_matches(".ics") == id);
    let Some(gone) = gone.first() else {
        return Ok(false);
    };
    let cached = cache_dir().join(calendars::cache_name(&gone.url));
    save(&kept)?;
    match fs::remove_file(cached) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(true),
    }
}

pub(super) fn refresh() -> Result<(), RefreshError> {
    let have = configured();
    let failed = have
        .iter()
        .filter(|calendar| match download(&calendar.url) {
            Ok(_) => false,
            Err(error) => {
                log::warn!("calendar: refresh failed: {error}");
                true
            }
        })
        .count();
    if failed > 0 && failed == have.len() {
        Err(RefreshError)
    } else {
        Ok(())
    }
}
