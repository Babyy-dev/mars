use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::os::unix::fs as unix_fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::catalog::{CONVERTED_EXTENSION, FREEDESKTOP, Remote, Source};
use super::choice::Effective;
use super::events::EventId;
use super::fetching::{self, Order};
use crate::mailbox::CmdError;
use crate::modules::clicks::CutId;
use crate::util::xdg;

const STEREO: &str = "stereo";
const VARIANTS: &str = "variants";
const INDEX_THEME: &str = "index.theme";
const INDEX: &str = "[Sound Theme]\nName=mars\nInherits=freedesktop\nDirectories=stereo\n\n[stereo]\nOutputProfile=stereo\n";
const PLACEMENT_FILE: &str = "sources.json";
const INCOMING: &str = "incoming";

#[must_use]
pub(super) fn sounds_folder() -> PathBuf {
    xdg::data().join("sounds/mars")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Slot {
    Main(EventId),
    Variant(EventId, CutId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Placed {
    pub key: String,
    pub file: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Placement(BTreeMap<Slot, Placed>);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Missing {
    pub slot: Slot,
    pub theme: String,
    pub remote: Remote,
}

struct Wanted<'effective> {
    slot: Slot,
    theme: &'effective str,
    source: &'effective Source,
}

pub(super) struct Job {
    pub folder: PathBuf,
    pub before: Placement,
    pub effective: Effective,
}

struct Staged {
    slot: Slot,
    file: PathBuf,
}

impl Slot {
    #[must_use]
    pub(super) fn event(self) -> EventId {
        match self {
            Slot::Main(event) | Slot::Variant(event, _) => event,
        }
    }

    fn stem(self) -> String {
        match self {
            Slot::Main(event) => event.to_string(),
            Slot::Variant(_, cut) => cut.to_string(),
        }
    }

    fn dir(self, folder: &Path) -> PathBuf {
        match self {
            Slot::Main(_) => folder.join(STEREO),
            Slot::Variant(event, _) => folder.join(VARIANTS).join(event.as_str()),
        }
    }

    #[must_use]
    pub(super) fn label(self, theme: &str) -> String {
        match self {
            Slot::Main(event) => format!("{theme}: {event}"),
            Slot::Variant(event, cut) => format!("{theme}: {event} {cut}"),
        }
    }
}

fn io_failure(path: &Path) -> impl FnOnce(io::Error) -> CmdError + '_ {
    move |error| CmdError::new("failed", format!("{}: {error}", path.display()))
}

fn installed_extension(path: &Path) -> &str {
    path.extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or(CONVERTED_EXTENSION)
}

fn wanted_slots(effective: &Effective) -> Vec<Wanted<'_>> {
    let mut wanted = Vec::new();
    for (event, chosen) in &effective.0 {
        let theme = chosen.theme.as_str();
        wanted.push(Wanted {
            slot: Slot::Main(*event),
            theme,
            source: &chosen.source,
        });
        for (cut, source) in chosen.variants.iter().flat_map(|cuts| cuts.entries()) {
            wanted.push(Wanted {
                slot: Slot::Variant(*event, cut),
                theme,
                source,
            });
        }
    }
    wanted
}

fn placed_for(wanted: &Wanted<'_>) -> Option<Placed> {
    let stem = wanted.slot.stem();
    match (wanted.slot, wanted.source) {
        (Slot::Main(_), Source::Installed(_)) if wanted.theme == FREEDESKTOP => None,
        (Slot::Variant(..), Source::Installed(_)) => None,
        (Slot::Main(_), Source::Installed(path)) => Some(Placed {
            key: path.display().to_string(),
            file: format!("{stem}.{}", installed_extension(path)),
        }),
        (_, Source::Remote(remote)) => Some(Placed {
            key: remote.key(),
            file: format!("{stem}.{}", remote.extension()),
        }),
    }
}

fn placed_from(listed: &Value) -> Option<Placed> {
    Some(Placed {
        key: listed.get("key")?.as_str()?.to_string(),
        file: listed.get("file")?.as_str()?.to_string(),
    })
}

fn variants_listed(listed: &Map<String, Value>) -> Vec<(Slot, Placed)> {
    let Some(Value::Object(events)) = listed.get(VARIANTS) else {
        return Vec::new();
    };
    let mut placed = Vec::new();
    for (event, cuts) in events {
        let (Some(event), Some(cuts)) = (EventId::known(event), cuts.as_object()) else {
            continue;
        };
        for (cut, listed) in cuts {
            if let (Ok(cut), Some(file)) = (cut.parse(), placed_from(listed)) {
                placed.push((Slot::Variant(event, cut), file));
            }
        }
    }
    placed
}

impl Placement {
    #[must_use]
    pub(super) fn read(folder: &Path) -> Placement {
        let path = folder.join(PLACEMENT_FILE);
        let Ok(text) = fs::read_to_string(&path) else {
            return Placement::default();
        };
        let Ok(Value::Object(listed)) = serde_json::from_str::<Value>(&text) else {
            log::warn!(
                "{}: not a JSON object; every sound is fetched again",
                path.display()
            );
            return Placement::default();
        };
        let mains = listed.iter().filter_map(|(event, placed)| {
            Some((Slot::Main(EventId::known(event)?), placed_from(placed)?))
        });
        let placed = mains.chain(variants_listed(&listed)).collect();
        Placement(placed)
    }

    fn as_json(&self) -> Value {
        let mut listed = Map::new();
        let mut variants: Map<String, Value> = Map::new();
        for (slot, placed) in &self.0 {
            let described = json!({"key": placed.key, "file": placed.file});
            match slot {
                Slot::Main(event) => {
                    listed.insert(event.to_string(), described);
                }
                Slot::Variant(event, cut) => {
                    let cuts = variants
                        .entry(event.to_string())
                        .or_insert_with(|| json!({}));
                    cuts[cut.to_string()] = described;
                }
            }
        }
        if !variants.is_empty() {
            listed.insert(VARIANTS.into(), Value::Object(variants));
        }
        Value::Object(listed)
    }

    #[must_use]
    pub(super) fn file_to_play(
        &self,
        folder: &Path,
        slot: Slot,
        source: &Source,
    ) -> Option<PathBuf> {
        match source {
            Source::Installed(path) => Some(path.clone()),
            Source::Remote(remote) => {
                let placed = self
                    .0
                    .get(&slot)
                    .filter(|placed| placed.key == remote.key())?;
                Some(slot.dir(folder).join(&placed.file))
            }
        }
    }

    #[must_use]
    pub(super) fn to_fetch(&self, effective: &Effective) -> Vec<Missing> {
        wanted_slots(effective)
            .into_iter()
            .filter_map(|wanted| match wanted.source {
                Source::Remote(remote) => Some((wanted.slot, wanted.theme, remote)),
                Source::Installed(_) => None,
            })
            .filter(|(slot, _, remote)| {
                self.0
                    .get(slot)
                    .is_none_or(|placed| placed.key != remote.key())
            })
            .map(|(slot, theme, remote)| Missing {
                slot,
                theme: theme.to_string(),
                remote: remote.clone(),
            })
            .collect()
    }

    fn after(effective: &Effective) -> Placement {
        let placed = wanted_slots(effective)
            .iter()
            .filter_map(|wanted| Some((wanted.slot, placed_for(wanted)?)))
            .collect();
        Placement(placed)
    }

    fn sounding(&self, folder: &Path) -> Placement {
        let sounding = self
            .0
            .iter()
            .filter(|(slot, placed)| {
                let file = slot.dir(folder).join(&placed.file);
                let sounds = fetching::looks_like_sound(&file);
                if !sounds {
                    log::info!("{} isn't a sound file; fetching it again", file.display());
                }
                sounds
            })
            .map(|(slot, placed)| (*slot, placed.clone()))
            .collect();
        Placement(sounding)
    }
}

pub(super) async fn applied(
    job: Job,
    commit: impl Future<Output = Result<(), CmdError>>,
) -> Result<Placement, CmdError> {
    let folder = job.folder.clone();
    let before = job.before.clone();
    let sounding = tokio::task::spawn_blocking(move || before.sounding(&folder))
        .await
        .map_err(|error| CmdError::new("failed", error.to_string()))?;
    let staged = match all_fetched(&job.folder, sounding.to_fetch(&job.effective)).await {
        Ok(staged) => staged,
        Err(error) => {
            swept(&job.folder, &job.before).await;
            return Err(error);
        }
    };
    if let Err(error) = commit.await {
        swept(&job.folder, &job.before).await;
        return Err(error);
    }
    let after = Placement::after(&job.effective);
    let placing = PlacingJob {
        folder: job.folder,
        staged,
        effective: job.effective,
        after: after.clone(),
    };
    tokio::task::spawn_blocking(move || placing.placed())
        .await
        .map_err(|error| CmdError::new("failed", error.to_string()))??;
    Ok(after)
}

async fn all_fetched(folder: &Path, missing: Vec<Missing>) -> Result<Vec<Staged>, CmdError> {
    let mut staged = Vec::new();
    let mut orders = Vec::new();
    for missing in missing {
        let dir = missing.slot.dir(folder);
        tokio::fs::create_dir_all(&dir)
            .await
            .map_err(io_failure(&dir))?;
        let file = dir.join(format!(".{}.{INCOMING}", missing.slot.stem()));
        orders.push(Order {
            label: missing.slot.label(&missing.theme),
            remote: missing.remote,
            into: file.clone(),
        });
        staged.push(Staged {
            slot: missing.slot,
            file,
        });
    }
    fetching::fetched_all(orders).await?;
    Ok(staged)
}

async fn swept(folder: &Path, kept: &Placement) {
    let folder = folder.to_path_buf();
    let kept = kept.clone();
    if let Err(error) = tokio::task::spawn_blocking(move || sweep(&folder, &kept)).await {
        log::warn!("sweeping the sounds: {error}");
    }
}

fn sweep(folder: &Path, kept: &Placement) {
    let mut in_use: BTreeMap<PathBuf, BTreeSet<&str>> = BTreeMap::new();
    for (slot, placed) in &kept.0 {
        in_use
            .entry(slot.dir(folder))
            .or_default()
            .insert(placed.file.as_str());
    }
    let stereo = folder.join(STEREO);
    swept_files(&stereo, in_use.get(&stereo));
    let variants = folder.join(VARIANTS);
    let Ok(entries) = fs::read_dir(&variants) else {
        return;
    };
    for path in entries.filter_map(Result::ok).map(|entry| entry.path()) {
        match in_use.get(&path) {
            Some(names) => swept_files(&path, Some(names)),
            None => removed(&path),
        }
    }
    removed_if_empty(&variants);
}

fn swept_files(dir: &Path, kept: Option<&BTreeSet<&str>>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name();
        if name
            .to_str()
            .is_some_and(|name| kept.is_some_and(|kept| kept.contains(name)))
        {
            continue;
        }
        removed(&entry.path());
    }
}

fn removed(path: &Path) {
    let gone = if path.is_dir() && !path.is_symlink() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    if let Err(error) = gone {
        log::warn!("{}: {error}", path.display());
    }
}

fn removed_if_empty(dir: &Path) {
    match fs::remove_dir(dir) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::DirectoryNotEmpty => {}
        Err(error) => log::warn!("{}: {error}", dir.display()),
    }
}

struct PlacingJob {
    folder: PathBuf,
    staged: Vec<Staged>,
    effective: Effective,
    after: Placement,
}

impl PlacingJob {
    fn placed(self) -> Result<(), CmdError> {
        let stereo = self.folder.join(STEREO);
        fs::create_dir_all(&stereo).map_err(io_failure(&stereo))?;
        for staged in &self.staged {
            let Some(placed) = self.after.0.get(&staged.slot) else {
                continue;
            };
            let into = staged.slot.dir(&self.folder).join(&placed.file);
            fs::rename(&staged.file, &into).map_err(io_failure(&into))?;
        }
        for (event, chosen) in &self.effective.0 {
            let slot = Slot::Main(*event);
            let (Source::Installed(path), Some(placed)) = (&chosen.source, self.after.0.get(&slot))
            else {
                continue;
            };
            linked(path, &slot.dir(&self.folder).join(&placed.file))?;
        }
        written_if_changed(&self.folder.join(INDEX_THEME), INDEX)?;
        written_if_changed(
            &self.folder.join(PLACEMENT_FILE),
            &self.after.as_json().to_string(),
        )?;
        sweep(&self.folder, &self.after);
        Ok(())
    }
}

fn linked(target: &Path, link: &Path) -> Result<(), CmdError> {
    if fs::read_link(link).is_ok_and(|current| current == target) {
        return Ok(());
    }
    let fresh = fetching::with_suffix(link, INCOMING);
    unix_fs::symlink(target, &fresh).map_err(io_failure(&fresh))?;
    fs::rename(&fresh, link).map_err(io_failure(link))
}

fn written_if_changed(path: &Path, text: &str) -> Result<(), CmdError> {
    if fs::read_to_string(path).is_ok_and(|current| current == text) {
        return Ok(());
    }
    let fresh = fetching::with_suffix(path, INCOMING);
    fs::write(&fresh, text).map_err(io_failure(&fresh))?;
    fs::rename(&fresh, path).map_err(io_failure(path))
}

fn bytes_in(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|entry| entry.metadata().ok())
        .filter(fs::Metadata::is_file)
        .map(|meta| meta.len())
        .sum()
}

#[must_use]
pub(super) fn bytes_on_disk(folder: &Path) -> u64 {
    let variant_dirs: Vec<PathBuf> = fs::read_dir(folder.join(VARIANTS))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    bytes_in(&folder.join(STEREO)) + variant_dirs.iter().map(|dir| bytes_in(dir)).sum::<u64>()
}
