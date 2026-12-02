use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use serde::Deserialize;
use serde_json::{Value, json};

use super::names::{is_inside, origin_of_url, picture_name, picture_url};
use super::scheme_collections::SchemeCollections;
use crate::mailbox::{Cmd, CmdError};
use crate::util::xdg;
use mars_fetch::http::{self, Http, HttpErr};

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

fn collection_of(args: &Value) -> Result<String, CmdError> {
    let wrong = || CmdError::bad_request("repo: \"owner/repo\" or \"owner/repo/folder\"".into());
    let collection = args.get("repo").and_then(Value::as_str).ok_or_else(wrong)?;
    let parts: Vec<&str> = collection.split('/').collect();
    if parts.len() >= 2 && parts.iter().all(|part| is_name_part(part)) {
        Ok(collection.to_string())
    } else {
        Err(wrong())
    }
}

fn repo_and_folder(collection: &str) -> (&str, Option<&str>) {
    match collection.match_indices('/').nth(1) {
        Some((slash, _)) => (&collection[..slash], Some(&collection[slash + 1..])),
        None => (collection, None),
    }
}

fn is_picture(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, extension)| {
        PICTURE_EXTENSIONS
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known))
    })
}

fn pictures(collection: &str, trees_answer: &[u8]) -> Result<Value, serde_json::Error> {
    let (repo, folder) = repo_and_folder(collection);
    let tree: Tree = serde_json::from_slice(trees_answer)?;
    let pictures: Vec<Value> = tree
        .tree
        .iter()
        .filter(|entry| entry.kind == BLOB && is_picture(&entry.path))
        .filter(|entry| folder.is_none_or(|folder| is_inside(&entry.path, folder)))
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

fn cache_file(collection: &str) -> PathBuf {
    xdg::cache()
        .join("mars/wallpapers")
        .join(format!("{}.json", collection.replace('/', "__")))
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

fn fetched(collection: &str, http: &dyn Http) -> Result<Value, CmdError> {
    let (repo, _) = repo_and_folder(collection);
    let url = format!("{API}/{repo}/git/trees/HEAD?recursive=1");
    let answer = http.get(&url).map_err(|error| match error {
        HttpErr::Status(code) if REFUSED.contains(&code) => {
            CmdError::new("failed", "GitHub is busy. Try again later.".into())
        }
        HttpErr::Status(MISSING) => CmdError::not_found(format!("No collection {collection}")),
        HttpErr::Status(code) => CmdError::new("failed", format!("GitHub answered {code}")),
        HttpErr::TooLarge(_) => CmdError::new("failed", "GitHub's answer was too large".into()),
        HttpErr::Offline(why) | HttpErr::Broken(why) => {
            log::info!("{url}: {why}");
            CmdError::unavailable("Offline".into())
        }
    })?;
    pictures(collection, &answer)
        .map_err(|error| CmdError::new("failed", format!("GitHub's answer: {error}")))
}

fn listing(collection: &str, http: &dyn Http) -> Result<Value, CmdError> {
    let file = cache_file(collection);
    if let Some(cached) = fresh_cached(&file) {
        return Ok(cached);
    }
    let listing = fetched(collection, http)?;
    kept(&file, &listing);
    Ok(listing)
}

pub(super) async fn first_picture(collection: String) -> Result<Option<String>, CmdError> {
    let listed =
        tokio::task::spawn_blocking(move || listing(&collection, http::from_env().as_ref()))
            .await
            .map_err(|error| CmdError::new("internal", error.to_string()))??;
    Ok(listed["pictures"][0]["url"].as_str().map(String::from))
}

fn origins_added(mut listed: Value, scheme_collections: &SchemeCollections) -> Value {
    let Some(pictures) = listed["pictures"].as_array_mut() else {
        return listed;
    };
    for picture in pictures {
        let origin = picture["url"]
            .as_str()
            .map(origin_of_url)
            .unwrap_or_default();
        picture["made_for"] = json!(scheme_collections.schemes_made_for(&origin));
        picture["origin"] = json!(origin);
    }
    listed
}

pub(super) async fn answer(cmd: Cmd, scheme_collections: Arc<SchemeCollections>) {
    let collection = match collection_of(&cmd.args) {
        Ok(collection) => collection,
        Err(error) => return cmd.reply.err(error),
    };
    let listed = tokio::task::spawn_blocking(move || {
        let listed = listing(&collection, http::from_env().as_ref())?;
        Ok(origins_added(listed, &scheme_collections))
    })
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

    fn listed_in(collection: &str) -> Vec<Value> {
        pictures(collection, RECORDED.as_bytes()).unwrap()["pictures"]
            .as_array()
            .unwrap()
            .clone()
    }

    #[test]
    fn a_folder_collection_lists_only_that_folder() {
        let lake = listed_in("dharmx/walls/lfs");
        assert_eq!(lake.len(), 1);
        assert_eq!(
            lake[0]["url"],
            "https://media.githubusercontent.com/media/dharmx/walls/HEAD/lfs/a_lake%20at%20dusk.jpg"
        );
        assert!(listed_in("dharmx/walls/lf").is_empty());
    }

    #[test]
    fn each_picture_tells_its_origin_and_the_schemes_it_is_made_for() {
        let published = json!({"schemes": [
            {"id": "lake", "name": "Lake", "wallpapers": ["dharmx/walls/lfs"]},
            {"id": "plain", "name": "Plain", "wallpapers": []},
        ]});
        let listed = pictures("dharmx/walls", RECORDED.as_bytes()).unwrap();
        let told = origins_added(listed, &SchemeCollections::from_listing(published));
        let pictures = told["pictures"].as_array().unwrap();
        assert_eq!(pictures[3]["origin"], "dharmx/walls/lfs/a_lake at dusk.jpg");
        assert_eq!(pictures[3]["made_for"], json!(["lake"]));
        assert_eq!(pictures[0]["made_for"], json!([]));
        assert!(
            pictures[0]["origin"]
                .as_str()
                .unwrap()
                .starts_with("dharmx/walls/abstract/")
        );
    }

    #[test]
    fn only_owner_slash_repo_or_a_folder_in_it_is_asked_for() {
        for bad in [
            json!({}),
            json!({"repo": "walls"}),
            json!({"repo": "../x"}),
            json!({"repo": "a/.."}),
            json!({"repo": "a/b/../c"}),
            json!({"repo": "a/b/"}),
            json!({"repo": "a/b/c d"}),
        ] {
            assert!(collection_of(&bad).is_err(), "{bad}");
        }
        for good in [
            "dharmx/walls",
            "krishna4a6av/Wallpapers/Oxocarbon",
            "a/b/c/d",
        ] {
            assert_eq!(collection_of(&json!({"repo": good})).unwrap(), good);
        }
    }
}
