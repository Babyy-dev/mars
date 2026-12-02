use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::Context;
use mars_fetch::github;
use mars_fetch::http::Http;
use mars_wallpaper_collections::{BlobSha, Collection, Tree, trees_url};

use crate::Run;
use crate::day::Day;
use crate::repos::Repos;
use crate::state::{Seen, State};
use crate::wanted_thumb::{self, WantedThumb, thumb_path};

pub(crate) struct Refresh<'run> {
    pub(crate) repos: &'run Repos,
    pub(crate) out: &'run Path,
    pub(crate) http: &'run dyn Http,
    pub(crate) run: Run,
    pub(crate) today: Day,
}

#[derive(Default)]
pub(crate) struct Refreshed {
    pub(crate) made: usize,
    pub(crate) failed: usize,
    pub(crate) not_fully_listed: Vec<String>,
    pub(crate) live: BTreeSet<BlobSha>,
}

fn listed(http: &dyn Http, repo: &str) -> anyhow::Result<Tree> {
    let url = trees_url(repo);
    let answer = github::get(http, &url).with_context(|| format!("listing {url}"))?;
    serde_json::from_slice(&answer).with_context(|| format!("reading {url}"))
}

#[must_use]
fn thumbs_named(repo: &str, tree: &Tree, collections: &[Collection]) -> BTreeMap<BlobSha, String> {
    let mut named = BTreeMap::new();
    for collection in collections {
        for picture in tree.pictures_in(collection) {
            let Some(blob_sha) = picture.sha else {
                log::warn!("{repo}/{}: its blob names no thumbnail", picture.path);
                continue;
            };
            named.insert(blob_sha, picture.url);
        }
    }
    named
}

impl Refresh<'_> {
    pub(crate) fn refreshed(&self, state: &mut State) -> anyhow::Result<Refreshed> {
        let mut refreshed = Refreshed::default();
        for (repo, collections) in self.repos.by_repo() {
            let tree = match listed(self.http, repo) {
                Ok(tree) => tree,
                Err(error) => {
                    log::warn!("{repo}: {error:#}");
                    refreshed.not_fully_listed.push(repo.to_owned());
                    continue;
                }
            };
            if tree.truncated {
                log::warn!("{repo}: GitHub cut the listing short");
                refreshed.not_fully_listed.push(repo.to_owned());
            }
            let named = thumbs_named(repo, &tree, collections);
            refreshed.live.extend(named.keys().cloned());
            let seen = Seen::of(&tree, collections);
            if self.run == Run::Daily && state.seen(repo) == Some(&seen) {
                continue;
            }
            self.missing_made(repo, named, state, &mut refreshed);
            if !tree.truncated {
                state.saw(repo, seen);
            }
            state.written(self.out)?;
        }
        Ok(refreshed)
    }

    fn missing_made(
        &self,
        repo: &str,
        named: BTreeMap<BlobSha, String>,
        state: &mut State,
        refreshed: &mut Refreshed,
    ) {
        let pictures = named.len();
        let wanted: Vec<WantedThumb> = named
            .into_iter()
            .filter(|(blob_sha, _)| self.run == Run::Squash || !state.has_failed(blob_sha))
            .filter(|(blob_sha, _)| !self.out.join(thumb_path(blob_sha)).exists())
            .map(|(blob_sha, url)| WantedThumb { blob_sha, url })
            .collect();
        log::info!("{repo}: {pictures} pictures, {} to make", wanted.len());
        let failed = wanted_thumb::failures_making(self.out, self.http, &wanted);
        refreshed.made += wanted.len() - failed.len();
        refreshed.failed += failed.len();
        for thumb in &wanted {
            state.forget_failure(&thumb.blob_sha);
        }
        for blob_sha in failed {
            state.record_failure(blob_sha, self.today);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::fs;
    use std::mem;
    use std::path::PathBuf;
    use std::process;
    use std::sync::Mutex;

    use mars_fetch::http::HttpErr;
    use mars_picture::{Channels, Picture};
    use serde_json::json;

    use super::*;

    const REPO: &str = "alice/walls";
    const GOOD_SHA: &str = "5df764a0ed49593422012eb70da1d7cf5d4fa198";
    const BAD_SHA: &str = "77aa64a0ed49593422012eb70da1d7cf5d4fa198";
    const LISTED_BYTES: u64 = 5000;

    struct Answers {
        by_url: BTreeMap<String, Vec<u8>>,
        asked: Mutex<Vec<String>>,
    }

    impl Http for Answers {
        fn get(&self, url: &str) -> Result<Vec<u8>, HttpErr> {
            self.asked.lock().unwrap().push(url.to_owned());
            self.by_url.get(url).cloned().ok_or(HttpErr::Status(404))
        }

        fn get_with_secret_header(&self, url: &str, _header: &str) -> Result<Vec<u8>, HttpErr> {
            Err(HttpErr::Broken(format!("{url}: no token in tests")))
        }
    }

    fn picture_url(path: &str) -> String {
        format!("https://raw.githubusercontent.com/{REPO}/HEAD/{path}")
    }

    fn png(dir: &Path) -> Vec<u8> {
        let file = dir.join("source.png");
        Picture {
            width: 8,
            height: 4,
            channels: Channels::Rgb,
            samples: vec![120; 8 * 4 * 3],
        }
        .save_png(&file)
        .unwrap();
        let data = fs::read(&file).unwrap();
        fs::remove_file(&file).unwrap();
        data
    }

    fn listing() -> serde_json::Value {
        json!({
            "sha": "6bf4d733ebf2b484a37c17d742eb47e5139e6a14",
            "tree": [
                {"path": "good.png", "type": "blob", "sha": GOOD_SHA, "size": LISTED_BYTES},
                {"path": "bad.png", "type": "blob", "sha": BAD_SHA, "size": LISTED_BYTES},
            ]
        })
    }

    fn answers(dir: &Path) -> Answers {
        Answers {
            by_url: BTreeMap::from([
                (trees_url(REPO), listing().to_string().into_bytes()),
                (picture_url("good.png"), png(dir)),
                (picture_url("bad.png"), b"not a picture".to_vec()),
            ]),
            asked: Mutex::new(Vec::new()),
        }
    }

    fn out(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("mars-thumbs-refresh-{}-{name}", process::id()));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn refreshed_once(dir: &Path, repos: &Repos, run: Run) -> (Refreshed, Vec<String>) {
        refreshed_from(dir, repos, run, &answers(dir))
    }

    fn refreshed_from(
        dir: &Path,
        repos: &Repos,
        run: Run,
        http: &Answers,
    ) -> (Refreshed, Vec<String>) {
        let mut state = State::read(dir).unwrap();
        let refresh = Refresh {
            repos,
            out: dir,
            http,
            run,
            today: "2026-12-02".parse().unwrap(),
        };
        let refreshed = refresh.refreshed(&mut state).unwrap();
        (refreshed, mem::take(&mut *http.asked.lock().unwrap()))
    }

    fn repos(names: &[&str]) -> Repos {
        Repos::of(&names.iter().map(|name| (*name).to_owned()).collect())
    }

    #[test]
    fn a_failing_picture_is_recorded_and_its_repo_still_marked_seen() {
        let dir = out("failing");
        let repos = repos(&[REPO]);
        let (refreshed, _) = refreshed_once(&dir, &repos, Run::Daily);
        assert_eq!((refreshed.made, refreshed.failed), (1, 1));
        let good: BlobSha = GOOD_SHA.parse().unwrap();
        let bad: BlobSha = BAD_SHA.parse().unwrap();
        assert!(dir.join(thumb_path(&good)).exists());
        assert!(!dir.join(thumb_path(&bad)).exists());
        let state = State::read(&dir).unwrap();
        assert!(state.has_failed(&bad));
        assert!(!state.has_failed(&good));
        assert!(state.seen(REPO).is_some());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_unchanged_repo_is_skipped_until_a_squash_retries_its_failures() {
        let dir = out("unchanged");
        let repos = repos(&[REPO]);
        refreshed_once(&dir, &repos, Run::Daily);
        let (daily, asked) = refreshed_once(&dir, &repos, Run::Daily);
        assert_eq!((daily.made, daily.failed), (0, 0));
        assert_eq!(asked, [trees_url(REPO)]);
        assert_eq!(daily.live.len(), 2);
        let (squash, asked) = refreshed_once(&dir, &repos, Run::Squash);
        assert_eq!((squash.made, squash.failed), (0, 1));
        assert_eq!(asked, [trees_url(REPO), picture_url("bad.png")]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_repo_that_cant_be_listed_is_reported_and_left_unseen() {
        let dir = out("unlisted");
        let repos = repos(&[REPO, "bob/art"]);
        let (refreshed, _) = refreshed_once(&dir, &repos, Run::Daily);
        assert_eq!(refreshed.not_fully_listed, ["bob/art"]);
        let state = State::read(&dir).unwrap();
        assert!(state.seen("bob/art").is_none());
        assert!(state.seen(REPO).is_some());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_truncated_listing_makes_what_it_names_but_leaves_its_repo_unseen() {
        let dir = out("truncated");
        let repos = repos(&[REPO]);
        let mut http = answers(&dir);
        let mut truncated = listing();
        truncated["truncated"] = json!(true);
        http.by_url
            .insert(trees_url(REPO), truncated.to_string().into_bytes());
        let (refreshed, _) = refreshed_from(&dir, &repos, Run::Daily, &http);
        assert_eq!(refreshed.not_fully_listed, [REPO]);
        assert_eq!((refreshed.made, refreshed.failed), (1, 1));
        assert!(State::read(&dir).unwrap().seen(REPO).is_none());
        let (_, asked) = refreshed_from(&dir, &repos, Run::Daily, &http);
        assert_eq!(asked, [trees_url(REPO)]);
        assert!(State::read(&dir).unwrap().seen(REPO).is_none());
        fs::remove_dir_all(&dir).unwrap();
    }
}
