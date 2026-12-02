use crate::util::file_uri;
use mars_wallpaper_collections::repo_file_of_url;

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
pub(super) fn origin_of_url(url: &str) -> String {
    match repo_file_of_url(url) {
        Some(file) => format!(
            "{}/{}",
            file.repo,
            file_uri::percent_decode_lossy(file.quoted_path)
        ),
        None => url.to_string(),
    }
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
        assert_eq!(
            origin_of_url(
                "https://media.githubusercontent.com/media/dharmx/walls/HEAD/lfs/a%20lake.jpg"
            ),
            "dharmx/walls/lfs/a lake.jpg"
        );
        assert_eq!(
            origin_of_url("https://example.org/x.png"),
            "https://example.org/x.png"
        );
    }
}
