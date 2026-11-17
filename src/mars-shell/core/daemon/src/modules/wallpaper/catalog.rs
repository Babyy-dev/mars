use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::Deserialize;
use serde_json::{Value, json};

use super::names::{picture_name, picture_url};
use crate::mailbox::{Cmd, CmdError};
use crate::util::http::{self, Http, HttpErr};
use crate::util::xdg;

const API: &str = "https://api.github.com/repos";
const LFS_POINTER_BELOW: u64 = 1024;
const KEPT_FOR: Duration = Duration::from_hours(7 * 24);
const PICTURE_EXTENSIONS: [&str; 3] = ["jpg", "jpeg", "png"];
const REFUSED: [u16; 2] = [403, 429];
const MISSING: u16 = 404;
const BLOB: &str = "blob";

#[derive(Deserialize)]
struct Tree {
    tree: Vec<TreeEntry>,
}

#[derive(Deserialize)]
struct TreeEntry {
    path: String,
    #[serde(rename = "type")]
    kind: String,
    size: Option<u64>,
}

fn is_name_part(part: &str) -> bool {
    !part.is_empty()
        && part != "."
        && part != ".."
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn repo_of(args: &Value) -> Result<String, CmdError> {
    let wrong = || CmdError::bad_request("repo: \"owner/repo\"".into());
    let repo = args.get("repo").and_then(Value::as_str).ok_or_else(wrong)?;
    let (owner, name) = repo.split_once('/').ok_or_else(wrong)?;
    if is_name_part(owner) && is_name_part(name) {
        Ok(repo.to_string())
    } else {
        Err(wrong())
    }
}

fn is_picture(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, extension)| {
        PICTURE_EXTENSIONS
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known))
    })
}

fn pictures(repo: &str, trees_answer: &[u8]) -> Result<Value, serde_json::Error> {
    let tree: Tree = serde_json::from_slice(trees_answer)?;
    let pictures: Vec<Value> = tree
        .tree
        .iter()
        .filter(|entry| entry.kind == BLOB && is_picture(&entry.path))
        .map(|entry| {
            let lfs_pointer = entry.size.is_some_and(|size| size < LFS_POINTER_BELOW);
            json!({
                "name": picture_name(&entry.path),
                "url": picture_url(repo, &entry.path, lfs_pointer),
                "bytes": if lfs_pointer { None } else { entry.size },
            })
        })
        .collect();
    Ok(json!({"pictures": pictures}))
}

fn cache_file(repo: &str) -> PathBuf {
    xdg::dir("XDG_CACHE_HOME", ".cache")
        .join("mars/wallpapers")
        .join(format!("{}.json", repo.replace('/', "__")))
}

fn fresh_cached(file: &Path) -> Option<Value> {
    let modified = fs::metadata(file).and_then(|meta| meta.modified()).ok()?;
    let age = SystemTime::now()
        .duration_since(modified)
        .unwrap_or_default();
    if age > KEPT_FOR {
        return None;
    }
    let text = fs::read(file).ok()?;
    serde_json::from_slice(&text)
        .inspect_err(|error| log::info!("{}: {error}, fetched again", file.display()))
        .ok()
}

fn kept(file: &Path, listing: &Value) {
    let Some(folder) = file.parent() else { return };
    let temporary = file.with_extension("json.tmp");
    let written = fs::create_dir_all(folder)
        .and_then(|()| fs::File::create(&temporary))
        .and_then(|mut out| out.write_all(listing.to_string().as_bytes()))
        .and_then(|()| fs::rename(&temporary, file));
    if let Err(error) = written {
        log::warn!("{}: {error}", file.display());
    }
}

fn fetched(repo: &str, http: &dyn Http) -> Result<Value, CmdError> {
    let url = format!("{API}/{repo}/git/trees/HEAD?recursive=1");
    let answer = http.get(&url).map_err(|error| match error {
        HttpErr::Status(code) if REFUSED.contains(&code) => {
            CmdError::new("failed", "GitHub is busy. Try again later.".into())
        }
        HttpErr::Status(MISSING) => CmdError::not_found(format!("No collection {repo}")),
        HttpErr::Status(code) => CmdError::new("failed", format!("GitHub answered {code}")),
        HttpErr::Offline(why) => {
            log::info!("{url}: {why}");
            CmdError::unavailable("Offline".into())
        }
    })?;
    pictures(repo, &answer)
        .map_err(|error| CmdError::new("failed", format!("GitHub's answer: {error}")))
}

fn listing(repo: &str, http: &dyn Http) -> Result<Value, CmdError> {
    let file = cache_file(repo);
    if let Some(cached) = fresh_cached(&file) {
        return Ok(cached);
    }
    let listing = fetched(repo, http)?;
    kept(&file, &listing);
    Ok(listing)
}

pub(super) async fn first_picture(repo: String) -> Result<Option<String>, CmdError> {
    let listed = tokio::task::spawn_blocking(move || listing(&repo, http::from_env().as_ref()))
        .await
        .map_err(|error| CmdError::new("internal", error.to_string()))??;
    Ok(listed["pictures"][0]["url"].as_str().map(String::from))
}

pub(super) async fn answer(cmd: Cmd) {
    let repo = match repo_of(&cmd.args) {
        Ok(repo) => repo,
        Err(error) => return cmd.reply.err(error),
    };
    let listed = tokio::task::spawn_blocking(move || listing(&repo, http::from_env().as_ref()))
        .await
        .unwrap_or_else(|error| Err(CmdError::new("internal", error.to_string())));
    cmd.reply.send(listed);
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECORDED: &str = include_str!("../../../tests/fixtures/wallpaper_trees.json");

    #[test]
    fn only_pictures_are_listed_and_lfs_pointers_go_to_the_media_host() {
        let listed = pictures("dharmx/walls", RECORDED.as_bytes()).unwrap();
        let pictures = listed["pictures"].as_array().unwrap();
        let names: Vec<&str> = pictures
            .iter()
            .map(|picture| picture["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "a black and white drawing of a person with a blindfold",
                "a black and white drawing of a woman in a black and white dress",
                "a face in a blue light",
                "a lake at dusk",
            ]
        );
        assert_eq!(
            pictures[0]["url"],
            "https://raw.githubusercontent.com/dharmx/walls/HEAD/abstract/a_black_and_white_drawing_of_a_person_with_a_blindfold.png"
        );
        assert_eq!(pictures[0]["bytes"], 399_164);
        assert_eq!(
            pictures[3]["url"],
            "https://media.githubusercontent.com/media/dharmx/walls/HEAD/lfs/a_lake%20at%20dusk.jpg"
        );
        assert_eq!(pictures[3]["bytes"], Value::Null);
    }

    #[test]
    fn only_owner_slash_repo_is_asked_for() {
        for bad in [
            json!({}),
            json!({"repo": "walls"}),
            json!({"repo": "../x"}),
            json!({"repo": "a/b/c"}),
            json!({"repo": "a/.."}),
        ] {
            assert!(repo_of(&bad).is_err(), "{bad}");
        }
        assert_eq!(
            repo_of(&json!({"repo": "dharmx/walls"})).unwrap(),
            "dharmx/walls"
        );
    }
}
