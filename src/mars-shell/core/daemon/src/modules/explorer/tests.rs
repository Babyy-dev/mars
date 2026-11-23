use std::path::Path;

use super::file_manager1::{Remote, local_path};
use super::request::{self, Front, Request};

fn mounts() -> Vec<String> {
    vec![
        "smb-share:server=nas,share=photos".into(),
        "sftp:host=box,user=me".into(),
        "sftp:host=other,port=2222".into(),
    ]
}

#[test]
fn file_uris_decode_to_paths() {
    assert_eq!(
        local_path("file:///t/a%3Bb", &[]).as_deref(),
        Some("/t/a;b")
    );
    assert_eq!(
        local_path("file://localhost/t/a", &[]).as_deref(),
        Some("/t/a")
    );
    assert_eq!(local_path("file://elsewhere/t/a", &[]), None);
    assert_eq!(local_path("file:///t/%ff", &[]), None, "not UTF-8: dropped");
    assert_eq!(local_path("http://host/a", &[]), None);
    assert_eq!(local_path("/t/a", &[]), None, "a bus caller sends URIs");
}

#[test]
fn network_uris_map_to_their_mounted_folder() {
    let gvfs = Path::new("/run/user/1/gvfs");
    let mapped = |uri: &str| Remote::of(uri)?.mounted_at(&mounts(), gvfs);
    assert_eq!(
        mapped("smb://NAS/photos/2024/a%20b.jpg"),
        Some(gvfs.join("smb-share:server=nas,share=photos/2024/a b.jpg"))
    );
    assert_eq!(
        mapped("sftp://me@box/home/me"),
        Some(gvfs.join("sftp:host=box,user=me/home/me"))
    );
    assert_eq!(
        mapped("sftp://other:2222/srv"),
        Some(gvfs.join("sftp:host=other,port=2222/srv"))
    );
    assert_eq!(mapped("sftp://x/y"), None, "not mounted");
    assert_eq!(mapped("sftp://you@box/y"), None, "another user's mount");
    assert_eq!(mapped("smb://nas/music/a"), None, "another share");
    assert_eq!(mapped("smb://nas/photos/../../etc"), None);
    assert_eq!(mapped("smb://nas/photos/a%2F..%2Fb"), None);
}

#[test]
fn front_door_words_make_one_request() {
    assert_eq!(
        request::front(&[
            "open",
            "/t",
            "file:///u%20v",
            "--select",
            "/t/a",
            "/t/b",
            "--token",
            "T"
        ]),
        Some(Front::Open(Request {
            folders: vec!["/t".into(), "/u v".into()],
            items: vec!["/t/a".into(), "/t/b".into()],
            properties: Vec::new(),
            token: Some("T".into()),
        }))
    );
    assert_eq!(
        request::front(&["open", "relative", "trash:", "phone://KEY/"]),
        Some(Front::Open(Request {
            folders: vec!["trash:".into(), "phone://KEY/".into()],
            ..Request::default()
        }))
    );
    assert_eq!(
        request::front(&["open"]),
        Some(Front::Open(Request::default()))
    );
    assert_eq!(request::front(&["toggle"]), Some(Front::Toggle));
    assert_eq!(request::front(&["close"]), Some(Front::Close));
    assert_eq!(request::front(&["send"]), None);
}

#[test]
fn items_and_properties_are_paths_only() {
    let cleaned = Request {
        folders: vec!["~/x".into()],
        items: vec!["trash:".into(), "/a".into()],
        properties: vec!["file:///b".into()],
        token: Some(String::new()),
    }
    .cleaned();
    assert_eq!(
        cleaned,
        Request {
            folders: Vec::new(),
            items: vec!["/a".into()],
            properties: vec!["/b".into()],
            token: None,
        }
    );
}
