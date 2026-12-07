use std::collections::HashSet;
use std::ffi::{CStr, CString, OsStr};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::Path;
use std::time::Instant;

use serde_json::{Value, json};

use super::names::{Legacy, is_within, shown_path};
use super::note::{ArchiveNote, NOTE_EVERY, Ticker, fraction_of};
use super::rebuild::Tool;
use super::sevenzip;
use crate::util::fingerprint::Fingerprint;
use crate::util::helper_child::Request;
use crate::util::libarchive::{
    ArchiveError, DiskWriter, EXTRACT_SAFELY, EntryKind, Header, Libarchive, Reader, c_text,
};
use crate::util::wire_path::{path_from_wire, wire_path};

const ENTRIES_PER_NOTE: usize = 2_000;
const COPY_BYTES: usize = 256 * 1024;
const SEVEN_ZIP: &str = "7-Zip";
const FULL_DISK_WORDS: [&str; 2] = ["No space left", "Disk quota exceeded"];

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

pub(super) fn says_disk_full(said: &str) -> bool {
    FULL_DISK_WORDS.iter().any(|words| said.contains(words))
}

pub(super) fn tool_refusal(said: &str, otherwise: &str) -> Refusal {
    if said.to_lowercase().contains("wrong password") {
        return refusal("encrypted", "The password doesn't open it");
    }
    if says_disk_full(said) {
        return refusal("no_space", "The disk is full");
    }
    let last = said.lines().rev().find(|line| !line.trim().is_empty());
    refusal("failed", last.unwrap_or(otherwise).trim())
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
    let identity = Fingerprint::read_through_links(path).ok();
    let mut body = match (
        read_listing(request, &archive),
        request.args["password"].as_str(),
    ) {
        (Err(refused), Some(password))
            if refused.code == "encrypted" && sevenzip::is_seven_zip(path) =>
        {
            let entries = sevenzip::listed(path, password)?;
            let count = entries.len();
            let note = ArchiveNote {
                fraction: 1.0,
                entries,
                format: SEVEN_ZIP.to_string(),
            };
            request.note(note.wire());
            json!({
                "format": SEVEN_ZIP,
                "count": count,
                "tool": Tool::SevenZip,
                "header_encrypted": true,
            })
        }
        (outcome, _) => outcome?,
    };
    body["identity"] = json!(identity);
    if Tool::is_signed_package(path) {
        body["tool"] = Value::Null;
    }
    Ok(body)
}

fn size_of(archive: &CStr) -> u64 {
    std::fs::metadata(OsStr::from_bytes(archive.to_bytes())).map_or(0, |meta| meta.len())
}

fn read_listing(request: &Request, archive: &CStr) -> Result<Value, Refusal> {
    let file_size = size_of(archive);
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
            let note = ArchiveNote {
                fraction: fraction_of(reader.consumed(), file_size),
                entries: std::mem::take(&mut batch),
                format: reader.format(),
            };
            request.note(note.wire());
            noted_at = Instant::now();
        }
    }
    let last = ArchiveNote {
        fraction: 1.0,
        entries: batch,
        format: reader.format(),
    };
    request.note(last.wire());
    Ok(json!({
        "format": reader.format(),
        "count": count,
        "tool": Tool::writing(reader.format_code(), &reader.filter_codes()),
    }))
}

pub(super) fn shown_names(
    archive: &Path,
    password: Option<&str>,
    noted: &mut dyn FnMut(f64),
) -> Result<HashSet<String>, Refusal> {
    let read = names_read(archive, password, noted);
    let (format, raw_names) = match (read, password) {
        (Err(refused), Some(password))
            if refused.code == "encrypted" && sevenzip::is_seven_zip(archive) =>
        {
            let entries = sevenzip::listed(archive, password)?;
            let names = entries
                .iter()
                .filter_map(|entry| path_from_wire(&entry[0]))
                .map(|path| path.into_os_string().into_vec())
                .collect();
            (SEVEN_ZIP.to_string(), names)
        }
        (read, _) => read?,
    };
    let legacy = Legacy::for_format(&format);
    let mut present = HashSet::new();
    for shown in raw_names.iter().filter_map(|raw| shown_path(raw, legacy)) {
        let mut at = shown.len();
        while present.insert(shown[..at].to_string()) {
            let Some(slash) = shown[..at].rfind('/') else {
                break;
            };
            at = slash;
        }
    }
    Ok(present)
}

fn names_read(
    archive: &Path,
    password: Option<&str>,
    noted: &mut dyn FnMut(f64),
) -> Result<(String, Vec<Vec<u8>>), Refusal> {
    let path = CString::new(archive.as_os_str().as_bytes())
        .map_err(|_| refusal("bad_request", "archive: a path"))?;
    let password = password.and_then(|text| CString::new(text).ok());
    let file_size = size_of(&path);
    let lib = loaded()?;
    let mut reader = Reader::open(&lib, &path, password.as_deref())?;
    let mut ticker = Ticker::new();
    let mut names = Vec::new();
    while let Some(header) = reader.next()? {
        names.push(header.name);
        let fraction = fraction_of(reader.consumed(), file_size);
        if ticker.due(fraction) {
            noted(fraction);
        }
    }
    Ok((reader.format(), names))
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
        self.inner.is_empty() || self.inner.iter().any(|pick| is_within(shown, pick))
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
    let done = match by_the_tool(request, &archive, &picks, budget.limit) {
        Some(done) => done,
        None => library_extracted(request, &archive, &picks, budget),
    }?;
    request.note(ArchiveNote::progress(1.0).wire());
    Ok(done)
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
    let mut unpacking = Unpacking {
        request,
        archive_size: size_of(archive),
        ticker: Ticker::new(),
        buffer: vec![0_u8; COPY_BYTES],
    };
    while let Some(header) = reader.next()? {
        unpacking.tick(&reader);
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
            unpacking.copied(&mut reader, &mut writer, &header, &mut budget)?;
        }
        writer.finish()?;
        entries += 1;
    }
    Ok(json!({"bytes": budget.written, "entries": entries, "refused": refused}))
}

fn by_the_tool(
    request: &Request,
    archive: &CStr,
    picks: &Picks,
    limit: u64,
) -> Option<Result<Value, Refusal>> {
    let password = request.args["password"].as_str()?;
    let path = Path::new(OsStr::from_bytes(archive.to_bytes()));
    sevenzip::is_seven_zip(path).then(|| {
        let mut ticker = Ticker::new();
        let mut noted = |fraction| {
            if ticker.due(fraction) {
                request.note(ArchiveNote::progress(fraction).wire());
            }
        };
        sevenzip::extracted(path, password, picks, limit, &mut noted)
    })
}

struct Unpacking<'request> {
    request: &'request Request,
    archive_size: u64,
    ticker: Ticker,
    buffer: Vec<u8>,
}

impl Unpacking<'_> {
    fn tick(&mut self, reader: &Reader<'_>) {
        let fraction = fraction_of(reader.consumed(), self.archive_size);
        if self.ticker.due(fraction) {
            self.request.note(ArchiveNote::progress(fraction).wire());
        }
    }

    fn copied(
        &mut self,
        reader: &mut Reader<'_>,
        writer: &mut DiskWriter<'_>,
        header: &Header,
        budget: &mut Budget,
    ) -> Result<(), Refusal> {
        let mut entry_bytes = 0_u64;
        loop {
            let read = reader.read(&mut self.buffer).map_err(|error| {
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
            writer.write(&self.buffer[..read])?;
            self.tick(reader);
        }
    }
}
