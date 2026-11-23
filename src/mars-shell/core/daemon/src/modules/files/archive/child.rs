use std::ffi::{CStr, CString, OsStr};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::names::{Legacy, shown_path};
use super::sevenzip;
use super::unlocked::Identity;
use crate::util::helper::{path_from_wire, wire_path};
use crate::util::helper_child::Request;
use crate::util::libarchive::{
    ArchiveError, DiskWriter, EXTRACT_SAFELY, EntryKind, Header, Libarchive, Reader, c_text,
};

const ENTRIES_PER_NOTE: usize = 2_000;
const NOTE_EVERY: Duration = Duration::from_millis(250);
const COPY_BYTES: usize = 256 * 1024;
const SEVEN_ZIP: &str = "7-Zip";

#[derive(Debug)]
pub(super) struct Refusal {
    pub code: &'static str,
    pub msg: String,
}

impl From<ArchiveError> for Refusal {
    fn from(error: ArchiveError) -> Refusal {
        Refusal {
            code: if error.needs_password {
                "encrypted"
            } else {
                "unreadable"
            },
            msg: error.message,
        }
    }
}

impl From<std::io::Error> for Refusal {
    fn from(error: std::io::Error) -> Refusal {
        refusal("failed", error.to_string())
    }
}

pub(super) fn refusal(code: &'static str, msg: impl Into<String>) -> Refusal {
    Refusal {
        code,
        msg: msg.into(),
    }
}

fn answered(request: Request, outcome: Result<Value, Refusal>) {
    match outcome {
        Ok(body) => request.done(body),
        Err(refused) => request.fail(refused.code, &refused.msg),
    }
}

fn archive_arg(args: &Value) -> Result<CString, Refusal> {
    path_from_wire(&args["archive"])
        .and_then(|path| CString::new(path.into_os_string().into_vec()).ok())
        .ok_or_else(|| refusal("bad_request", "archive: a path"))
}

fn password_arg(args: &Value) -> Option<CString> {
    args["password"]
        .as_str()
        .and_then(|text| CString::new(text).ok())
}

fn loaded() -> Result<Libarchive, Refusal> {
    Libarchive::load().map_err(|error| refusal("missing", error.to_string()))
}

pub(crate) fn list(request: Request) {
    let outcome = listed(&request);
    answered(request, outcome);
}

fn listed(request: &Request) -> Result<Value, Refusal> {
    let archive = archive_arg(&request.args)?;
    let path = Path::new(OsStr::from_bytes(archive.as_bytes()));
    let identity = Identity::of_file(path).ok();
    let mut body = match (
        read_listing(request, &archive),
        request.args["password"].as_str(),
    ) {
        (Err(refused), Some(password))
            if refused.code == "encrypted" && sevenzip::is_seven_zip(path) =>
        {
            let entries = sevenzip::listed(path, password)?;
            let count = entries.len();
            request.note(json!({"entries": entries, "fraction": 1.0, "format": SEVEN_ZIP}));
            json!({"format": SEVEN_ZIP, "count": count})
        }
        (outcome, _) => outcome?,
    };
    body["identity"] = json!(identity);
    Ok(body)
}

fn read_listing(request: &Request, archive: &CStr) -> Result<Value, Refusal> {
    let file_size =
        std::fs::metadata(OsStr::from_bytes(archive.to_bytes())).map_or(0, |meta| meta.len());
    let lib = loaded()?;
    let password = password_arg(&request.args);
    let mut reader = Reader::open(&lib, archive, password.as_deref())?;
    let mut batch = Vec::new();
    let mut count = 0_usize;
    let mut noted_at = Instant::now();
    while let Some(header) = reader.next()? {
        batch.push(entry_json(&header));
        count += 1;
        if batch.len() == ENTRIES_PER_NOTE || noted_at.elapsed() >= NOTE_EVERY {
            let fraction = fraction_of(reader.consumed(), file_size);
            request.note(json!({"entries": std::mem::take(&mut batch), "fraction": fraction, "format": reader.format()}));
            noted_at = Instant::now();
        }
    }
    request.note(json!({"entries": batch, "fraction": 1.0, "format": reader.format()}));
    Ok(json!({"format": reader.format(), "count": count}))
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a progress fraction needs no more than f64's 52 bits"
)]
fn fraction_of(done: u64, total: u64) -> f64 {
    if total == 0 {
        return 0.0;
    }
    (done as f64 / total as f64).min(1.0)
}

fn entry_json(header: &Header) -> Value {
    let kind = match &header.kind {
        EntryKind::File | EntryKind::HardLink(_) => "file",
        EntryKind::Folder => "folder",
        EntryKind::Link(_) => "link",
        EntryKind::Other => "other",
    };
    let modified_ms = i64::try_from(header.modified_ns / 1_000_000).unwrap_or(0);
    let name = wire_path(Path::new(OsStr::from_bytes(&header.name)));
    json!([name, kind, header.size, modified_ms, header.encrypted])
}

pub(super) struct Picks {
    pub inner: Vec<String>,
    pub strip: String,
}

impl Picks {
    fn of(args: &Value) -> Picks {
        let texts = |value: &Value| -> Vec<String> {
            value
                .as_array()
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default()
        };
        Picks {
            inner: texts(&args["picks"]),
            strip: args["strip"].as_str().unwrap_or_default().to_string(),
        }
    }

    fn wants(&self, shown: &str) -> bool {
        self.inner.is_empty()
            || self.inner.iter().any(|pick| {
                shown == pick
                    || shown
                        .strip_prefix(pick.as_str())
                        .is_some_and(|rest| rest.starts_with('/'))
            })
    }

    pub(super) fn landing(&self, shown: &str) -> Option<String> {
        if self.strip.is_empty() {
            return Some(shown.to_string());
        }
        shown
            .strip_prefix(self.strip.as_str())
            .and_then(|rest| rest.strip_prefix('/'))
            .map(str::to_string)
    }
}

struct Budget {
    limit: u64,
    written: u64,
}

impl Budget {
    fn admits(&self, header: &Header) -> Result<(), Refusal> {
        if header
            .size
            .is_some_and(|declared| self.written.saturating_add(declared) > self.limit)
        {
            return Err(refusal("bomb", "The archive unpacks to more than it says"));
        }
        Ok(())
    }
}

pub(crate) fn extract(request: Request) {
    let outcome = extracted(&request);
    answered(request, outcome);
}

fn extracted(request: &Request) -> Result<Value, Refusal> {
    let args = &request.args;
    let archive = archive_arg(args)?;
    std::env::set_current_dir(
        path_from_wire(&args["into"]).ok_or_else(|| refusal("bad_request", "into: a folder"))?,
    )?;
    let picks = Picks::of(args);
    let budget = Budget {
        limit: args["limit"].as_u64().unwrap_or(u64::MAX),
        written: 0,
    };
    if let Some(done) = by_the_tool(args, &archive, &picks, budget.limit) {
        return done;
    }
    library_extracted(request, &archive, &picks, budget)
}

fn library_extracted(
    request: &Request,
    archive: &CStr,
    picks: &Picks,
    mut budget: Budget,
) -> Result<Value, Refusal> {
    let lib = loaded()?;
    let mut reader = Reader::open(&lib, archive, password_arg(&request.args).as_deref())?;
    let legacy = Legacy::for_format(&reader.format());
    let mut writer = DiskWriter::new(&lib, EXTRACT_SAFELY)?;
    let mut entries = 0_u64;
    let mut refused = 0_u64;
    let mut noted_at = Instant::now();
    let mut buffer = vec![0_u8; COPY_BYTES];
    while let Some(header) = reader.next()? {
        let Some(shown) = shown_path(&header.name, legacy)
            .filter(|shown| !shown.is_empty() && picks.wants(shown))
        else {
            continue;
        };
        let Some(landing) = picks.landing(&shown) else {
            continue;
        };
        let hard_link = match &header.kind {
            EntryKind::HardLink(target) => match shown_path(target, legacy)
                .filter(|target| picks.wants(target))
                .and_then(|target| picks.landing(&target))
            {
                Some(target) => Some(target),
                None => continue,
            },
            _ => None,
        };
        let (Some(landing), hard_link) = (
            c_text(landing.as_bytes()),
            hard_link.and_then(|target| c_text(target.as_bytes())),
        ) else {
            continue;
        };
        budget.admits(&header)?;
        reader.rename_entry(&landing, hard_link.as_deref());
        if !writer.begin(&reader)? {
            refused += 1;
            continue;
        }
        if header.kind == EntryKind::File {
            copied(&mut reader, &mut writer, &header, &mut budget, &mut buffer)?;
        }
        writer.finish()?;
        entries += 1;
        if noted_at.elapsed() >= NOTE_EVERY {
            request.note(json!({"bytes": budget.written, "entries": entries}));
            noted_at = Instant::now();
        }
    }
    Ok(json!({"bytes": budget.written, "entries": entries, "refused": refused}))
}

fn by_the_tool(
    args: &Value,
    archive: &CStr,
    picks: &Picks,
    limit: u64,
) -> Option<Result<Value, Refusal>> {
    let password = args["password"].as_str()?;
    let path = Path::new(OsStr::from_bytes(archive.to_bytes()));
    sevenzip::is_seven_zip(path).then(|| sevenzip::extracted(path, password, picks, limit))
}

fn copied(
    reader: &mut Reader<'_>,
    writer: &mut DiskWriter<'_>,
    header: &Header,
    budget: &mut Budget,
    buffer: &mut [u8],
) -> Result<(), Refusal> {
    let mut entry_bytes = 0_u64;
    loop {
        let read = reader.read(buffer).map_err(|error| {
            if header.encrypted {
                refusal("encrypted", error.message)
            } else {
                Refusal::from(error)
            }
        })?;
        if read == 0 {
            return Ok(());
        }
        entry_bytes += read as u64;
        budget.written += read as u64;
        if header.size.is_some_and(|declared| entry_bytes > declared)
            || budget.written > budget.limit
        {
            return Err(refusal("bomb", "The archive unpacks to more than it says"));
        }
        writer.write(&buffer[..read])?;
    }
}
