use mars_fetch::http::{self, Quoting};

use crate::collection::repo_and_rest;

const RAW: &str = "https://raw.githubusercontent.com/";
const LFS: &str = "https://media.githubusercontent.com/media/";
pub(crate) const BRANCH: &str = "HEAD";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Storage {
    Git,
    Lfs,
}

pub struct RepoFile<'url> {
    pub repo: &'url str,
    pub quoted_path: &'url str,
}

#[must_use]
pub(crate) fn picture_url(repo: &str, path: &str, storage: Storage) -> String {
    let host = match storage {
        Storage::Git => RAW,
        Storage::Lfs => LFS,
    };
    let path = http::quote(path, Quoting::Path);
    format!("{host}{repo}/{BRANCH}/{path}")
}

#[must_use]
pub fn repo_file_of_url(url: &str) -> Option<RepoFile<'_>> {
    let in_repo = url.strip_prefix(RAW).or_else(|| url.strip_prefix(LFS))?;
    let (repo, Some(at_branch)) = repo_and_rest(in_repo) else {
        return None;
    };
    let (_branch, quoted_path) = at_branch.split_once('/')?;
    Some(RepoFile { repo, quoted_path })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_url_leads_back_to_its_repo_and_path() {
        let url = picture_url("dharmx/walls", "lfs/a lake.jpg", Storage::Lfs);
        assert_eq!(
            url,
            "https://media.githubusercontent.com/media/dharmx/walls/HEAD/lfs/a%20lake.jpg"
        );
        let file = repo_file_of_url(&url).unwrap();
        assert_eq!(
            (file.repo, file.quoted_path),
            ("dharmx/walls", "lfs/a%20lake.jpg")
        );
        assert_eq!(
            picture_url("dharmx/walls", "abstract/x.png", Storage::Git),
            "https://raw.githubusercontent.com/dharmx/walls/HEAD/abstract/x.png"
        );
        assert!(repo_file_of_url("https://example.org/x.png").is_none());
        assert!(repo_file_of_url("https://raw.githubusercontent.com/a/b/HEAD").is_none());
    }
}
