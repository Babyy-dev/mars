const RAW: &str = "https://raw.githubusercontent.com/";
const LFS: &str = "https://media.githubusercontent.com/media/";
const BRANCH: &str = "HEAD";

#[must_use]
pub(super) fn picture_name(path: &str) -> String {
    let file = path.rsplit('/').next().unwrap_or(path);
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    let words: Vec<&str> = stem
        .split(['-', '_', ' '])
        .filter(|word| !word.is_empty())
        .collect();
    words.join(" ")
}

#[must_use]
pub(super) fn picture_url(repo: &str, path: &str, lfs_pointer: bool) -> String {
    let host = if lfs_pointer { LFS } else { RAW };
    let path = crate::util::http::quote(path, crate::util::http::Quoting::Path);
    format!("{host}{repo}/{BRANCH}/{path}")
}

#[must_use]
pub(super) fn origin_of_url(url: &str) -> String {
    let Some(in_repo) = url.strip_prefix(RAW).or_else(|| url.strip_prefix(LFS)) else {
        return url.to_string();
    };
    let mut parts = in_repo.splitn(4, '/');
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(owner), Some(repo), Some(_branch), Some(path)) => {
            format!(
                "{owner}/{repo}/{}",
                crate::util::file_uri::percent_decode_lossy(path)
            )
        }
        _ => url.to_string(),
    }
}

#[must_use]
pub(super) fn is_inside(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder)
        .is_some_and(|rest| rest.starts_with('/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_read_as_words_and_urls_lead_back_to_the_repo_path() {
        assert_eq!(
            picture_name("abstract/a_face-in  blue.light.jpeg"),
            "a face in blue.light"
        );
        let url = picture_url("dharmx/walls", "lfs/a lake.jpg", true);
        assert_eq!(
            url,
            "https://media.githubusercontent.com/media/dharmx/walls/HEAD/lfs/a%20lake.jpg"
        );
        assert_eq!(origin_of_url(&url), "dharmx/walls/lfs/a lake.jpg");
        assert!(is_inside("dharmx/walls/lfs/a lake.jpg", "dharmx/walls/lfs"));
        assert!(is_inside("dharmx/walls/lfs/a lake.jpg", "dharmx/walls"));
        assert!(!is_inside("dharmx/walls/lfs/a lake.jpg", "dharmx/walls/l"));
        assert!(!is_inside("dharmx/wallsx/a.jpg", "dharmx/walls"));
        assert_eq!(
            origin_of_url("https://example.org/x.png"),
            "https://example.org/x.png"
        );
    }
}
