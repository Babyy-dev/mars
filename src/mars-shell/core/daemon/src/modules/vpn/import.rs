use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::io::Read as _;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{self, Command, Stdio};
use std::sync::LazyLock;

use regex::Regex;

use super::lookups;
use super::model::{self, Paths};
use super::tunnel::VpnError;

const CONFIG_LIMIT_BYTES: u64 = 64 * 1024;
const NAME_LENGTH: usize = 15;
const NAME_STEM_LENGTH_WHEN_TAKEN: usize = 12;
const PKEXEC_DISMISSED: [i32; 2] = [126, 127];
const HELPER_PREFIX: &str = "vpn-helper: ";
const ZIP_MAGIC: [&[u8]; 2] = [b"PK\x03\x04", b"PK\x05\x06"];
const PRIVATE_DIRECTORY: u32 = 0o700;

static PROVIDER_PREFIX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(protonvpn|proton|pvpn|mullvad)[-_ #]*").expect("a valid pattern")
});
static NOT_IN_NAMES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[^a-z0-9_=+.-]+").expect("a valid pattern"));
static DASHES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"-{2,}").expect("a valid pattern"));

pub(super) struct Imported {
    pub names: Vec<String>,
    pub skipped: Vec<String>,
}

impl Imported {
    pub(super) fn skipped_text(&self) -> Option<String> {
        (!self.skipped.is_empty()).then(|| {
            format!(
                "Skipped {} that weren't WireGuard configs",
                self.skipped.len()
            )
        })
    }
}

fn trim_dashes_and_dots(s: &str) -> &str {
    s.trim_matches(['-', '.'])
}

#[must_use]
pub(super) fn profile_name(stem: &str, taken: &BTreeSet<String>) -> String {
    let lower = stem.to_lowercase();
    let unprefixed = PROVIDER_PREFIX.replace(&lower, "");
    let dashed = NOT_IN_NAMES.replace_all(&unprefixed, "-");
    let single = DASHES.replace_all(&dashed, "-");
    let cut: String = trim_dashes_and_dots(&single)
        .chars()
        .take(NAME_LENGTH)
        .collect();
    let base = match trim_dashes_and_dots(&cut) {
        "" => "vpn".to_string(),
        name => name.to_string(),
    };
    let mut name = base.clone();
    let mut number = 2;
    while taken.contains(&name) {
        let stem: String = base.chars().take(NAME_STEM_LENGTH_WHEN_TAKEN).collect();
        name = format!("{}-{number}", stem.trim_end_matches(['-', '.']));
        number += 1;
    }
    name
}

fn is_zip(path: &Path) -> bool {
    let mut head = [0u8; 4];
    fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut head))
        .is_ok_and(|()| ZIP_MAGIC.contains(&head.as_slice()))
}

fn configs_under(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(listing) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = listing.flatten().map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            configs_under(&path, found);
        } else if path.extension().is_some_and(|e| e == "conf")
            && fs::metadata(&path).is_ok_and(|m| m.len() <= CONFIG_LIMIT_BYTES)
        {
            found.push(path);
        }
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn unpack(chosen: &[PathBuf], into: &Path) -> (Vec<PathBuf>, Vec<String>) {
    let mut configs = Vec::new();
    let mut skipped = Vec::new();
    for (number, path) in chosen.iter().enumerate() {
        if is_zip(path) {
            let dir = into.join(format!("{number:04}"));
            let unzipped = fs::create_dir_all(&dir).is_ok()
                && Command::new("bsdtar")
                    .arg("-xf")
                    .arg(path)
                    .arg("-C")
                    .arg(&dir)
                    .arg("*.conf")
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .is_ok();
            if unzipped {
                configs_under(&dir, &mut configs);
            }
        } else if path.extension().is_some_and(|e| e == "conf") && path.is_file() {
            configs.push(path.clone());
        } else {
            skipped.push(file_name(path));
        }
    }
    (configs, skipped)
}

fn work_dir() -> PathBuf {
    let runtime = env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .map_or_else(
            || PathBuf::from(format!("/run/user/{}", rustix::process::getuid().as_raw())),
            PathBuf::from,
        );
    runtime.join(format!("mars-vpn/import-{}", process::id()))
}

pub(super) fn import(paths: &Paths, chosen: &[PathBuf]) -> Result<Imported, VpnError> {
    if !paths.helper.exists() {
        return Err(VpnError::NoHelper);
    }
    let work = work_dir();
    fs::remove_dir_all(&work).ok();
    fs::DirBuilder::new()
        .recursive(true)
        .mode(PRIVATE_DIRECTORY)
        .create(&work)?;
    let outcome = import_through_helper(paths, chosen, &work);
    fs::remove_dir_all(&work).ok();
    let imported = outcome?;
    if imported.names.iter().any(|n| model::is_mullvad_name(n))
        && let Err(e) = lookups::fetch_places(paths)
    {
        log::info!("vpn: Mullvad's places: {e}");
    }
    Ok(imported)
}

fn import_through_helper(
    paths: &Paths,
    chosen: &[PathBuf],
    work: &Path,
) -> Result<Imported, VpnError> {
    let (configs, mut skipped) = unpack(chosen, work);
    let mut names = Vec::new();
    let mut taken = BTreeSet::new();
    let mut args: Vec<PathBuf> = Vec::new();
    for config in configs {
        let Ok(text) = fs::read_to_string(&config) else {
            skipped.push(file_name(&config));
            continue;
        };
        if !text.contains("[Interface]") || !text.contains("[Peer]") {
            skipped.push(file_name(&config));
            continue;
        }
        let stem = config
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let name = profile_name(&stem, &taken);
        taken.insert(name.clone());
        args.push(PathBuf::from(&name));
        args.push(fs::canonicalize(&config).unwrap_or(config));
        names.push(name);
    }
    if args.is_empty() {
        return Err(VpnError::Refused(if skipped.is_empty() {
            "Nothing to add".into()
        } else {
            format!("No WireGuard configs in {}", skipped.join(", "))
        }));
    }
    let out = Command::new("pkexec")
        .arg(&paths.helper)
        .arg("import")
        .args(&args)
        .stdin(Stdio::null())
        .output()?;
    match out.status.code() {
        Some(0) => Ok(Imported { names, skipped }),
        Some(code) if PKEXEC_DISMISSED.contains(&code) => Err(VpnError::Cancelled),
        _ => {
            let err = String::from_utf8_lossy(&out.stderr);
            let said = err.trim();
            let said = said.strip_prefix(HELPER_PREFIX).unwrap_or(said);
            Err(VpnError::Refused(if said.is_empty() {
                "Adding failed".into()
            } else {
                said.to_string()
            }))
        }
    }
}

#[must_use]
pub(super) fn downloads_folder() -> Option<PathBuf> {
    let home = PathBuf::from(env::var_os("HOME")?);
    let config = env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map_or_else(|| home.join(".config"), PathBuf::from);
    let dirs = fs::read_to_string(config.join("user-dirs.dirs")).ok()?;
    let line = dirs
        .lines()
        .find_map(|l| l.trim().strip_prefix("XDG_DOWNLOAD_DIR="))?;
    let quoted = line.trim().trim_matches('"');
    let folder = match quoted.strip_prefix("$HOME") {
        Some(rest) => home.join(rest.trim_start_matches('/')),
        None => PathBuf::from(quoted),
    };
    folder.is_dir().then_some(folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(stem: &str, taken: &[&str]) -> String {
        let taken = taken.iter().map(ToString::to_string).collect();
        profile_name(stem, &taken)
    }

    #[test]
    fn names_follow_the_python_rules() {
        assert_eq!(named("mullvad-se-sto-wg-001", &[]), "se-sto-wg-001");
        assert_eq!(named("ProtonVPN #NL 42", &[]), "nl-42");
        assert_eq!(named("My Home Server (backup)", &[]), "my-home-server");
        assert_eq!(named("---", &[]), "vpn");
        assert_eq!(named("home", &["home"]), "home-2");
        assert_eq!(named("home", &["home", "home-2"]), "home-3");
        assert_eq!(named("averyveryverylongname", &[]), "averyveryverylo");
        assert_eq!(
            named("averyveryverylongname", &["averyveryverylo"]),
            "averyveryver-2"
        );
    }
}
