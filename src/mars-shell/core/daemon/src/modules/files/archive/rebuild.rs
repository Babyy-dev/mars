use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Read, Seek, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::child::{Refusal, refusal};
use super::sevenzip;
use crate::util::helper::path_from_wire;
use crate::util::helper_child::Request;
use crate::util::stop_with_core;

const SEVEN_ZIP: &str = "7z";
const TAR: &str = "bsdtar";
const SAID: &str = ".said";
const LOOK_EVERY: Duration = Duration::from_millis(250);
const PASSWORD_ASKS: usize = 3;
const NEARLY_DONE: f64 = 0.99;
const NO_FOLLOW: i32 = 0o400_000;
const PRIVATE_FILE: u32 = 0o600;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Tool {
    SevenZip,
    Tar,
}

impl Tool {
    #[must_use]
    pub(crate) fn for_format(format: &str) -> Option<Tool> {
        let format = format.to_ascii_lowercase();
        if format.contains("zip") {
            Some(Tool::SevenZip)
        } else if format.contains("tar") || format.contains("pax") {
            Some(Tool::Tar)
        } else {
            None
        }
    }

    #[must_use]
    pub(crate) fn for_type(mime_type: &str) -> Option<Tool> {
        match mime_type {
            "application/zip" | "application/x-7z-compressed" => Some(Tool::SevenZip),
            tar if tar == "application/x-tar" || tar.ends_with("-compressed-tar") => {
                Some(Tool::Tar)
            }
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Print {
    pub device: u64,
    pub inode: u64,
    pub size: u64,
    pub modified: (i64, i64),
}

impl Print {
    #[must_use]
    pub(crate) fn of(stat: &rustix::fs::Stat) -> Print {
        Print {
            device: stat.st_dev,
            inode: stat.st_ino,
            size: u64::try_from(stat.st_size).unwrap_or(0),
            modified: (
                stat.st_mtime,
                i64::try_from(stat.st_mtime_nsec).unwrap_or(0),
            ),
        }
    }

    fn of_metadata(metadata: &fs::Metadata) -> Print {
        Print {
            device: metadata.dev(),
            inode: metadata.ino(),
            size: metadata.size(),
            modified: (metadata.mtime(), metadata.mtime_nsec()),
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
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Plan {
    pub tool: Tool,
    pub print: Print,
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
    if Print::of_metadata(&source.metadata()?) != plan.print {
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
    match plan.tool {
        Tool::SevenZip => with_seven_zip(&watch, &mut source, &archive, &plan),
        Tool::Tar => with_tar(&watch, source, &plan),
    }
}

fn with_seven_zip(
    watch: &Watch<'_>,
    source: &mut File,
    archive: &Path,
    plan: &Plan,
) -> Result<(), Refusal> {
    let copy = watch.work.join(&plan.output);
    let mut target = File::options()
        .write(true)
        .create_new(true)
        .mode(PRIVATE_FILE)
        .open(&copy)?;
    io::copy(source, &mut target)?;
    drop(target);
    let zip = !sevenzip::is_seven_zip(archive);
    let changes = &plan.changes;
    let renames: Vec<OsString> = changes
        .renames
        .iter()
        .flat_map(|(from, to)| [OsString::from(from), OsString::from(to)])
        .collect();
    let removes: Vec<OsString> = changes.removes.iter().map(OsString::from).collect();
    let adds: Vec<OsString> = changes.adds.iter().map(OsString::from).collect();
    let passes = [("d", removes), ("rn", renames), ("a", adds)];
    let count = passes.iter().filter(|(_, names)| !names.is_empty()).count();
    for (done, (verb, names)) in passes
        .into_iter()
        .filter(|(_, names)| !names.is_empty())
        .enumerate()
    {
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
        command.arg("--").arg(&copy).args(names);
        let share = Share { done, count };
        watch.ran(command, Input::Password(plan.password.as_deref()), share)?;
    }
    Ok(())
}

fn with_tar(watch: &Watch<'_>, mut source: File, plan: &Plan) -> Result<(), Refusal> {
    let filter = filter_of(&mut source)?;
    source.rewind()?;
    let mut command = Command::new(TAR);
    command
        .arg("-c")
        .arg("-f")
        .arg(watch.work.join(&plan.output));
    command.args(filter);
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
    watch.ran(command, Input::Archive(source), Share { done: 0, count: 1 })
}

fn filter_of(source: &mut File) -> Result<&'static [&'static str], Refusal> {
    let mut start = [0_u8; 6];
    let read = source.read(&mut start)?;
    let start = &start[..read];
    let found: &[&str] = if start.starts_with(&[0x1f, 0x8b]) {
        &["-z"]
    } else if start.starts_with(b"BZh") {
        &["-j"]
    } else if start.starts_with(&[0xfd, b'7', b'z', b'X', b'Z', 0]) {
        &["-J", "--options", "xz:threads=0"]
    } else if start.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
        &["--zstd", "--options", "zstd:threads=0"]
    } else if start.starts_with(&[0x04, 0x22, 0x4d, 0x18]) {
        &["--lz4"]
    } else if start.starts_with(&[0x1f, 0x9d]) {
        &["-Z"]
    } else if start.starts_with(b"LZIP") {
        &["--lzip"]
    } else if start.starts_with(&[0x5d, 0, 0]) {
        &["--lzma"]
    } else {
        &[]
    };
    Ok(found)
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
            &format!("\\1{}\\2", replaced(to)),
            "S",
        ));
    }
    if !changes.adds.is_empty() {
        let staged = format!("^{}\\(/.*\\)*$", literal(staged));
        rules.push(rule(&staged, "\\1", "HS"));
    }
    rules
}

fn pattern_of(name: &str) -> String {
    format!("^\\(\\./\\)*{}\\(/.*\\)*$", literal(name))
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
            self.request
                .note(json!({"fraction": share.fraction(grown, self.expected)}));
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
    #[expect(
        clippy::cast_precision_loss,
        reason = "a progress fraction needs no more than f64's 52 bits"
    )]
    fn fraction(self, grown: u64, expected: u64) -> f64 {
        let within = (grown as f64 / expected as f64).min(NEARLY_DONE);
        (self.done as f64 + within) / self.count.max(1) as f64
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
        "archive": crate::util::helper::wire_path(archive),
        "work": crate::util::helper::wire_path(work),
        "plan": plan,
    })
}
