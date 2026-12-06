use std::sync::Arc;

use serde_json::{Value, json};

use super::names;
use super::repo_listings::{RepoListings, RepoPicture};
use super::scheme_collections::SchemeCollections;
use crate::mailbox::{Cmd, CmdError};
use mars_wallpaper_collections::{COLLECTION_FORMS, Collection, NotACollection};

fn collection_of(args: &Value) -> Result<Collection, CmdError> {
    let wrong = || CmdError::bad_request(format!("repo: {COLLECTION_FORMS}"));
    let collection = args.get("repo").and_then(Value::as_str).ok_or_else(wrong)?;
    collection.parse().map_err(|_: NotACollection| wrong())
}

#[must_use]
fn reply_of(
    collection: &Collection,
    pictures: &[RepoPicture],
    scheme_collections: &SchemeCollections,
) -> Value {
    let pictures: Vec<Value> = pictures
        .iter()
        .filter(|picture| collection.holds(&picture.path))
        .map(|picture| {
            let origin = names::origin_of_url(&picture.url);
            json!({
                "name": names::picture_name(&picture.path),
                "url": picture.url,
                "bytes": picture.bytes,
                "made_for": scheme_collections.schemes_made_for(&origin),
                "origin": origin,
            })
        })
        .collect();
    json!({"pictures": pictures})
}

pub(super) async fn first_picture(
    listings: &RepoListings,
    collection: &str,
) -> Result<Option<String>, CmdError> {
    let collection: Collection = collection
        .parse()
        .map_err(|error: NotACollection| CmdError::new("failed", error.to_string()))?;
    let pictures = listings.pictures_to_pick_from(&collection).await?;
    let first = pictures
        .into_iter()
        .find(|picture| collection.holds(&picture.path));
    Ok(first.map(|picture| picture.url))
}

pub(super) async fn answer(
    cmd: Cmd,
    listings: Arc<RepoListings>,
    scheme_collections: Arc<SchemeCollections>,
) {
    let collection = match collection_of(&cmd.args) {
        Ok(collection) => collection,
        Err(error) => return cmd.reply.err(error),
    };
    let listed = listings
        .pictures_to_browse(&collection)
        .await
        .map(|pictures| reply_of(&collection, &pictures, &scheme_collections));
    cmd.reply.send(listed);
}

#[cfg(test)]
mod tests {
    use super::*;

    use mars_wallpaper_collections::Tree;

    const RECORDED: &str = include_str!("../../../tests/fixtures/wallpaper_trees.json");

    fn listed(collection: &str, scheme_collections: &SchemeCollections) -> Value {
        let tree: Tree = serde_json::from_str(RECORDED).unwrap();
        let collection: Collection = collection.parse().unwrap();
        let pictures = RepoPicture::all_in(&tree, &collection);
        reply_of(&collection, &pictures, scheme_collections)
    }

    #[test]
    fn only_pictures_are_listed_and_lfs_pointers_go_to_the_media_host() {
        let reply = listed("dharmx/walls", &SchemeCollections::default());
        let pictures = reply["pictures"].as_array().unwrap();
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
    fn each_picture_tells_its_origin_and_the_schemes_it_is_made_for() {
        let published = json!({"schemes": [
            {"id": "lake", "name": "Lake", "wallpapers": ["dharmx/walls/lfs"]},
            {"id": "plain", "name": "Plain", "wallpapers": []},
        ]});
        let told = listed("dharmx/walls", &SchemeCollections::from_listing(published));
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
    fn a_folder_collection_answers_only_the_pictures_under_it() {
        let folder = listed("dharmx/walls/lfs", &SchemeCollections::default());
        let pictures = folder["pictures"].as_array().unwrap();
        assert_eq!(pictures.len(), 1);
        assert_eq!(pictures[0]["origin"], "dharmx/walls/lfs/a_lake at dusk.jpg");
        assert!(pictures[0].get("sha").is_none());
    }

    #[test]
    fn only_a_collection_name_is_asked_for() {
        for bad in [json!({}), json!({"repo": 7}), json!({"repo": "../x"})] {
            assert!(collection_of(&bad).is_err(), "{bad}");
        }
        let asked = collection_of(&json!({"repo": "krishna4a6av/Wallpapers/Oxocarbon"})).unwrap();
        assert_eq!(asked.as_str(), "krishna4a6av/Wallpapers/Oxocarbon");
    }
}
