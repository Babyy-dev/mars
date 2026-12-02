use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::Path;

use anyhow::Context;
use serde::{Deserialize, Serialize};
use serde_json::ser::{PrettyFormatter, Serializer};

use crate::day::Day;
use crate::repos::Repos;
use mars_wallpaper_collections::{BlobSha, Collection, Tree};

const STATE_FILE: &str = "state.json";
const PARTIAL_EXTENSION: &str = "json.partial";
const INDENT: &[u8] = b" ";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Seen {
    folders: Vec<String>,
    tree: String,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct State {
    repos: BTreeMap<String, Seen>,
    failed: BTreeMap<String, Day>,
    squashed: Option<Day>,
}

impl Seen {
    #[must_use]
    pub(crate) fn of(tree: &Tree, collections: &[Collection]) -> Seen {
        let folders: BTreeSet<&str> = collections
            .iter()
            .map(|collection| collection.folder().unwrap_or_default())
            .collect();
        Seen {
            folders: folders.into_iter().map(String::from).collect(),
            tree: tree.sha.clone(),
        }
    }
}

impl State {
    pub(crate) fn read(out: &Path) -> anyhow::Result<State> {
        let file = out.join(STATE_FILE);
        let text = match fs::read(&file) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(State::default()),
            Err(error) => return Err(error).with_context(|| format!("reading {}", file.display())),
        };
        serde_json::from_slice(&text).with_context(|| format!("reading {}", file.display()))
    }

    #[must_use]
    pub(crate) fn seen(&self, repo: &str) -> Option<&Seen> {
        self.repos.get(repo)
    }

    pub(crate) fn saw(&mut self, repo: &str, seen: Seen) {
        self.repos.insert(repo.to_owned(), seen);
    }

    pub(crate) fn keep_only(&mut self, repos: &Repos) {
        self.repos.retain(|repo, _| repos.contains(repo));
    }

    #[must_use]
    pub(crate) fn has_failed(&self, blob_sha: &BlobSha) -> bool {
        self.failed.contains_key(blob_sha.as_str())
    }

    pub(crate) fn record_failure(&mut self, blob_sha: &BlobSha, day: Day) {
        self.failed.insert(blob_sha.to_string(), day);
    }

    pub(crate) fn forget_failure(&mut self, blob_sha: &BlobSha) {
        self.failed.remove(blob_sha.as_str());
    }

    pub(crate) fn forget_failures_not_in(&mut self, live: &BTreeSet<BlobSha>) {
        let live: BTreeSet<&str> = live.iter().map(BlobSha::as_str).collect();
        self.failed
            .retain(|blob_sha, _| live.contains(blob_sha.as_str()));
    }

    pub(crate) fn squashed_on(&mut self, day: Day) {
        self.squashed = Some(day);
    }

    pub(crate) fn written(&self, out: &Path) -> anyhow::Result<()> {
        let file = out.join(STATE_FILE);
        let mut text = Vec::new();
        let mut serializer =
            Serializer::with_formatter(&mut text, PrettyFormatter::with_indent(INDENT));
        self.serialize(&mut serializer)
            .with_context(|| format!("writing {}", file.display()))?;
        text.push(b'\n');
        let partial = file.with_extension(PARTIAL_EXTENSION);
        fs::write(&partial, &text)
            .and_then(|()| fs::rename(&partial, &file))
            .with_context(|| format!("writing {}", file.display()))
    }
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::path::PathBuf;
    use std::process;

    use super::*;

    const BLOB_SHA: &str = "5df764a0ed49593422012eb70da1d7cf5d4fa198";

    fn out(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("mars-thumbs-state-{}-{name}", process::id()));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn state_reads_back_as_it_was_written() {
        let dir = out("round-trip");
        let tree: Tree = serde_json::from_str(r#"{"sha": "6bf4", "tree": []}"#).unwrap();
        let collections: Vec<Collection> = vec!["alice/walls/sky".parse().unwrap()];
        let blob_sha: BlobSha = BLOB_SHA.parse().unwrap();
        let mut state = State::default();
        state.saw("alice/walls", Seen::of(&tree, &collections));
        state.record_failure(&blob_sha, "2026-12-02".parse().unwrap());
        state.forget_failures_not_in(&BTreeSet::from([blob_sha]));
        state.squashed_on("2026-12-01".parse().unwrap());
        state.written(&dir).unwrap();
        assert_eq!(State::read(&dir).unwrap(), state);
        let text = fs::read_to_string(dir.join(STATE_FILE)).unwrap();
        assert!(text.contains(r#""squashed": "2026-12-01""#), "{text}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_state_file_from_before_failures_were_kept_reads_as_nothing_seen() {
        let dir = out("old-shape");
        fs::write(
            dir.join(STATE_FILE),
            r#"{"alice/walls": {"folders": [""], "tree": "6bf4"}}"#,
        )
        .unwrap();
        assert_eq!(State::read(&dir).unwrap(), State::default());
        assert_eq!(State::read(&dir.join("nowhere")).unwrap(), State::default());
        fs::remove_dir_all(&dir).unwrap();
    }
}
