use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::json;
use tokio::time::Instant;

use super::catalog::{Catalog, Remote, Source};
use super::choice::{Choice, Chosen, Effective, Pick};
use super::events::{EventId, Group};
use super::folder::{self, Job, Placement, Slot};
use super::usb::{Plugged, UsbSounds, plugged};
use super::volumes::Volumes;
use crate::mailbox::CmdError;
use crate::modules::theme::settings_file::SoundsSetting;
use crate::util::uevent::Uevent;

const FREEDESKTOP_TOML: &str = r#"name = "Freedesktop"
dir = "/usr/share/sounds/freedesktop/stereo"

[sounds]
message = "message.oga"
"dialog-warning" = "dialog-warning.oga"
complete = "complete.oga"
bell = "bell.oga"
"#;

const OCEAN_TOML: &str = r#"name = "Ocean"
repo = "KDE/ocean-sound-theme"
commit = "66ee3d17a8ff1ba0fd5c76303a7b860a19542c79"
license = "CC-BY-SA-4.0"

[sounds]
message = "ocean/stereo/dialog-information.oga"
"dialog-warning" = "ocean/stereo/dialog-warning.oga"
"desktop-login" = "ocean/stereo/desktop-login.oga"
"x-mars-click" = "ocean/stereo/button-pressed.oga"
"not-an-event" = "ocean/stereo/other.oga"
"#;

const BLUE_TOML: &str = r#"name = "Blue switch"
repo = "someone/packs"
commit = "16afce45bd7cf12be399e2d1a8d20f221067f534"

[sounds]
"x-mars-key" = { path = "keyboard/blue/sound.ogg", start_ms = 24357, length_ms = 55 }
"battery-low" = "alerts/low battery.mp3"
"#;

pub(super) fn scratch(name: &str) -> PathBuf {
    let dir = env::temp_dir().join(format!("mars-sounds-{}-{name}", std::process::id()));
    fs::remove_dir_all(&dir).ok();
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn fixture_catalog(name: &str) -> (PathBuf, Catalog) {
    let dir = scratch(name);
    fs::write(dir.join("freedesktop.toml"), FREEDESKTOP_TOML).unwrap();
    fs::write(dir.join("ocean.toml"), OCEAN_TOML).unwrap();
    fs::write(dir.join("blue.toml"), BLUE_TOML).unwrap();
    fs::write(dir.join("broken.toml"), "name = \"Broken\"\n[sounds\n").unwrap();
    fs::write(dir.join("README.md"), "not a theme").unwrap();
    let catalog = Catalog::read(&dir);
    (dir, catalog)
}

pub(super) fn event(id: &str) -> EventId {
    EventId::known(id).unwrap()
}

fn chosen_theme(effective: &Effective, id: &str) -> Option<String> {
    effective
        .0
        .get(&event(id))
        .map(|chosen| chosen.theme.clone())
}

#[test]
fn the_catalog_says_which_events_follow_the_theme_and_which_are_typing_sounds() {
    let (dir, catalog) = fixture_catalog("event-kinds");
    let listing = catalog.listing();
    let event_of = |id: &str| {
        listing["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|event| event["id"] == id)
            .unwrap()
            .clone()
    };
    assert_eq!(
        event_of("desktop-login"),
        json!({"id": "desktop-login", "label": "Login", "kind": "alert", "follows_theme": false})
    );
    assert_eq!(
        event_of("x-mars-key"),
        json!({"id": "x-mars-key", "label": "Keys", "kind": "typing", "follows_theme": false})
    );
    assert_eq!(
        event_of("x-mars-click"),
        json!({"id": "x-mars-click", "label": "Clicks", "kind": "typing", "follows_theme": false})
    );
    assert_eq!(event_of("bell")["follows_theme"], true);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_catalog_lists_freedesktop_first_then_by_name_with_the_events_each_has() {
    let (dir, catalog) = fixture_catalog("listing");
    let listing = catalog.listing();
    assert_eq!(
        listing["events"][0],
        json!({"id": "message", "label": "Notification", "kind": "alert", "follows_theme": true})
    );
    assert_eq!(listing["events"].as_array().unwrap().len(), 17);
    assert_eq!(
        listing["themes"],
        json!([
            {"id": "freedesktop", "name": "Freedesktop", "sounds": ["message", "dialog-warning", "complete", "bell"]},
            {"id": "blue", "name": "Blue switch", "sounds": ["battery-low", "x-mars-key"]},
            {"id": "ocean", "name": "Ocean", "sounds": ["message", "dialog-warning", "desktop-login", "x-mars-click"]},
        ]),
        "the broken file and the README are skipped, and an unknown event is left out"
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn sources_come_from_the_installed_folder_or_a_pinned_commit() {
    let (dir, catalog) = fixture_catalog("sources");
    assert_eq!(
        catalog.source("freedesktop", event("bell")),
        Some(Source::Installed(PathBuf::from(
            "/usr/share/sounds/freedesktop/stereo/bell.oga"
        )))
    );
    let Some(Source::Remote(message)) = catalog.source("ocean", event("message")) else {
        panic!("ocean's message is a download");
    };
    assert_eq!(
        message.url,
        "https://raw.githubusercontent.com/KDE/ocean-sound-theme/66ee3d17a8ff1ba0fd5c76303a7b860a19542c79/ocean/stereo/dialog-information.oga"
    );
    assert!(!message.needs_converting());
    assert_eq!(message.extension(), "oga");
    let Some(Source::Remote(key)) = catalog.source("blue", event("x-mars-key")) else {
        panic!("blue's key is a download");
    };
    let cut = key.cut.unwrap();
    assert_eq!(
        (cut.start, cut.length),
        (Duration::from_millis(24357), Duration::from_millis(55))
    );
    assert!(
        key.needs_converting(),
        "a piece is cut out and written as Ogg"
    );
    assert_eq!(key.extension(), "oga");
    let uncut = Remote {
        cut: None,
        ..key.clone()
    };
    assert_ne!(
        key.key(),
        uncut.key(),
        "the cut is part of the file's identity"
    );
    let Some(Source::Remote(low)) = catalog.source("blue", event("battery-low")) else {
        panic!("blue's battery-low is a download");
    };
    assert!(low.url.ends_with("/alerts/low%20battery.mp3"));
    assert!(low.needs_converting(), "an mp3 is written as Ogg");
    fs::remove_dir_all(dir).unwrap();
}

fn choice(theme: &str, picks: &[(&str, &str)]) -> Choice {
    Choice::from_setting(&SoundsSetting {
        theme: Some(theme.into()),
        notifications_volume: 0.7,
        system_volume: 0.7,
        picks: picks
            .iter()
            .map(|(event, pick)| ((*event).to_string(), (*pick).to_string()))
            .collect(),
    })
}

#[test]
fn each_event_follows_its_pick_then_the_theme_then_freedesktop() {
    let (dir, catalog) = fixture_catalog("effective");
    let effective = choice("ocean", &[("bell", "none"), ("complete", "blue")]).effective(&catalog);
    assert_eq!(
        chosen_theme(&effective, "message").as_deref(),
        Some("ocean")
    );
    assert_eq!(chosen_theme(&effective, "bell"), None, "picked none");
    assert_eq!(
        chosen_theme(&effective, "complete").as_deref(),
        Some("freedesktop"),
        "blue has no complete, nor has ocean"
    );
    assert_eq!(
        chosen_theme(&effective, "power-plug"),
        None,
        "nobody has it"
    );
    assert_eq!(
        effective.0.get(&event("battery-low")),
        Some(&Chosen {
            theme: "ocean".into(),
            source: catalog.source("ocean", event("dialog-warning")).unwrap(),
            variants: None,
        }),
        "a theme without battery-low warns with its dialog-warning"
    );
    let plain = Choice::default().effective(&catalog);
    assert_eq!(
        plain
            .0
            .get(&event("battery-low"))
            .map(|chosen| &chosen.source),
        Some(&Source::Installed(PathBuf::from(
            "/usr/share/sounds/freedesktop/stereo/dialog-warning.oga"
        )))
    );
    let missing = choice("gone", &[]).effective(&catalog);
    assert_eq!(
        chosen_theme(&missing, "message").as_deref(),
        Some("freedesktop")
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn login_keys_and_clicks_stay_silent_until_picked() {
    let (dir, catalog) = fixture_catalog("silent");
    let ocean = choice("ocean", &[]);
    let effective = ocean.effective(&catalog);
    for silent in ["desktop-login", "x-mars-key", "x-mars-click"] {
        assert_eq!(chosen_theme(&effective, silent), None, "{silent}");
    }
    assert_eq!(ocean.defaults(&catalog).as_json()["x-mars-click"], "none");
    let picked = ocean
        .with_pick(event("x-mars-key"), Some(Pick::Theme("blue".into())))
        .with_pick(event("desktop-login"), Some(Pick::Theme("ocean".into())));
    let effective = picked.effective(&catalog);
    assert_eq!(
        chosen_theme(&effective, "x-mars-key").as_deref(),
        Some("blue")
    );
    assert_eq!(
        chosen_theme(&effective, "desktop-login").as_deref(),
        Some("ocean")
    );
    let json = effective.as_json();
    assert_eq!(json["x-mars-click"], "none");
    assert_eq!(json["x-mars-key"], "blue");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn choosing_a_theme_clears_the_picks_it_now_covers() {
    let before = choice(
        "freedesktop",
        &[
            ("message", "ocean"),
            ("bell", "blue"),
            ("dialog-warning", "none"),
            ("desktop-login", "ocean"),
        ],
    );
    let after = before.with_theme("ocean");
    let picks: BTreeMap<&str, &str> = after
        .picks
        .iter()
        .map(|(event, pick)| (event.as_str(), pick.as_word()))
        .collect();
    assert_eq!(
        picks,
        BTreeMap::from([
            ("bell", "blue"),
            ("dialog-warning", "none"),
            ("desktop-login", "ocean"),
        ]),
        "a silent-by-default event keeps its pick: the theme wouldn't play it"
    );
    assert_eq!(after.theme, "ocean");
    assert_eq!(
        after
            .with_pick(event("bell"), None)
            .picks
            .get(&event("bell")),
        None
    );
}

const KEPT_SOUND: &str = "OggS kept sound";

fn remote(path: &str) -> Remote {
    Remote {
        url: format!("https://raw.githubusercontent.com/x/y/0/{path}"),
        cut: None,
    }
}

pub(super) fn chosen(theme: &str, source: Source) -> Chosen {
    Chosen {
        theme: theme.into(),
        source,
        variants: None,
    }
}

pub(super) fn names_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn folder_with_an_old_theme(name: &str, kept: &Remote) -> PathBuf {
    let folder = scratch(name);
    let stereo = folder.join("stereo");
    fs::create_dir_all(&stereo).unwrap();
    fs::write(stereo.join("message.oga"), KEPT_SOUND).unwrap();
    fs::write(stereo.join("dialog-warning.ogg"), "an old theme's").unwrap();
    fs::write(stereo.join(".bell.incoming"), "a broken download").unwrap();
    fs::write(
        folder.join("sources.json"),
        json!({
            "message": {"key": kept.key(), "file": "message.oga"},
            "dialog-warning": {"key": "old", "file": "dialog-warning.ogg"},
        })
        .to_string(),
    )
    .unwrap();
    folder
}

#[tokio::test]
async fn only_the_sounds_in_use_stay_on_disk() {
    let kept = remote("message.oga");
    let folder = folder_with_an_old_theme("folder", &kept);
    let stereo = folder.join("stereo");
    let installed = folder.join("elsewhere-bell.oga");
    fs::write(&installed, "installed").unwrap();
    let effective = Effective(BTreeMap::from([
        (event("message"), chosen("ocean", Source::Remote(kept))),
        (
            event("bell"),
            chosen("installed", Source::Installed(installed.clone())),
        ),
        (
            event("complete"),
            chosen(
                "freedesktop",
                Source::Installed(PathBuf::from(
                    "/usr/share/sounds/freedesktop/stereo/complete.oga",
                )),
            ),
        ),
    ]));
    let before = Placement::read(&folder);
    assert!(
        before.to_fetch(&effective).is_empty(),
        "message is on disk already"
    );
    let job = Job {
        folder: folder.clone(),
        before,
        effective: effective.clone(),
    };
    let after = folder::applied(job, async { Ok(()) }).await.unwrap();
    assert_eq!(names_in(&stereo), ["bell.oga", "message.oga"]);
    assert_eq!(fs::read_link(stereo.join("bell.oga")).unwrap(), installed);
    assert_eq!(
        fs::read_to_string(stereo.join("message.oga")).unwrap(),
        KEPT_SOUND
    );
    let index = fs::read_to_string(folder.join("index.theme")).unwrap();
    assert!(index.contains("Inherits=freedesktop"), "{index}");
    assert_eq!(Placement::read(&folder), after);
    let message = effective.0.get(&event("message")).unwrap();
    assert_eq!(
        after.file_to_play(&folder, Slot::Main(event("message")), &message.source),
        Some(stereo.join("message.oga"))
    );
    assert_eq!(
        folder::bytes_on_disk(&folder),
        u64::try_from(KEPT_SOUND.len()).unwrap(),
        "the link isn't counted"
    );
    fs::remove_dir_all(folder).unwrap();
}

#[tokio::test]
async fn a_change_whose_settings_cant_be_written_leaves_the_folder_as_it_was() {
    let folder = scratch("refused");
    let stereo = folder.join("stereo");
    fs::create_dir_all(&stereo).unwrap();
    let installed = folder.join("bell.wav");
    fs::write(&installed, "installed").unwrap();
    fs::write(stereo.join("message.oga"), "in use").unwrap();
    let message = remote("message.oga");
    fs::write(
        folder.join("sources.json"),
        json!({"message": {"key": message.key(), "file": "message.oga"}}).to_string(),
    )
    .unwrap();
    let effective = Effective(BTreeMap::from([(
        event("bell"),
        chosen("installed", Source::Installed(installed)),
    )]));
    let job = Job {
        folder: folder.clone(),
        before: Placement::read(&folder),
        effective,
    };
    let refused =
        folder::applied(job, async { Err(CmdError::new("failed", "broken".into())) }).await;
    assert!(refused.is_err());
    assert_eq!(names_in(&stereo), ["message.oga"]);
    fs::remove_dir_all(folder).unwrap();
}

#[tokio::test]
async fn a_fresh_account_gets_its_folder_index_and_links_on_the_first_apply() {
    let dir = scratch("fresh");
    let folder = dir.join("mars");
    let installed = dir.join("chime.oga");
    fs::write(&installed, "sound").unwrap();
    let chosen = Chosen {
        theme: "chimes".into(),
        source: Source::Installed(installed),
        variants: None,
    };
    let job = Job {
        folder: folder.clone(),
        before: Placement::read(&folder),
        effective: Effective(BTreeMap::from([(event("message"), chosen)])),
    };
    folder::applied(job, async { Ok(()) }).await.unwrap();
    assert!(folder.join("index.theme").is_file());
    assert_eq!(names_in(&folder.join("stereo")), ["message.oga"]);
    fs::remove_dir_all(dir).unwrap();
}

fn usb(action: &str, devtype: &str) -> Uevent {
    Uevent::parse(
        format!("{action}@/devices/x\0ACTION={action}\0SUBSYSTEM=usb\0DEVTYPE={devtype}\0")
            .as_bytes(),
    )
}

#[test]
fn only_whole_usb_devices_coming_and_going_count() {
    assert_eq!(plugged(&[usb("add", "usb_interface")]), None);
    assert_eq!(plugged(&[usb("bind", "usb_device")]), None);
    assert_eq!(
        plugged(&[usb("remove", "usb_device"), usb("add", "usb_device")]),
        Some(Plugged::In)
    );
    assert_eq!(plugged(&[usb("remove", "usb_device")]), Some(Plugged::Out));
}

#[test]
fn usb_sounds_wait_out_the_start_and_a_wake_and_come_once_a_second() {
    let start = Instant::now();
    let awake = Duration::ZERO;
    let mut sounds = UsbSounds::started(start, awake);
    let at = |seconds: u64| start + Duration::from_secs(seconds);
    assert_eq!(
        sounds.heard(Plugged::In, at(5), awake),
        None,
        "just started"
    );
    assert_eq!(
        sounds.heard(Plugged::In, at(11), awake),
        Some(event("device-added"))
    );
    assert_eq!(
        sounds.heard(Plugged::Out, at(11) + Duration::from_millis(500), awake),
        None,
        "a hub's second device"
    );
    assert_eq!(
        sounds.heard(Plugged::Out, at(13), awake),
        Some(event("device-removed"))
    );
    let slept = Duration::from_mins(10);
    assert_eq!(
        sounds.heard(Plugged::In, at(20), slept),
        None,
        "it just woke"
    );
    assert_eq!(sounds.heard(Plugged::In, at(29), slept), None);
    assert_eq!(
        sounds.heard(Plugged::In, at(31), slept),
        Some(event("device-added"))
    );
    let mut told_first = UsbSounds::started(start, awake);
    told_first.notice_sleep(at(100), slept);
    assert_eq!(told_first.heard(Plugged::In, at(105), slept), None);
    assert_eq!(
        told_first.heard(Plugged::In, at(500), slept),
        Some(event("device-added"))
    );
}

#[test]
fn notes_calls_and_timers_are_notifications_and_every_other_event_is_system() {
    let notifications: Vec<&str> = EventId::all()
        .filter(|event| event.group() == Group::Notifications)
        .map(EventId::as_str)
        .collect();
    assert_eq!(
        notifications,
        [
            "message",
            "message-new-instant",
            "dialog-warning",
            "phone-incoming-call",
            "alarm-clock-elapsed"
        ]
    );
    assert_eq!(event("x-mars-key").group(), Group::System);
    assert_eq!(event("x-mars-click").group(), Group::System);
}

#[test]
fn each_group_keeps_its_own_volume() {
    let mut volumes = Volumes::from_setting(&SoundsSetting {
        notifications_volume: 0.4,
        system_volume: 0.25,
        ..SoundsSetting::default()
    });
    volumes.set(Group::System, 0.1);
    assert_eq!(
        volumes.as_json(),
        json!({"notifications": 0.4, "system": 0.1})
    );
    assert!((volumes.of(event("message").group()) - 0.4).abs() < f64::EPSILON);
    assert!((volumes.of(event("audio-volume-change").group()) - 0.1).abs() < f64::EPSILON);
}
