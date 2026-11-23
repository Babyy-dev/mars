use serde_json::{Value, json};

use super::clip;

async fn offered(paths: &[&str], cut: bool) -> Value {
    clip::offer(json!({"paths": paths, "cut": cut}))
        .await
        .unwrap()["types"]
        .clone()
}

async fn pasted(types: Value) -> Value {
    clip::pasted(json!({"types": types})).await.unwrap()
}

#[tokio::test]
async fn a_copy_is_offered_in_every_format_other_apps_read() {
    let types = offered(&["/home/a b/ü#1.png", "/srv/x"], false).await;
    assert_eq!(
        types,
        json!({
            "x-special/gnome-copied-files":
                "copy\nfile:///home/a%20b/%C3%BC%231.png\nfile:///srv/x",
            "text/uri-list": "file:///home/a%20b/%C3%BC%231.png\r\nfile:///srv/x\r\n",
            "text/plain;charset=utf-8": "/home/a b/ü#1.png\n/srv/x",
        })
    );
}

#[tokio::test]
async fn a_cut_is_marked_for_both_kinds_of_reader() {
    let types = offered(&["/a"], true).await;
    assert_eq!(types["x-special/gnome-copied-files"], "cut\nfile:///a");
    assert_eq!(types["application/x-kde-cutselection"], "1");
}

#[tokio::test]
async fn an_offer_needs_entries() {
    for args in [
        json!({"paths": []}),
        json!({"paths": ["relative"]}),
        json!({"paths": ["/a"], "cut": "yes"}),
    ] {
        assert_eq!(clip::offer(args).await.unwrap_err().code, "bad_request");
    }
}

#[tokio::test]
async fn entries_inside_an_archive_are_offered_as_text_only() {
    let folder = std::env::temp_dir().join(format!("mars-clip-packed-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("a.zip"), b"PK").unwrap();
    let inner = folder.join("a.zip/dir/x.txt");
    let types = offered(&[inner.to_str().unwrap()], false).await;
    assert_eq!(
        types,
        json!({"text/plain;charset=utf-8": inner.to_string_lossy()})
    );
    let pasted = pasted(types).await;
    assert_eq!(pasted["paths"], json!([inner.to_string_lossy()]));
    std::fs::remove_dir_all(folder).unwrap();
}

#[tokio::test]
async fn our_own_offer_pastes_back_as_the_same_paths() {
    let paths = ["/home/a b/ü#1.png", "/srv/x"];
    for cut in [false, true] {
        let reply = pasted(offered(&paths, cut).await).await;
        assert_eq!(reply, json!({"paths": paths, "cut": cut}));
    }
}

#[tokio::test]
async fn a_uri_list_with_the_cut_flag_is_a_cut() {
    let reply = pasted(json!({
        "text/uri-list": "# from elsewhere\r\nfile://localhost/a%20b\r\nfile:///c\r\n",
        "application/x-kde-cutselection": "1\n",
    }))
    .await;
    assert_eq!(reply, json!({"paths": ["/a b", "/c"], "cut": true}));
}

#[tokio::test]
async fn the_copied_files_list_wins_over_the_uri_list() {
    let reply = pasted(json!({
        "x-special/gnome-copied-files": "copy\nfile:///first",
        "text/uri-list": "file:///second",
        "application/x-kde-cutselection": "1",
    }))
    .await;
    assert_eq!(reply, json!({"paths": ["/first"], "cut": false}));
}

#[tokio::test]
async fn plain_text_pastes_only_when_every_line_names_a_file() {
    let paths = pasted(json!({"text/plain": "/a\n  file:///b%20c \n\n"})).await;
    assert_eq!(paths, json!({"paths": ["/a", "/b c"], "cut": false}));
    let prose = pasted(json!({"text/plain;charset=utf-8": "/a\nsee you at 5"})).await;
    assert_eq!(prose, json!({"paths": [], "cut": false}));
}

#[tokio::test]
async fn unmounted_shares_and_other_hosts_are_refused() {
    let refused = |uri: &str| clip::pasted(json!({"types": {"text/uri-list": uri}}));
    assert_eq!(
        refused("smb://no-such-host.invalid/share/a")
            .await
            .unwrap_err()
            .code,
        "not_mounted"
    );
    assert_eq!(
        refused("file://elsewhere/a").await.unwrap_err().code,
        "not_a_file"
    );
    assert_eq!(
        refused("https://example.com/a.png").await.unwrap_err().code,
        "not_a_file"
    );
}

#[tokio::test]
async fn pasting_needs_the_offered_types() {
    let refused = clip::pasted(json!({})).await.unwrap_err();
    assert_eq!(refused.code, "bad_request");
}
