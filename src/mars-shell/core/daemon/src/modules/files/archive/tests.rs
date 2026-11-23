use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde_json::{Value, json};

use super::index::{Index, NodeKind};
use crate::util::helper::{Helper, HelperError, Reply, wire_path};

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let root = std::env::temp_dir().join(format!("mars-archive-{name}-{}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        fs::create_dir_all(&root).unwrap();
        Scratch(root)
    }

    fn dir(&self, name: &str) -> PathBuf {
        let dir = self.0.join(name);
        fs::create_dir_all(&dir).unwrap();
        dir
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn run(program: &str, args: &[&str], at: &Path) {
    let status = Command::new(program)
        .args(args)
        .current_dir(at)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(status.success(), "{program} {args:?}");
}

fn source_tree(scratch: &Scratch) -> PathBuf {
    let src = scratch.dir("src");
    let dir = src.join("dir");
    fs::create_dir_all(dir.join("sub")).unwrap();
    fs::write(dir.join("a.txt"), b"hello\n").unwrap();
    fs::write(dir.join("name with space.txt"), b"x").unwrap();
    fs::write(dir.join("new\nline.txt"), b"nl").unwrap();
    fs::write(dir.join("ünïcödé.txt"), b"u").unwrap();
    fs::write(dir.join("sub/zeros.bin"), vec![0_u8; 300_000]).unwrap();
    symlink("a.txt", dir.join("ok-link")).unwrap();
    src
}

fn made_archives(scratch: &Scratch) -> Vec<PathBuf> {
    let src = source_tree(scratch);
    let out = scratch.dir("out");
    let at = |name: &str| out.join(name).to_string_lossy().into_owned();
    run("bsdtar", &["-cf", &at("t.tar"), "dir"], &src);
    run("bsdtar", &["-czf", &at("t.tar.gz"), "dir"], &src);
    run("bsdtar", &["-cJf", &at("t.tar.xz"), "dir"], &src);
    run("bsdtar", &["--zstd", "-cf", &at("t.tar.zst"), "dir"], &src);
    run(
        "bsdtar",
        &["--format=iso9660", "-cf", &at("t.iso"), "dir"],
        &src,
    );
    run(
        "bsdtar",
        &["--format=cpio", "-cf", &at("t.cpio"), "dir"],
        &src,
    );
    run("zip", &["-qry", &at("t.zip"), "dir"], &src);
    run(
        "7z",
        &["a", "-bd", "-snl", "-ms=on", &at("t.7z"), "dir"],
        &src,
    );
    [
        "t.tar",
        "t.tar.gz",
        "t.tar.xz",
        "t.tar.zst",
        "t.iso",
        "t.cpio",
        "t.zip",
        "t.7z",
    ]
    .iter()
    .map(|name| out.join(name))
    .collect()
}

async fn called(op: &str, args: Value) -> (Result<Value, HelperError>, Vec<Value>) {
    let mut call = Helper::spawn(Duration::ZERO)
        .unwrap()
        .call(op, args)
        .unwrap();
    let mut notes = Vec::new();
    loop {
        match call.next().await {
            Reply::Note(note) => notes.push(note),
            Reply::Done(done) => return (Ok(done), notes),
            Reply::Failed(failure) => return (Err(HelperError::Failed(failure)), notes),
            Reply::Gone => return (Err(HelperError::Gone), notes),
        }
    }
}

async fn indexed(archive: &Path) -> Index {
    let (done, notes) = called("archives.list", json!({"archive": wire_path(archive)})).await;
    done.unwrap();
    let format = notes
        .last()
        .and_then(|note| note["format"].as_str())
        .unwrap_or_default();
    let mut index = Index::new(format);
    for note in &notes {
        index.add_all(note["entries"].as_array().unwrap());
    }
    index
}

fn failure_code(result: Result<Value, HelperError>) -> String {
    match result {
        Err(HelperError::Failed(failure)) => failure.code,
        other => panic!("expected a failure, got {other:?}"),
    }
}

fn is_iso(archive: &Path) -> bool {
    archive.extension().is_some_and(|suffix| suffix == "iso")
}

#[tokio::test]
async fn every_format_lists_as_folders_with_exact_names() {
    let scratch = Scratch::new("formats");
    for archive in made_archives(&scratch) {
        let index = indexed(&archive).await;
        let named = archive.display();
        assert!(index.is_folder("dir"), "{named}");
        let a = index
            .node("dir/a.txt")
            .unwrap_or_else(|| panic!("{named}: a.txt"));
        assert_eq!((a.kind, a.size), (NodeKind::File, Some(6)), "{named}");
        for name in [
            "dir/name with space.txt",
            "dir/new\nline.txt",
            "dir/ünïcödé.txt",
        ] {
            assert!(index.node(name).is_some(), "{named}: {name:?}");
        }
        let zeros = index.node("dir/sub/zeros.bin").and_then(|node| node.size);
        assert_eq!(zeros, Some(300_000), "{named}");
        if !is_iso(&archive) {
            let link = index.node("dir/ok-link").map(|node| node.kind);
            assert_eq!(link, Some(NodeKind::Link), "{named}");
        }
        assert_eq!(index.skipped, 0, "{named}");
    }
}

#[tokio::test]
async fn zip_names_without_the_utf8_flag_read_as_cp437() {
    let scratch = Scratch::new("cp437");
    let src = scratch.dir("src");
    fs::write(
        src.join(std::ffi::OsStr::from_bytes(b"Gr\x81\xe1e.txt")),
        b"x",
    )
    .unwrap();
    let archive = scratch.0.join("old.zip");
    run(
        "sh",
        &["-c", &format!("zip -q '{}' Gr*", archive.display())],
        &src,
    );
    let index = indexed(&archive).await;
    assert!(index.node("Grüße.txt").is_some());
}

fn evil_tar(scratch: &Scratch) -> PathBuf {
    let src = scratch.dir("evil-src");
    let outside = scratch.dir("outside");
    fs::create_dir_all(src.join("ok")).unwrap();
    fs::write(src.join("ok/fine.txt"), b"x").unwrap();
    fs::write(src.join("escape.txt"), b"x").unwrap();
    fs::write(src.join("pwn.txt"), b"pwn").unwrap();
    symlink(&outside, src.join("link")).unwrap();
    let archive = scratch.0.join("evil.tar");
    let script = format!(
        "bsdtar -cf '{}' -P -s '|^pwn.txt$|link/pwn.txt|' -s '|^escape.txt$|../escape.txt|' link pwn.txt escape.txt ok",
        archive.display()
    );
    run("sh", &["-c", &script], &src);
    archive
}

#[tokio::test]
async fn climbing_names_are_counted_and_nothing_lands_outside() {
    let scratch = Scratch::new("evil");
    let archive = evil_tar(&scratch);
    let index = indexed(&archive).await;
    assert_eq!(index.skipped, 2);
    assert!(index.node("link/pwn.txt").is_none());
    assert!(index.node("ok/fine.txt").is_some());
    let staging = scratch.dir("staging");
    let (done, _) = called(
        "archives.extract",
        json!({"archive": wire_path(&archive), "into": wire_path(&staging)}),
    )
    .await;
    assert_eq!(fs::read_dir(scratch.0.join("outside")).unwrap().count(), 0);
    assert!(!scratch.0.join("escape.txt").exists());
    assert!(
        staging
            .join("link")
            .symlink_metadata()
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(done.unwrap()["refused"], 1);
    assert!(staging.join("ok/fine.txt").exists());
}

#[tokio::test]
async fn picked_entries_land_without_their_parents() {
    let scratch = Scratch::new("picks");
    let archives = made_archives(&scratch);
    for archive in archives.iter().filter(|archive| !is_iso(archive)) {
        let named = archive.file_name().unwrap().to_string_lossy().into_owned();
        let staging = scratch.dir(&format!("staging-{named}"));
        let args = json!({
            "archive": wire_path(archive),
            "into": wire_path(&staging),
            "picks": ["dir/sub", "dir/a.txt"],
            "strip": "dir",
        });
        let (done, _) = called("archives.extract", args).await;
        assert_eq!(done.unwrap()["bytes"], 300_006, "{named}");
        assert_eq!(fs::read(staging.join("a.txt")).unwrap(), b"hello\n");
        assert_eq!(
            fs::metadata(staging.join("sub/zeros.bin")).unwrap().len(),
            300_000
        );
        assert!(!staging.join("dir").exists(), "{named}");
        assert!(!staging.join("ok-link").exists(), "{named}");
    }
}

#[tokio::test]
async fn unpacking_past_the_limit_stops() {
    let scratch = Scratch::new("bomb");
    let archives = made_archives(&scratch);
    let archive = archives
        .iter()
        .find(|archive| archive.ends_with("t.tar.gz"))
        .unwrap();
    let staging = scratch.dir("staging");
    let args =
        json!({"archive": wire_path(archive), "into": wire_path(&staging), "limit": 100_000});
    let (done, _) = called("archives.extract", args).await;
    assert_eq!(failure_code(done), "bomb");
}

#[tokio::test]
async fn encrypted_entries_need_the_password() {
    let scratch = Scratch::new("encrypted");
    let src = source_tree(&scratch);
    let archive = scratch.0.join("enc.zip");
    run(
        "zip",
        &[
            "-q",
            "-P",
            "secret",
            &archive.to_string_lossy(),
            "dir/a.txt",
        ],
        &src,
    );
    let index = indexed(&archive).await;
    assert!(index.encrypted);
    let staging = scratch.dir("staging");
    let args = |password: Option<&str>| json!({"archive": wire_path(&archive), "into": wire_path(&staging), "password": password});
    let (without, _) = called("archives.extract", args(None)).await;
    assert_eq!(failure_code(without), "encrypted");
    let (wrong, _) = called("archives.extract", args(Some("wrong"))).await;
    assert_eq!(failure_code(wrong), "encrypted");
    let (right, _) = called("archives.extract", args(Some("secret"))).await;
    right.unwrap();
    assert_eq!(fs::read(staging.join("dir/a.txt")).unwrap(), b"hello\n");
}

fn seven_zipped(scratch: &Scratch, src: &Path, name: &str, switches: &[&str]) -> PathBuf {
    let archive = scratch.0.join(name);
    let mut args = vec!["a", "-bd", "-psecret"];
    args.extend_from_slice(switches);
    let at = archive.to_string_lossy().into_owned();
    args.extend([at.as_str(), "dir/a.txt", "dir/sub"]);
    run("7z", &args, src);
    archive
}

#[tokio::test]
async fn encrypted_7z_lists_and_unpacks_through_the_7z_tool() {
    let scratch = Scratch::new("encrypted-7z");
    let src = source_tree(&scratch);
    for (name, switches) in [("content.7z", &[][..]), ("headers.7z", &["-mhe=on"][..])] {
        let archive = seven_zipped(&scratch, &src, name, switches);
        let listing = |password: Option<&str>| {
            called(
                "archives.list",
                json!({"archive": wire_path(&archive), "password": password}),
            )
        };
        if name == "headers.7z" {
            assert_eq!(failure_code(listing(None).await.0), "encrypted");
            assert_eq!(failure_code(listing(Some("wrong")).await.0), "encrypted");
        }
        let (done, notes) = listing(Some("secret")).await;
        done.unwrap();
        let names: Vec<&str> = notes
            .iter()
            .flat_map(|note| note["entries"].as_array().unwrap())
            .filter_map(|entry| entry[0].as_str())
            .collect();
        assert!(names.contains(&"dir/a.txt"), "{name}: {names:?}");
        assert!(names.contains(&"dir/sub/zeros.bin"), "{name}: {names:?}");

        let staging = scratch.dir(&format!("staging-{name}"));
        let args = |password: Option<&str>| {
            json!({
                "archive": wire_path(&archive),
                "into": wire_path(&staging),
                "picks": ["dir/a.txt"],
                "strip": "dir",
                "limit": 1_000_000,
                "password": password,
            })
        };
        let (without, _) = called("archives.extract", args(None)).await;
        assert_eq!(failure_code(without), "encrypted", "{name}");
        let (wrong, _) = called("archives.extract", args(Some("wrong"))).await;
        assert_eq!(failure_code(wrong), "encrypted", "{name}");
        let (right, _) = called("archives.extract", args(Some("secret"))).await;
        right.unwrap();
        let mut landed: Vec<String> = fs::read_dir(&staging)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        landed.sort();
        assert_eq!(landed, ["a.txt"], "{name}");
        assert_eq!(fs::read(staging.join("a.txt")).unwrap(), b"hello\n");

        let tiny = called(
            "archives.extract",
            json!({"archive": wire_path(&archive), "into": wire_path(&scratch.dir(&format!("bomb-{name}"))),
                   "limit": 1_000, "password": "secret"}),
        )
        .await
        .0;
        assert_eq!(failure_code(tiny), "bomb", "{name}");
    }
}

#[test]
fn only_regular_files_browse_as_archives() {
    let scratch = Scratch::new("fifo");
    let fifo = scratch.0.join("x.zip");
    run("mkfifo", &[&fifo.to_string_lossy()], &scratch.0);
    let real = scratch.0.join("y.zip");
    fs::write(&real, b"PK").unwrap();
    let mime = super::super::mime::MimeDb::from_folders(vec![PathBuf::from("/usr/share/mime")]);
    let thumbs = super::super::thumbs::ThumbnailCache::shared();
    let readers = super::super::listing::Readers {
        mime: &mime,
        thumbs: &thumbs,
    };
    assert_ne!(
        readers.entry(&scratch.0, "x.zip").unwrap().contents,
        super::super::listing::Contents::Archive
    );
    assert_eq!(
        readers.entry(&scratch.0, "y.zip").unwrap().contents,
        super::super::listing::Contents::Archive
    );
}
