use serde::Deserialize;

use crate::blob_sha::BlobSha;
use crate::collection::Collection;
use crate::picture_url::{self, BRANCH, Storage};
use mars_fetch::github;

const PICTURE_EXTENSIONS: [&str; 3] = ["jpg", "jpeg", "png"];
const LFS_POINTER_BELOW: u64 = 1024;
const BLOB: &str = "blob";

#[derive(Deserialize)]
pub struct Tree {
    pub sha: String,
    #[serde(default)]
    pub truncated: bool,
    #[serde(rename = "tree")]
    entries: Vec<TreeEntry>,
}

#[derive(Deserialize)]
struct TreeEntry {
    path: String,
    #[serde(rename = "type")]
    kind: String,
    sha: String,
    size: Option<u64>,
}

pub struct ListedPicture<'tree> {
    pub path: &'tree str,
    pub sha: Option<BlobSha>,
    pub url: String,
    pub bytes: Option<u64>,
}

#[must_use]
pub fn trees_url(repo: &str) -> String {
    format!("{}repos/{repo}/git/trees/{BRANCH}?recursive=1", github::API)
}

#[must_use]
fn is_picture(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, extension)| {
        PICTURE_EXTENSIONS
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known))
    })
}

impl TreeEntry {
    #[must_use]
    fn storage(&self) -> Storage {
        if self.size.is_some_and(|size| size < LFS_POINTER_BELOW) {
            Storage::Lfs
        } else {
            Storage::Git
        }
    }
}

impl Tree {
    pub fn pictures_in<'tree>(
        &'tree self,
        collection: &'tree Collection,
    ) -> impl Iterator<Item = ListedPicture<'tree>> {
        self.pictures_where(collection.repo(), |path| collection.holds(path))
    }

    pub fn repo_pictures<'tree>(
        &'tree self,
        collection: &'tree Collection,
    ) -> impl Iterator<Item = ListedPicture<'tree>> {
        self.pictures_where(collection.repo(), |_| true)
    }

    fn pictures_where<'tree>(
        &'tree self,
        repo: &'tree str,
        wanted: impl Fn(&str) -> bool + 'tree,
    ) -> impl Iterator<Item = ListedPicture<'tree>> {
        self.entries
            .iter()
            .filter(|entry| entry.kind == BLOB && is_picture(&entry.path))
            .filter(move |entry| wanted(&entry.path))
            .map(move |entry| {
                let storage = entry.storage();
                ListedPicture {
                    path: &entry.path,
                    sha: entry.sha.parse().ok(),
                    url: picture_url::picture_url(repo, &entry.path, storage),
                    bytes: match storage {
                        Storage::Git => entry.size,
                        Storage::Lfs => None,
                    },
                }
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TREE: &str = r#"{
        "sha": "6bf4d733ebf2b484a37c17d742eb47e5139e6a14",
        "truncated": false,
        "tree": [
            {"path": "abstract", "type": "tree", "sha": "a946"},
            {"path": "README.md", "type": "blob", "sha": "a340", "size": 21262},
            {"path": "abstract/a face.PNG", "type": "blob", "sha": "f9ea64a0ed49593422012eb70da1d7cf5d4fa198", "size": 399164},
            {"path": "lfs/a lake.jpg", "type": "blob", "sha": "5df764a0ed49593422012eb70da1d7cf5d4fa198", "size": 131},
            {"path": "lfsx/b.jpeg", "type": "blob", "sha": "77AA", "size": 50000}
        ]
    }"#;

    type Row = (Option<String>, String, Option<u64>);

    fn rows<'tree>(pictures: impl Iterator<Item = ListedPicture<'tree>>) -> Vec<Row> {
        pictures
            .map(|picture| {
                let sha = picture.sha.as_ref().map(BlobSha::to_string);
                (sha, picture.url, picture.bytes)
            })
            .collect()
    }

    fn listed(collection: &str) -> Vec<Row> {
        let tree: Tree = serde_json::from_str(TREE).unwrap();
        let collection: Collection = collection.parse().unwrap();
        rows(tree.pictures_in(&collection))
    }

    #[test]
    fn only_pictures_are_listed_and_lfs_pointers_go_to_the_media_host() {
        assert_eq!(
            listed("dharmx/walls"),
            [
                (
                    Some("f9ea64a0ed49593422012eb70da1d7cf5d4fa198".to_owned()),
                    "https://raw.githubusercontent.com/dharmx/walls/HEAD/abstract/a%20face.PNG"
                        .to_owned(),
                    Some(399_164)
                ),
                (
                    Some("5df764a0ed49593422012eb70da1d7cf5d4fa198".to_owned()),
                    "https://media.githubusercontent.com/media/dharmx/walls/HEAD/lfs/a%20lake.jpg"
                        .to_owned(),
                    None
                ),
                (
                    None,
                    "https://raw.githubusercontent.com/dharmx/walls/HEAD/lfsx/b.jpeg".to_owned(),
                    Some(50_000)
                ),
            ]
        );
    }

    #[test]
    fn a_folder_collection_lists_only_that_folder() {
        let lake = listed("dharmx/walls/lfs");
        assert_eq!(lake.len(), 1);
        assert_eq!(
            lake[0].0.as_deref(),
            Some("5df764a0ed49593422012eb70da1d7cf5d4fa198")
        );
        assert!(listed("dharmx/walls/lf").is_empty());
    }

    #[test]
    fn a_folder_collections_repo_lists_every_picture_of_the_repo() {
        let tree: Tree = serde_json::from_str(TREE).unwrap();
        let folder: Collection = "dharmx/walls/lfs".parse().unwrap();
        assert_eq!(rows(tree.repo_pictures(&folder)), listed("dharmx/walls"));
    }

    #[test]
    fn the_listing_asks_for_the_whole_tree_at_head() {
        assert_eq!(
            trees_url("dharmx/walls"),
            "https://api.github.com/repos/dharmx/walls/git/trees/HEAD?recursive=1"
        );
    }
}
