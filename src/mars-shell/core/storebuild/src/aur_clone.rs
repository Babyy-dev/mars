use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;

use anyhow::Context;

use crate::linking::Content;
use crate::linking::LinkedApp;
use crate::linking::Package;

const AUR_GIT: &str = "https://aur.archlinux.org";
const CLONES: &str = "aur";
const DESKTOP_SUFFIX: &str = ".desktop";
const PNG_SUFFIX: &str = ".png";
const ENTRY_GROUP: &str = "[Desktop Entry]";
const MOST_FILE_BYTES: u64 = 1024 * 1024;
const NAME_MARKS: &[u8] = b"@._+-";

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct DesktopEntry {
    pub(crate) file: String,
    pub(crate) name: String,
    pub(crate) comment: String,
    pub(crate) categories: Vec<String>,
    pub(crate) keywords: Vec<String>,
    pub(crate) icon: String,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Snapshot {
    pub(crate) desktop: Option<DesktopEntry>,
    pub(crate) icon_png: Option<Vec<u8>>,
}

pub(crate) fn snapshots(cache: &Path, apps: &[LinkedApp<'_>]) -> HashMap<String, Snapshot> {
    let mut found = HashMap::new();
    for app in apps {
        let (Content::AurOnly, Package::Aur(package)) = (app.content, app.package) else {
            continue;
        };
        match snapshot(cache, &package.base) {
            Ok(snapshot) => {
                found.insert(package.base.clone(), snapshot);
            }
            Err(error) => log::warn!("AUR snapshot of {}: {error:#}", package.base),
        }
    }
    found
}

fn snapshot(cache: &Path, base: &str) -> anyhow::Result<Snapshot> {
    let folder = updated_clone(cache, base)?;
    let mut desktop = None;
    let mut pngs = HashMap::new();
    for entry in fs::read_dir(&folder).with_context(|| format!("listing {}", folder.display()))? {
        let entry = entry?;
        let file = entry.file_name().to_string_lossy().into_owned();
        if !entry.file_type()?.is_file() || entry.metadata()?.len() > MOST_FILE_BYTES {
            continue;
        }
        if let Some(stem) = file.strip_suffix(PNG_SUFFIX) {
            pngs.insert(stem.to_owned(), entry.path());
        } else if desktop.is_none() && file.ends_with(DESKTOP_SUFFIX) {
            let text = fs::read_to_string(entry.path())?;
            desktop = desktop_entry(&file, &text);
        }
    }
    let icon_png = match &desktop {
        Some(entry) => icon_stem(&entry.icon)
            .and_then(|stem| pngs.get(stem))
            .map(fs::read)
            .transpose()?,
        None => None,
    };
    Ok(Snapshot { desktop, icon_png })
}

fn updated_clone(cache: &Path, base: &str) -> anyhow::Result<PathBuf> {
    let safe = !base.is_empty()
        && !base.starts_with(['.', '-'])
        && base
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || NAME_MARKS.contains(&byte));
    anyhow::ensure!(safe, "{base:?} is not an AUR package name");
    let folder = cache.join(CLONES).join(base);
    if folder.join(".git").is_dir() {
        git(&folder, &["fetch", "--depth", "1", "--quiet", "origin"])?;
        git(&folder, &["reset", "--hard", "--quiet", "FETCH_HEAD"])?;
    } else {
        fs::create_dir_all(cache.join(CLONES))?;
        let url = format!("{AUR_GIT}/{base}.git");
        let status = Command::new("git")
            .env("GIT_TERMINAL_PROMPT", "0")
            .args(["clone", "--depth", "1", "--quiet", &url])
            .arg(&folder)
            .status()
            .context("running git clone")?;
        anyhow::ensure!(status.success(), "git clone {url} failed: {status}");
    }
    Ok(folder)
}

fn git(folder: &Path, arguments: &[&str]) -> anyhow::Result<()> {
    let status = Command::new("git")
        .env("GIT_TERMINAL_PROMPT", "0")
        .arg("-C")
        .arg(folder)
        .args(arguments)
        .status()
        .context("running git")?;
    anyhow::ensure!(
        status.success(),
        "git {} in {} failed: {status}",
        arguments.join(" "),
        folder.display()
    );
    Ok(())
}

fn icon_stem(icon: &str) -> Option<&str> {
    let file = icon.rsplit('/').next()?;
    let stem = file
        .strip_suffix(PNG_SUFFIX)
        .or_else(|| file.strip_suffix(".svg"))
        .unwrap_or(file);
    (!stem.is_empty()).then_some(stem)
}

fn desktop_entry(file: &str, text: &str) -> Option<DesktopEntry> {
    let mut entry = DesktopEntry {
        file: file.to_owned(),
        ..DesktopEntry::default()
    };
    let mut inside = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == ENTRY_GROUP;
            continue;
        }
        let Some((key, value)) = line.split_once('=').filter(|_| inside) else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "Type" if value != "Application" => return None,
            "NoDisplay" | "Hidden" if value == "true" => return None,
            "Name" => value.clone_into(&mut entry.name),
            "Comment" => value.clone_into(&mut entry.comment),
            "Icon" => value.clone_into(&mut entry.icon),
            "Categories" => entry.categories = listed(value),
            "Keywords" => entry.keywords = listed(value),
            _ => {}
        }
    }
    (!entry.name.is_empty()).then_some(entry)
}

fn listed(value: &str) -> Vec<String> {
    value
        .split(';')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_entry_group_and_skips_hidden_entries() {
        let text = "[Desktop Entry]\nType=Application\nName=Notes\nName[fr]=Notes FR\n\
                    Icon=/usr/share/pixmaps/notes.png\nCategories=Office;TextEditor;\n\
                    [Desktop Action New]\nName=New note\n";
        let entry = desktop_entry("notes.desktop", text).unwrap();
        assert_eq!(entry.name, "Notes");
        assert_eq!(entry.categories, ["Office", "TextEditor"]);
        assert_eq!(icon_stem(&entry.icon), Some("notes"));
        assert_eq!(
            desktop_entry("x.desktop", "[Desktop Entry]\nName=X\nNoDisplay=true\n"),
            None
        );
    }
}
