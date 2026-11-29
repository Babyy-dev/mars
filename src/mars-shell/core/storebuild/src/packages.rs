use std::collections::HashMap;
use std::io;
use std::io::BufReader;
use std::io::Read;
use std::ops::Range;
use std::time::Duration;
use std::time::SystemTime;

use flate2::bufread::MultiGzDecoder;
use serde::Deserialize;

const TAR_BLOCK: usize = 512;
const TAR_NAME: Range<usize> = 0..100;
const TAR_SIZE: Range<usize> = 124..136;
const TAR_KIND: usize = 156;
const TAR_MAGIC: Range<usize> = 257..262;
const TAR_PREFIX: Range<usize> = 345..500;
const USTAR_MAGIC: &[u8] = b"ustar";
const REGULAR_FILE_KINDS: [u8; 2] = [b'0', 0];
const DESC_FILE: &str = "/desc";
const OCTAL: u32 = 8;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Repo {
    Core,
    Extra,
    Multilib,
}

impl Repo {
    pub(crate) const ALL: [Repo; 3] = [Repo::Core, Repo::Extra, Repo::Multilib];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Repo::Core => "core",
            Repo::Extra => "extra",
            Repo::Multilib => "multilib",
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub(crate) struct RepoPackage {
    pub(crate) name: String,
    pub(crate) version: String,
    pub(crate) description: String,
    pub(crate) url: String,
    pub(crate) provides: Vec<String>,
    pub(crate) built: SystemTime,
}

#[derive(Clone, PartialEq, Debug)]
pub(crate) struct AurPackage {
    pub(crate) name: String,
    pub(crate) base: String,
    pub(crate) version: String,
    pub(crate) description: String,
    pub(crate) url: String,
    pub(crate) votes: u32,
    pub(crate) popularity: f64,
    pub(crate) out_of_date: bool,
    pub(crate) last_modified: SystemTime,
    pub(crate) provides: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum PackagesError {
    #[error("reading the archive: {0}")]
    Read(#[from] io::Error),
    #[error("a tar entry has an unreadable size")]
    EntrySize,
    #[error("{entry} has no readable %{field}%")]
    UnreadableField { entry: String, field: &'static str },
    #[error("reading the AUR list: {0}")]
    Json(#[from] serde_json::Error),
}

pub(crate) fn repo_packages(gzipped_db: &[u8]) -> Result<Vec<RepoPackage>, PackagesError> {
    let mut packages = Vec::new();
    tar_files(
        gzipped_db,
        |path| path.ends_with(DESC_FILE),
        |path, body| {
            packages.push(package_from_desc(&String::from_utf8_lossy(&body), path)?);
            Ok(())
        },
    )?;
    Ok(packages)
}

pub(crate) fn tar_files(
    gzipped: &[u8],
    wanted: impl Fn(&str) -> bool,
    mut take: impl FnMut(&str, Vec<u8>) -> Result<(), PackagesError>,
) -> Result<(), PackagesError> {
    let mut archive = MultiGzDecoder::new(gzipped);
    let mut header = [0; TAR_BLOCK];
    loop {
        archive.read_exact(&mut header)?;
        if header.iter().all(|&byte| byte == 0) {
            return Ok(());
        }
        let size = entry_size(&header)?;
        let padded = size.div_ceil(TAR_BLOCK) * TAR_BLOCK;
        let path = entry_path(&header);
        if !REGULAR_FILE_KINDS.contains(&header[TAR_KIND]) || !wanted(&path) {
            io::copy(&mut (&mut archive).take(widen(padded)), &mut io::sink())?;
            continue;
        }
        let mut body = vec![0; padded];
        archive.read_exact(&mut body)?;
        body.truncate(size);
        take(&path, body)?;
    }
}

fn widen(length: usize) -> u64 {
    u64::try_from(length).expect("a tar entry length fits in u64")
}

fn entry_size(header: &[u8; TAR_BLOCK]) -> Result<usize, PackagesError> {
    let digits = text_field(&header[TAR_SIZE]);
    let size = u64::from_str_radix(digits.trim(), OCTAL).map_err(|_| PackagesError::EntrySize)?;
    usize::try_from(size).map_err(|_| PackagesError::EntrySize)
}

fn entry_path(header: &[u8; TAR_BLOCK]) -> String {
    let name = text_field(&header[TAR_NAME]);
    let prefix = text_field(&header[TAR_PREFIX]);
    if &header[TAR_MAGIC] != USTAR_MAGIC || prefix.is_empty() {
        return name;
    }
    format!("{prefix}/{name}")
}

fn text_field(field: &[u8]) -> String {
    let end = field
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(field.len());
    String::from_utf8_lossy(&field[..end]).into_owned()
}

fn package_from_desc(desc: &str, entry: &str) -> Result<RepoPackage, PackagesError> {
    let mut fields: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut key = "";
    for line in desc.lines() {
        if let Some(name) = line
            .strip_prefix('%')
            .and_then(|line| line.strip_suffix('%'))
        {
            key = name;
        } else if !line.is_empty() {
            fields.entry(key).or_default().push(line);
        }
    }
    let first = |field: &'static str| {
        fields
            .get(field)
            .and_then(|values| values.first())
            .map(|&value| value.to_owned())
    };
    let required = |field: &'static str| {
        first(field).ok_or_else(|| PackagesError::UnreadableField {
            entry: entry.to_owned(),
            field,
        })
    };
    let name = required("NAME")?;
    let built_seconds: u64 =
        required("BUILDDATE")?
            .parse()
            .map_err(|_| PackagesError::UnreadableField {
                entry: entry.to_owned(),
                field: "BUILDDATE",
            })?;
    Ok(RepoPackage {
        version: required("VERSION")?,
        description: first("DESC").unwrap_or_default(),
        url: first("URL").unwrap_or_default(),
        provides: fields
            .get("PROVIDES")
            .map(|values| values.iter().map(|&value| value.to_owned()).collect())
            .unwrap_or_default(),
        built: SystemTime::UNIX_EPOCH + Duration::from_secs(built_seconds),
        name,
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct AurRecord {
    name: String,
    package_base: String,
    version: String,
    description: Option<String>,
    #[serde(rename = "URL")]
    url: Option<String>,
    num_votes: u32,
    popularity: f64,
    out_of_date: Option<i64>,
    last_modified: i64,
    provides: Option<Vec<String>>,
}

impl From<AurRecord> for AurPackage {
    fn from(record: AurRecord) -> AurPackage {
        AurPackage {
            name: record.name,
            base: record.package_base,
            version: record.version,
            description: record.description.unwrap_or_default(),
            url: record.url.unwrap_or_default(),
            votes: record.num_votes,
            popularity: record.popularity,
            out_of_date: record.out_of_date.is_some(),
            last_modified: SystemTime::UNIX_EPOCH
                + Duration::from_secs(record.last_modified.max(0).unsigned_abs()),
            provides: record.provides.unwrap_or_default(),
        }
    }
}

pub(crate) fn aur_packages(gzipped_json: &[u8]) -> Result<Vec<AurPackage>, PackagesError> {
    let records: Vec<AurRecord> =
        serde_json::from_reader(BufReader::new(MultiGzDecoder::new(gzipped_json)))?;
    Ok(records.into_iter().map(AurPackage::from).collect())
}
