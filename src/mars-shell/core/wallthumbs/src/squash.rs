use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use anyhow::Context;
use mars_wallpaper_collections::{THUMBS_FOLDER, ThemeFileError};

use crate::refreshed::Refreshed;
use crate::wanted_thumb::thumb_path;

fn thumbs_in_shards(thumbs: &Path) -> io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for shard in fs::read_dir(thumbs)? {
        let shard = shard?;
        if !shard.file_type()?.is_dir() {
            continue;
        }
        for thumb in fs::read_dir(shard.path())? {
            found.push(thumb?.path());
        }
    }
    Ok(found)
}

fn unnamed_dropped(out: &Path, named: &BTreeSet<PathBuf>) -> anyhow::Result<usize> {
    let thumbs = out.join(THUMBS_FOLDER);
    if !thumbs.exists() {
        return Ok(0);
    }
    let found =
        thumbs_in_shards(&thumbs).with_context(|| format!("listing {}", thumbs.display()))?;
    let mut dropped = 0;
    for thumb in found {
        let is_named = thumb
            .strip_prefix(out)
            .is_ok_and(|in_repo| named.contains(in_repo));
        if !is_named {
            fs::remove_file(&thumb).with_context(|| format!("removing {}", thumb.display()))?;
            dropped += 1;
        }
    }
    Ok(dropped)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Squashed {
    Dropped { thumbs: usize },
    KeptEveryThumb,
}

pub(crate) fn squashed(
    out: &Path,
    refreshed: &Refreshed,
    skipped_schemes: &[ThemeFileError],
) -> anyhow::Result<Squashed> {
    if !skipped_schemes.is_empty() {
        log::warn!(
            "squash kept every thumbnail: {} schemes couldn't be read",
            skipped_schemes.len()
        );
        return Ok(Squashed::KeptEveryThumb);
    }
    if !refreshed.not_fully_listed.is_empty() {
        log::warn!(
            "squash kept every thumbnail: {} couldn't be listed in full",
            refreshed.not_fully_listed.join(", ")
        );
        return Ok(Squashed::KeptEveryThumb);
    }
    let named: BTreeSet<PathBuf> = refreshed.live.iter().map(thumb_path).collect();
    let thumbs = unnamed_dropped(out, &named)?;
    Ok(Squashed::Dropped { thumbs })
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::process;

    use mars_wallpaper_collections::BlobSha;

    use super::*;

    const LIVE_SHA: &str = "5df764a0ed49593422012eb70da1d7cf5d4fa198";
    const GONE_SHA: &str = "77aa64a0ed49593422012eb70da1d7cf5d4fa198";

    struct Thumbs {
        out: PathBuf,
        live: PathBuf,
        gone: PathBuf,
        partial: PathBuf,
    }

    fn thumbs(name: &str) -> Thumbs {
        let out = env::temp_dir().join(format!("mars-thumbs-squash-{}-{name}", process::id()));
        fs::remove_dir_all(&out).ok();
        let at = |sha: &str| out.join(thumb_path(&sha.parse().unwrap()));
        let thumbs = Thumbs {
            live: at(LIVE_SHA),
            gone: at(GONE_SHA),
            partial: at(GONE_SHA).with_extension("partial"),
            out: out.clone(),
        };
        for file in [&thumbs.live, &thumbs.gone, &thumbs.partial] {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, b"jpeg").unwrap();
        }
        thumbs
    }

    fn refreshed_naming(sha: &str) -> Refreshed {
        let live: BlobSha = sha.parse().unwrap();
        Refreshed {
            live: BTreeSet::from([live]),
            ..Refreshed::default()
        }
    }

    #[test]
    fn a_squash_drops_only_thumbs_no_listed_picture_names() {
        let thumbs = thumbs("drops");
        let squash = squashed(&thumbs.out, &refreshed_naming(LIVE_SHA), &[]).unwrap();
        assert_eq!(squash, Squashed::Dropped { thumbs: 2 });
        assert!(thumbs.live.exists());
        assert!(!thumbs.gone.exists() && !thumbs.partial.exists());
        fs::remove_dir_all(&thumbs.out).unwrap();
    }

    #[test]
    fn a_squash_keeps_every_thumb_when_a_repo_or_a_scheme_is_missing() {
        let thumbs = thumbs("keeps");
        let mut unlisted = refreshed_naming(LIVE_SHA);
        unlisted.not_fully_listed.push("bob/art".to_owned());
        let squash = squashed(&thumbs.out, &unlisted, &[]).unwrap();
        assert_eq!(squash, Squashed::KeptEveryThumb);
        let skipped = [ThemeFileError::NotAList {
            path: thumbs.out.join("typo.toml"),
            key: "wallpapers",
        }];
        let squash = squashed(&thumbs.out, &refreshed_naming(LIVE_SHA), &skipped).unwrap();
        assert_eq!(squash, Squashed::KeptEveryThumb);
        assert!(thumbs.gone.exists() && thumbs.partial.exists());
        fs::remove_dir_all(&thumbs.out).unwrap();
    }

    #[test]
    fn a_file_beside_the_shards_is_left_alone() {
        let thumbs = thumbs("loose-file");
        let loose = thumbs.out.join(THUMBS_FOLDER).join(".gitkeep");
        fs::write(&loose, b"").unwrap();
        let squash = squashed(&thumbs.out, &refreshed_naming(LIVE_SHA), &[]).unwrap();
        assert_eq!(squash, Squashed::Dropped { thumbs: 2 });
        assert!(loose.exists() && thumbs.live.exists());
        fs::remove_dir_all(&thumbs.out).unwrap();
    }
}
