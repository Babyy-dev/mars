use std::collections::HashSet;
use std::ffi::{OsString, c_int};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::child::{self, Refusal, refusal};
use super::names::{Spelling, overlap};
use super::note::{ArchiveNote, Ticker, fraction_of};
use super::sevenzip;
use crate::util::fingerprint::Fingerprint;
use crate::util::helper_child::Request;
use crate::util::stop_with_core;
use crate::util::wire_path::{path_from_wire, wire_path};

const SEVEN_ZIP: &str = "7z";
const SIGNED_PACKAGES: &[&str] = &["apk", "jar", "xpi", "ipa", "aab"];
const TAR: &str = "bsdtar";
const SAID: &str = ".said";
const LOOK_EVERY: Duration = Duration::from_millis(250);
const PASSWORD_ASKS: usize = 3;
const NEARLY_DONE: f64 = 0.99;
const NO_FOLLOW: i32 = 0o400_000;
const PRIVATE_FILE: u32 = 0o600;
const COPY_BYTES: u64 = 16 * 1024 * 1024;
const FORMAT_FAMILY: c_int = 0xff_0000;
const TAR_FORMATS: c_int = 0x3_0000;
const ZIP_FORMATS: c_int = 0x5_0000;
const SEVEN_ZIP_FORMATS: c_int = 0xe_0000;
const NO_FILTER: c_int = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Tool {
    SevenZip,
    Tar(Compression),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Compression {
    None,
    Gzip,
    Bzip2,
    Compress,
    Lzma,
    Xz,
    Lzip,
    Lz4,
    Zstd,
}

impl Tool {
    #[must_use]
    pub(crate) fn writing(format_code: c_int, filter_codes: &[c_int]) -> Option<Tool> {
        let filters: Vec<c_int> = filter_codes
            .iter()
            .copied()
            .filter(|&code| code != NO_FILTER)
            .collect();
        match (format_code & FORMAT_FAMILY, filters.as_slice()) {
            (ZIP_FORMATS | SEVEN_ZIP_FORMATS, []) => Some(Tool::SevenZip),
            (TAR_FORMATS, []) => Some(Tool::Tar(Compression::None)),
            (TAR_FORMATS, [code]) => Compression::of(*code).map(Tool::Tar),
            _ => None,
        }
    }

    #[must_use]
    pub(crate) fn is_signed_package(archive: &Path) -> bool {
        archive
            .extension()
            .and_then(|suffix| suffix.to_str())
            .is_some_and(|suffix| {
                SIGNED_PACKAGES
                    .iter()
                    .any(|signed| signed.eq_ignore_ascii_case(suffix))
            })
    }

    #[must_use]
    pub(crate) fn listed_in(done: &Value) -> Option<Tool> {
        serde_json::from_value(done["tool"].clone()).unwrap_or(None)
    }

    #[must_use]
    pub(crate) fn matches_names(self, spelling: Spelling) -> bool {
        match self {
            Tool::SevenZip => spelling == Spelling::AsShown,
            Tool::Tar(_) => spelling != Spelling::Altered,
        }
    }
}

impl Compression {
    fn of(filter_code: c_int) -> Option<Compression> {
        Some(match filter_code {
            1 => Compression::Gzip,
            2 => Compression::Bzip2,
            3 => Compression::Compress,
            5 => Compression::Lzma,
            6 => Compression::Xz,
            9 => Compression::Lzip,
            13 => Compression::Lz4,
            14 => Compression::Zstd,
            _ => return None,
        })
    }

    fn switches(self) -> &'static [&'static str] {
        match self {
            Compression::None => &[],
            Compression::Gzip => &["-z"],
            Compression::Bzip2 => &["-j"],
            Compression::Compress => &["-Z"],
            Compression::Lzma => &["--lzma"],
            Compression::Xz => &["-J", "--options", "xz:threads=0"],
            Compression::Lzip => &["--lzip"],
            Compression::Lz4 => &["--lz4"],
            Compression::Zstd => &["--zstd", "--options", "zstd:threads=0"],
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct Changes {
    pub removes: Vec<String>,
    pub renames: Vec<(String, String)>,
    pub adds: Vec<String>,
}

impl Changes {
    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.removes.is_empty() && self.renames.is_empty() && self.adds.is_empty()
    }

    #[must_use]
    pub(crate) fn missed<'changes>(
        &'changes self,
        present: &HashSet<String>,
    ) -> Option<&'changes str> {
        let added = |inner: &str| self.adds.iter().any(|add| overlap(add, inner));
        let removed = self
            .removes
            .iter()
            .map(String::as_str)
            .filter(|&name| !added(name) && present.contains(name));
        let renamed = self.renames.iter().filter_map(|(from, to)| {
            if !added(from) && present.contains(from) {
                Some(from.as_str())
            } else if present.contains(to) {
                None
            } else {
                Some(to.as_str())
            }
        });
        removed.chain(renamed).next()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Plan {
    pub tool: Tool,
    pub print: Fingerprint,
    pub output: String,
    pub staged: String,
    pub changes: Changes,
    pub password: Option<String>,
    pub header_encrypted: bool,
    pub expected: u64,
}

pub(crate) fn rebuild(request: Request) {
    let outcome = rebuilt(&request);
    match outcome {
        Ok(()) => request.done(json!({})),
        Err(refused) => request.fail(refused.code, &refused.msg),
    }
}

fn rebuilt(request: &Request) -> Result<(), Refusal> {
    let archive = path_from_wire(&request.args["archive"])
        .ok_or_else(|| refusal("bad_request", "archive: a path"))?;
    let work = path_from_wire(&request.args["work"])
        .ok_or_else(|| refusal("bad_request", "work: a folder"))?;
    let plan: Plan = serde_json::from_value(request.args["plan"].clone())
        .map_err(|error| refusal("bad_request", format!("plan: {error}")))?;
    let mut source = File::options()
        .read(true)
        .custom_flags(NO_FOLLOW)
        .open(&archive)?;
    if !Fingerprint::of_open(&source)
        .map_err(io::Error::from)?
        .unchanged(&plan.print)
    {
        return Err(refusal(
            "changed",
            "The archive changed before it could be read",
        ));
    }
    let watch = Watch {
        request,
        work: &work,
        expected: plan.expected.max(1),
    };
    let output = work.join(&plan.output);
    let checking = match plan.tool {
        Tool::SevenZip => with_seven_zip(&watch, &mut source, &output, &plan)?,
        Tool::Tar(compression) => with_tar(&watch, source, compression, &plan)?,
    };
    checked(&watch, &output, &plan, checking)
}

fn with_seven_zip(
    watch: &Watch<'_>,
    source: &mut File,
    copy: &Path,
    plan: &Plan,
) -> Result<Share, Refusal> {
    let changes = &plan.changes;
    let renames: Vec<OsString> = changes
        .renames
        .iter()
        .flat_map(|(from, to)| [OsString::from(from), OsString::from(to)])
        .collect();
    let removes: Vec<OsString> = changes.removes.iter().map(OsString::from).collect();
    let adds: Vec<OsString> = changes.adds.iter().map(OsString::from).collect();
    let passes: Vec<(&str, Vec<OsString>)> = [("d", removes), ("rn", renames), ("a", adds)]
        .into_iter()
        .filter(|(_, names)| !names.is_empty())
        .collect();
    let count = passes.len() + 2;
    watch.copied(source, copy, Share { done: 0, count })?;
    let zip = !sevenzip::is_seven_zip(copy);
    for (done, (verb, names)) in passes.into_iter().enumerate() {
        let mut command = Command::new(SEVEN_ZIP);
        command.args([verb, "-bd", "-y", "-spd", "-bso0", "-bsp0", "-sccUTF-8"]);
        if verb == "a" {
            command
                .arg("-snl")
                .current_dir(watch.work.join(&plan.staged));
            if zip && plan.password.is_some() {
                command.arg("-mem=AES256");
            }
        }
        if plan.password.is_some() {
            command.arg("-p");
        }
        if plan.header_encrypted {
            command.arg("-mhe=on");
        }
        command.arg("--").arg(copy).args(names);
        let share = Share {
            done: done + 1,
            count,
        };
        watch.ran(command, Input::Password(plan.password.as_deref()), share)?;
    }
    Ok(Share {
        done: count - 1,
        count,
    })
}

fn with_tar(
    watch: &Watch<'_>,
    source: File,
    compression: Compression,
    plan: &Plan,
) -> Result<Share, Refusal> {
    let mut command = Command::new(TAR);
    command
        .arg("-c")
        .arg("-P")
        .arg("-f")
        .arg(watch.work.join(&plan.output));
    command.args(compression.switches());
    for rule in rules(&plan.changes, &plan.staged) {
        command.arg("-s").arg(rule);
    }
    command.arg("@-");
    if !plan.changes.adds.is_empty() {
        command.arg("-C").arg(watch.work);
        for add in &plan.changes.adds {
            command.arg(format!("{}/{add}", plan.staged));
        }
    }
    watch.ran(command, Input::Archive(source), Share { done: 0, count: 2 })?;
    Ok(Share { done: 1, count: 2 })
}

fn checked(watch: &Watch<'_>, output: &Path, plan: &Plan, share: Share) -> Result<(), Refusal> {
    let present = child::shown_names(output, plan.password.as_deref(), &mut |within| {
        watch.noted(share.fraction_within(within));
    })?;
    match plan.changes.missed(&present) {
        Some(name) => Err(refusal(
            "failed",
            format!("{name} couldn't be changed in the archive, so the archive was left as it was"),
        )),
        None => Ok(()),
    }
}

#[must_use]
pub(crate) fn rules(changes: &Changes, staged: &str) -> Vec<String> {
    let mut rules = Vec::new();
    for name in &changes.removes {
        rules.push(rule(&pattern_of(name), "", "HS"));
    }
    for (from, to) in &changes.renames {
        rules.push(rule(
            &pattern_of(from),
            &format!("\\1{}\\3", replaced(to)),
            "S",
        ));
    }
    if !changes.adds.is_empty() {
        let staged = format!("^{}/\\(.*\\)$", literal(staged));
        rules.push(rule(&staged, "\\1", "HS"));
    }
    rules
}

fn pattern_of(name: &str) -> String {
    format!("^\\(/*\\(\\./\\)*\\){}\\(/.*\\)*$", literal(name))
}

fn rule(pattern: &str, replacement: &str, flags: &str) -> String {
    let delimiter = [',', '|', '#', '%', '!', ':', ';', '=', '\u{1}']
        .into_iter()
        .find(|candidate| !pattern.contains(*candidate) && !replacement.contains(*candidate))
        .unwrap_or('\u{2}');
    format!("{delimiter}{pattern}{delimiter}{replacement}{delimiter}{flags}")
}

fn literal(name: &str) -> String {
    let mut escaped = String::with_capacity(name.len());
    for character in name.chars() {
        if "\\.[]*^$".contains(character) {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

fn replaced(name: &str) -> String {
    let mut escaped = String::with_capacity(name.len());
    for character in name.chars() {
        if character == '\\' || character == '~' {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

struct Watch<'run> {
    request: &'run Request,
    work: &'run Path,
    expected: u64,
}

enum Input<'password> {
    Password(Option<&'password str>),
    Archive(File),
}

#[derive(Clone, Copy)]
struct Share {
    done: usize,
    count: usize,
}

impl Watch<'_> {
    fn noted(&self, fraction: f64) {
        self.request.note(ArchiveNote::progress(fraction).wire());
    }

    fn copied(&self, source: &mut File, copy: &Path, share: Share) -> Result<(), Refusal> {
        let size = source.metadata()?.len();
        let mut target = File::options()
            .write(true)
            .create_new(true)
            .mode(PRIVATE_FILE)
            .open(copy)?;
        let mut ticker = Ticker::new();
        let mut done = 0;
        loop {
            let copied = io::copy(&mut Read::take(&mut *source, COPY_BYTES), &mut target).map_err(
                |error| match error.kind() {
                    io::ErrorKind::StorageFull => refusal("no_space", "The disk is full"),
                    _ => Refusal::from(error),
                },
            )?;
            if copied == 0 {
                return Ok(());
            }
            done += copied;
            let fraction = share.fraction(done, size);
            if ticker.due(fraction) {
                self.noted(fraction);
            }
        }
    }

    fn ran(&self, mut command: Command, input: Input<'_>, share: Share) -> Result<(), Refusal> {
        let said = self.work.join(SAID);
        command
            .stdout(Stdio::null())
            .stderr(File::create(&said)?)
            .env("LC_ALL", "C.UTF-8");
        stop_with_core(&mut command);
        let password = match input {
            Input::Archive(file) => {
                command.stdin(file);
                None
            }
            Input::Password(Some(password)) => {
                command.stdin(Stdio::piped());
                Some(password)
            }
            Input::Password(None) => {
                command.stdin(Stdio::null());
                None
            }
        };
        let program = command.get_program().to_string_lossy().into_owned();
        let mut child = command
            .spawn()
            .map_err(|error| refusal("missing", format!("{program}: {error}")))?;
        if let (Some(password), Some(mut stdin)) = (password, child.stdin.take()) {
            for _ in 0..PASSWORD_ASKS {
                if writeln!(stdin, "{password}").is_err() {
                    break;
                }
            }
        }
        let base = self.written();
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break status;
            }
            std::thread::sleep(LOOK_EVERY);
            let grown = self.written().saturating_sub(base);
            self.noted(share.fraction(grown, self.expected));
        };
        let outcome = finished(status, &said);
        fs::remove_file(&said).ok();
        outcome
    }

    fn written(&self) -> u64 {
        let Ok(entries) = fs::read_dir(self.work) else {
            return 0;
        };
        entries
            .flatten()
            .filter(|entry| entry.file_name() != SAID)
            .filter_map(|entry| entry.metadata().ok())
            .filter(fs::Metadata::is_file)
            .map(|metadata| metadata.len())
            .sum()
    }
}

impl Share {
    fn fraction(self, done: u64, total: u64) -> f64 {
        self.fraction_within(fraction_of(done, total))
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "a share count is a handful of passes"
    )]
    fn fraction_within(self, within: f64) -> f64 {
        (self.done as f64 + within.min(NEARLY_DONE)) / self.count.max(1) as f64
    }
}

fn finished(status: ExitStatus, said: &Path) -> Result<(), Refusal> {
    if status.success() {
        return Ok(());
    }
    let text = fs::read_to_string(said).unwrap_or_default();
    if text.to_lowercase().contains("wrong password") {
        return Err(refusal("encrypted", "The password doesn't open it"));
    }
    if text.contains("No space left") {
        return Err(refusal("no_space", "The disk is full"));
    }
    let last = text.lines().rev().find(|line| !line.trim().is_empty());
    Err(refusal(
        "failed",
        last.unwrap_or("The archive couldn't be rewritten").trim(),
    ))
}

#[must_use]
pub(crate) fn wire_args(archive: &Path, work: &Path, plan: &Plan) -> Value {
    json!({
        "archive": wire_path(archive),
        "work": wire_path(work),
        "plan": plan,
    })
}
