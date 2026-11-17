use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde_json::json;
use sha1::{Digest, Sha1};

use super::catalog::{Catalog, Cut, Remote, Source};
use super::choice::{Choice, Chosen, Effective};
use super::fetching;
use super::folder::{self, Job, Placement, Slot};
use super::tests::{chosen, event, names_in, scratch};
use crate::modules::clicks::{CutId, Cuts, Role};
use crate::modules::theme::settings_file::SoundsSetting;
use crate::util::http;

const PACK_TOML: &str = r#"name = "Pack"
repo = "someone/packs"
commit = "16afce45bd7cf12be399e2d1a8d20f221067f534"

[sounds]
"x-mars-key" = { path = "keys/sound.ogg", start_ms = 100, length_ms = 50 }
"x-mars-click" = "mouse/click.wav"

[variants."x-mars-key"]
press = [ { path = "keys/sound.ogg", start_ms = 100, length_ms = 50 }, { path = "keys/a.wav" } ]
release = [ { path = "keys/sound.ogg", start_ms = 180, length_ms = 40 } ]
space = { path = "keys/space.wav" }
enter = { path = "keys/sound.ogg", start_ms = 300, length_ms = 60 }
right = { path = "keys/never.wav" }
pitch = 3

[variants."x-mars-click"]
press = [ { path = "mouse/click.wav" } ]
right = { path = "mouse/right.wav" }

[variants.message]
press = [ { path = "alerts/message.oga" } ]
"#;

const NO_PRESS_TOML: &str = r#"name = "No press"
repo = "someone/packs"
commit = "16afce45bd7cf12be399e2d1a8d20f221067f534"

[sounds]
"x-mars-key" = "keys/a.wav"

[variants."x-mars-key"]
release = [ { path = "keys/a.wav" } ]
"#;

const RAW: &str =
    "https://raw.githubusercontent.com/someone/packs/16afce45bd7cf12be399e2d1a8d20f221067f534";
const SOUNDING_BYTES: &[u8] = b"OggS\0\x02\0\0\0\0\0\0\0\0";

fn pack_catalog(name: &str) -> (PathBuf, Catalog) {
    let dir = scratch(name);
    fs::write(dir.join("pack.toml"), PACK_TOML).unwrap();
    fs::write(dir.join("no-press.toml"), NO_PRESS_TOML).unwrap();
    let catalog = Catalog::read(&dir);
    (dir, catalog)
}

fn remote(path: &str, cut: Option<(u64, u64)>) -> Source {
    Source::Remote(Remote {
        url: format!("{RAW}/{path}"),
        cut: cut.map(|(start, length)| Cut {
            start: Duration::from_millis(start),
            length: Duration::from_millis(length),
        }),
    })
}

#[test]
fn a_pack_lists_its_cuts_by_role_and_the_rest_is_ignored() {
    let (dir, catalog) = pack_catalog("variants-catalog");
    assert_eq!(
        catalog.variants("pack", event("x-mars-key")),
        Some(Cuts {
            press: vec![
                remote("keys/sound.ogg", Some((100, 50))),
                remote("keys/a.wav", None)
            ],
            release: vec![remote("keys/sound.ogg", Some((180, 40)))],
            space: Some(remote("keys/space.wav", None)),
            enter: Some(remote("keys/sound.ogg", Some((300, 60)))),
            backspace: None,
            right: None,
        }),
        "a right-button cut means nothing for keys"
    );
    let clicks = catalog.variants("pack", event("x-mars-click")).unwrap();
    assert_eq!(clicks.right, Some(remote("mouse/right.wav", None)));
    assert_eq!(catalog.variants("pack", event("message")), None);
    assert!(
        !catalog.has("no-press"),
        "a variants table needs its presses"
    );
    assert_eq!(
        catalog.listing()["themes"][0]["sounds"],
        json!(["x-mars-key", "x-mars-click"])
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_picked_pack_brings_its_variants() {
    let (dir, catalog) = pack_catalog("variants-choice");
    let choice = Choice::from_setting(&SoundsSetting {
        theme: None,
        notifications_volume: 0.7,
        system_volume: 0.7,
        picks: [("x-mars-key".to_string(), "pack".to_string())].into(),
    });
    let effective = choice.effective(&catalog);
    let key = effective.0.get(&event("x-mars-key")).unwrap();
    assert_eq!(key.variants.as_ref().unwrap().press.len(), 2);
    assert_eq!(effective.0.get(&event("x-mars-click")), None);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_old_cut_recipe_is_a_different_source() {
    let Source::Remote(cut) = remote("keys/sound.ogg", Some((100, 50))) else {
        unreachable!("a remote was made");
    };
    let old_recipe = format!("{RAW}/keys/sound.ogg#100+50");
    assert_ne!(cut.key(), http::hex(&Sha1::digest(old_recipe.as_bytes())));
}

fn press_id(index: usize) -> CutId {
    CutId {
        role: Role::Press,
        index,
    }
}

fn keys_with_variants(cuts: &Cuts<Source>) -> Effective {
    Effective(BTreeMap::from([(
        event("x-mars-key"),
        Chosen {
            variants: Some(cuts.clone()),
            ..chosen("pack", cuts.press[0].clone())
        },
    )]))
}

fn folder_with_variants(name: &str, cuts: &Cuts<Source>) -> PathBuf {
    let folder = scratch(name);
    let keys = folder.join("variants/x-mars-key");
    fs::create_dir_all(&keys).unwrap();
    fs::create_dir_all(folder.join("variants/x-mars-click")).unwrap();
    fs::create_dir_all(folder.join("stereo")).unwrap();
    fs::write(
        folder.join("variants/x-mars-click/press-0.wav"),
        SOUNDING_BYTES,
    )
    .unwrap();
    fs::write(keys.join("press-7.oga"), SOUNDING_BYTES).unwrap();
    fs::write(folder.join("stereo/x-mars-key.oga"), SOUNDING_BYTES).unwrap();
    let mut variants = serde_json::Map::new();
    for (cut, source) in cuts.entries() {
        let Source::Remote(remote) = source else {
            unreachable!("the fixture's cuts are downloads");
        };
        let file = format!("{cut}.{}", remote.extension());
        fs::write(keys.join(&file), SOUNDING_BYTES).unwrap();
        variants.insert(cut.to_string(), json!({"key": remote.key(), "file": file}));
    }
    let Source::Remote(main) = &cuts.press[0] else {
        unreachable!("the fixture's cuts are downloads");
    };
    let listed = json!({
        "x-mars-key": {"key": main.key(), "file": "x-mars-key.oga"},
        "variants": {"x-mars-key": variants},
    });
    fs::write(folder.join("sources.json"), listed.to_string()).unwrap();
    folder
}

#[tokio::test]
async fn variant_cuts_sit_in_their_own_folder_and_go_when_keys_are_off() {
    let (dir, catalog) = pack_catalog("variants-folder");
    let cuts = catalog.variants("pack", event("x-mars-key")).unwrap();
    let folder = folder_with_variants("variants-placed", &cuts);
    let effective = keys_with_variants(&cuts);
    let before = Placement::read(&folder);
    assert!(
        before.to_fetch(&effective).is_empty(),
        "all on disk already"
    );
    let job = Job {
        folder: folder.clone(),
        before,
        effective: effective.clone(),
    };
    let after = folder::applied(job, async { Ok(()) }).await.unwrap();
    let keys = folder.join("variants/x-mars-key");
    assert_eq!(
        names_in(&keys),
        [
            "enter-0.oga",
            "press-0.oga",
            "press-1.wav",
            "release-0.oga",
            "space-0.wav"
        ]
    );
    assert_eq!(names_in(&folder.join("variants")), ["x-mars-key"]);
    assert_eq!(names_in(&folder.join("stereo")), ["x-mars-key.oga"]);
    assert_eq!(Placement::read(&folder), after);
    assert_eq!(
        after.file_to_play(
            &folder,
            Slot::Variant(event("x-mars-key"), press_id(1)),
            &cuts.press[1]
        ),
        Some(keys.join("press-1.wav"))
    );
    assert_eq!(
        folder::bytes_on_disk(&folder),
        6 * u64::try_from(SOUNDING_BYTES.len()).unwrap()
    );
    let off = Job {
        folder: folder.clone(),
        before: after,
        effective: Effective::default(),
    };
    folder::applied(off, async { Ok(()) }).await.unwrap();
    assert!(!folder.join("variants").exists());
    assert!(names_in(&folder.join("stereo")).is_empty());
    fs::remove_dir_all(folder).unwrap();
    fs::remove_dir_all(dir).unwrap();
}

fn unreachable_remote() -> Remote {
    Remote {
        url: "https://127.0.0.1:9/message.ogg".into(),
        cut: None,
    }
}

async fn applied_over(folder: &Path, installed: &[u8]) -> Result<Placement, &'static str> {
    let remote = unreachable_remote();
    fs::create_dir_all(folder.join("stereo")).unwrap();
    fs::write(folder.join("stereo/message.ogg"), installed).unwrap();
    fs::write(
        folder.join("sources.json"),
        json!({"message": {"key": remote.key(), "file": "message.ogg"}}).to_string(),
    )
    .unwrap();
    let job = Job {
        folder: folder.to_path_buf(),
        before: Placement::read(folder),
        effective: Effective(BTreeMap::from([(
            event("message"),
            chosen("borealis", Source::Remote(remote)),
        )])),
    };
    folder::applied(job, async { Ok(()) })
        .await
        .map_err(|error| error.code)
}

#[tokio::test]
async fn an_installed_file_that_isnt_a_sound_is_fetched_again() {
    let folder = scratch("variants-heal");
    let sounding = applied_over(&folder, SOUNDING_BYTES).await;
    assert!(sounding.is_ok(), "nothing to fetch: {sounding:?}");
    let text = applied_over(&folder, b"./message-new-instant.ogg").await;
    assert_eq!(
        text.unwrap_err(),
        "unavailable",
        "it tried the download again"
    );
    assert_eq!(names_in(&folder.join("stereo")), ["message.ogg"]);
    fs::remove_dir_all(folder).unwrap();
}

#[tokio::test]
async fn only_a_file_that_decodes_to_some_sound_counts_as_sound() {
    let folder = scratch("variants-decode");
    let text = folder.join("message.ogg");
    fs::write(&text, "./message-new-instant.ogg").unwrap();
    let tone = folder.join("tone.oga");
    let made = Command::new("ffmpeg")
        .args(["-v", "error", "-f", "lavfi", "-i", "sine=duration=0.05"])
        .args(["-c:a", "libvorbis", "-f", "ogg"])
        .arg(&tone)
        .status()
        .unwrap();
    assert!(made.success());
    assert!(!fetching::looks_like_sound(&text));
    assert!(fetching::looks_like_sound(&tone));
    assert!(!fetching::plays_for_a_while(&text).await);
    assert!(fetching::plays_for_a_while(&tone).await);
    fs::remove_dir_all(folder).unwrap();
}
