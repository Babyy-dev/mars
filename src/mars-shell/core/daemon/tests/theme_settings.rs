#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::fmt::Write;
use std::fs;
use std::os::unix::net::UnixDatagram;
use std::path::{Path, PathBuf};

use common::{Core, LONG_WAIT, SHORT_WAIT, calls, eventually, logging_script, snap, until};
use mars_core_proto::client::Client;
use mars_core_proto::{FromCore, Role};
use serde_json::{Value, json};
use sha1::{Digest, Sha1};

const NORD: &str = r##"name = "Nord"
tags = ["cool"]
wallpapers = ["linuxdotexe/nordic-wallpapers"]

[syntax]
keyword = "#81A1C1"

[colors]
bg         = "#2E3440"
bg_alt     = "#3B4252"
surface    = "#434C5E"
overlay    = "#4C566A"
fg         = "#D8DEE9"
fg_alt     = "#E5E9F0"
fg_bright  = "#ECEFF4"
teal       = "#8FBCBB"
accent     = "#88C0D0"
accent_alt = "#81A1C1"
accent_dim = "#5E81AC"
comment    = "#7184AA"
red        = "#BF616A"
orange     = "#D08770"
yellow     = "#EBCB8B"
green      = "#A3BE8C"
purple     = "#B48EAD"
"##;
const BASE: &str = include_str!("../../../../../theme/base.toml");
const COLORS_TEMPLATE: &str = include_str!("../../../../../theme/templates/colors.css");
const REAL_DOTFILES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../..");
const SLOW_MARS_THEME: &str = r#"scheme=$(sed -n 's/^scheme = "\(.*\)"/\1/p' "$HOME/.config/mars/settings.toml")
bg=$(sed -n 's/^bg *= "\(.*\)"/\1/p' "$MARS_DOTFILES/theme/schemes/$scheme.toml")
sleep 0.3
printf '@define-color bg %s;\n' "$bg" > "$HOME/.config/mars/theme/colors.css.new"
mv "$HOME/.config/mars/theme/colors.css.new" "$HOME/.config/mars/theme/colors.css""#;
const RECORDING_MARS_THEME: &str =
    r#"sed -n 's/^scheme = "\(.*\)"/\1/p' "$MARS_THEME_SETTINGS" >> "$(dirname "$0")/applied""#;
const LOCKING_MARS_UI: &str = r#"lock="$(dirname "$6")/settings.pid"
exec 9>"$lock"
flock -x 9
echo $$ > "$lock"
sleep 3"#;
const TREES: &str = include_str!("fixtures/wallpaper_trees.json");
const TREES_URL: &str = "https://api.github.com/repos/dharmx/walls/git/trees/HEAD?recursive=1";
const PICTURE_URL: &str =
    "https://raw.githubusercontent.com/dharmx/walls/HEAD/abstract/a_face%20in%20blue.png";

struct Home {
    root: PathBuf,
}

impl Home {
    fn new(name: &str) -> Home {
        let root =
            std::env::temp_dir().join(format!("mars-core-theme-{}-{name}", std::process::id()));
        common::remove_dir_if_present(&root);
        for folder in [
            "repo/theme/schemes",
            ".config/mars/theme",
            "repo/theme/templates",
            "data",
            "bin",
            "replay",
        ] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        fs::write(root.join("repo/theme/base.toml"), BASE).unwrap();
        fs::write(
            root.join("repo/theme/templates/colors.css"),
            COLORS_TEMPLATE,
        )
        .unwrap();
        let schemes = root.join("repo/theme/schemes");
        fs::write(schemes.join("nord.toml"), NORD).unwrap();
        for (id, name, bg) in [
            ("arctic", "Arctic", "#101820"),
            ("ember", "Ember", "#201010"),
        ] {
            let scheme = NORD
                .replace("\"Nord\"", &format!("\"{name}\""))
                .replace("#2E3440", bg);
            fs::write(schemes.join(format!("{id}.toml")), scheme).unwrap();
        }
        let bin = root.join("bin");
        logging_script(&bin, "mars-theme", "exit 0");
        logging_script(&bin, "mars-recolour", "cp \"$1\" \"$2\"");
        logging_script(
            &bin,
            "curl",
            "while [ $# -gt 1 ]; do [ \"$1\" = -o ] && out=$2; shift; done\nprintf '\\211PNG\\r\\n\\032\\npicture' > \"$out\"\nprintf 200",
        );
        logging_script(&bin, "mars-ui", "sleep 5");
        Home { root }
    }

    fn path(&self, under: &str) -> PathBuf {
        self.root.join(under)
    }

    fn core(&self, modules: &str) -> Core {
        self.core_over(modules, &self.path("repo"))
    }

    fn core_over(&self, modules: &str, dotfiles: &Path) -> Core {
        let path = format!("{}:/usr/bin:/bin", self.path("bin").display());
        Core::start_with(
            &["--modules", modules],
            &[
                ("MARS_DOTFILES", dotfiles.to_str().unwrap()),
                ("XDG_CONFIG_HOME", self.path(".config").to_str().unwrap()),
                ("XDG_DATA_HOME", self.path("data").to_str().unwrap()),
                (
                    "MARS_CORE_HTTP_REPLAY",
                    self.path("replay").to_str().unwrap(),
                ),
                ("HOME", self.root.to_str().unwrap()),
                ("PATH", path.as_str()),
            ],
        )
    }

    fn settings(&self) -> String {
        fs::read_to_string(self.path(".config/mars/settings.toml")).unwrap_or_default()
    }

    fn calls_of(&self, program: &str) -> usize {
        calls(&self.path("bin"))
            .iter()
            .filter(|call| call.split(' ').next() == Some(program))
            .count()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        common::remove_dir_if_present(&self.root);
    }
}

fn scheme_ids(socket: &Path) -> Vec<String> {
    let listing = snap(socket, "theme.schemes");
    let Some(schemes) = listing["schemes"].as_array() else {
        return Vec::new();
    };
    schemes
        .iter()
        .map(|scheme| scheme["id"].as_str().unwrap().to_string())
        .collect()
}

fn wallpaper_files(core: &Core) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(core.dir.join("state/mars/wallpaper"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn schemes_follow_their_folder_and_broken_files_are_skipped() {
    let home = Home::new("schemes");
    let core = home.core("theme");
    let socket = core.socket();
    eventually(SHORT_WAIT, || {
        scheme_ids(&socket) == ["arctic", "ember", "nord"]
    });
    let theme = snap(&socket, "theme");
    assert_eq!(
        (theme["scheme"].clone(), theme["accent"].clone()),
        (json!("nord"), json!(""))
    );
    let listing = snap(&socket, "theme.schemes");
    assert_eq!(listing["recolour"], json!(["dharmx/walls"]));
    assert_eq!(
        listing["schemes"][0]["palette"].as_array().unwrap().len(),
        17
    );
    assert_eq!(listing["schemes"][2]["tags"], json!(["cool"]));
    assert_eq!(listing["schemes"][2]["syntax"]["keyword"], "#81A1C1");
    let ansi = listing["schemes"][2]["ansi"].as_array().unwrap();
    assert_eq!(
        (ansi.len(), ansi[1].clone(), ansi[8].clone()),
        (16, json!("#BF616A"), json!("#7184AA"))
    );
    let schemes = home.path("repo/theme/schemes");
    fs::write(schemes.join("broken.toml"), "name = \"Broken\n").unwrap();
    fs::write(
        schemes.join("polar.toml"),
        NORD.replace("\"Nord\"", "\"Polar\""),
    )
    .unwrap();
    eventually(SHORT_WAIT, || {
        scheme_ids(&socket) == ["arctic", "ember", "nord", "polar"]
    });
    fs::remove_file(schemes.join("polar.toml")).unwrap();
    eventually(SHORT_WAIT, || {
        scheme_ids(&socket) == ["arctic", "ember", "nord"]
    });
    fs::write(
        home.path("repo/theme/base.toml"),
        "default = \"nord\"\nrecolour = []\n",
    )
    .unwrap();
    eventually(SHORT_WAIT, || {
        snap(&socket, "theme.schemes")["recolour"] == json!([])
    });
}

#[test]
fn choosing_a_scheme_writes_settings_and_runs_mars_theme() {
    let home = Home::new("set");
    fs::write(
        home.path(".config/mars/settings.toml"),
        "[sound]\nlimit = 1.5\n",
    )
    .unwrap();
    let core = home.core("theme");
    let mut client = core.client(Role::Ctl);
    let done = client
        .call("theme.set", json!({"scheme": "nord", "accent": "green"}))
        .unwrap();
    assert_eq!(done.unwrap(), json!({}));
    let settings = home.settings();
    assert!(settings.contains("scheme = \"nord\""), "{settings}");
    assert!(settings.contains("accent = \"green\""), "{settings}");
    assert!(settings.contains("limit = 1.5"), "{settings}");
    let theme = snap(&core.socket(), "theme");
    assert_eq!(theme["accent"], "green");
    assert_eq!(
        theme["colors"]["accent"], "#A3BE8C",
        "shown before mars-theme runs"
    );
    let palette = theme["palette"].as_array().unwrap();
    assert_eq!(palette.len(), 17);
    assert_eq!(palette[0], "#2E3440");
    assert_eq!(
        palette[8], "#A3BE8C",
        "the chosen accent takes the accent's place"
    );
    eventually(SHORT_WAIT, || home.calls_of("mars-theme") == 1);
    let cleared = client.call("theme.set", json!({"accent": ""})).unwrap();
    assert_eq!(cleared.unwrap(), json!({}));
    assert!(!home.settings().contains("accent"), "{}", home.settings());
    let theme = snap(&core.socket(), "theme");
    assert_eq!(theme["accent"], "");
    assert_eq!(theme["colors"]["accent"], "#88C0D0");
    assert_eq!(theme["palette"][8], "#88C0D0");
    let unknown = client
        .call("theme.set", json!({"scheme": "../nord"}))
        .unwrap();
    assert_eq!(unknown.unwrap_err().code, "not_found");
    let role = client
        .call("theme.set", json!({"accent": "border_glow"}))
        .unwrap();
    assert_eq!(role.unwrap_err().code, "bad_request");
    eventually(SHORT_WAIT, || home.calls_of("mars-theme") == 2);
}

#[test]
fn with_nothing_chosen_the_shown_file_is_what_mars_theme_linked() {
    let home = Home::new("linked");
    std::os::unix::fs::symlink(
        "/pictures/before.png",
        home.path(".config/mars/theme/wallpaper"),
    )
    .unwrap();
    let core = home.core("wallpaper");
    assert_eq!(
        snap(&core.socket(), "wallpaper")["file"],
        "/pictures/before.png",
        "nothing set through Settings: what mars-theme linked"
    );
}

#[test]
fn favourites_keep_references_newest_first() {
    let home = Home::new("favourites");
    let core = home.core("wallpaper");
    let mut client = core.client(Role::Ctl);
    let second =
        "https://media.githubusercontent.com/media/dharmx/walls/HEAD/lfs/a_lake%20at%20dusk.jpg";
    for (url, on) in [(PICTURE_URL, true), (second, true), (PICTURE_URL, true)] {
        client
            .call(
                "wallpaper.favourite",
                json!({"scheme": "nord", "url": url, "on": on}),
            )
            .unwrap()
            .unwrap();
    }
    let favourites = snap(&core.socket(), "wallpaper")["favourites"].clone();
    assert_eq!(
        favourites,
        json!({"nord": [
            {
                "url": PICTURE_URL,
                "name": "a face in blue",
                "origin": "dharmx/walls/abstract/a_face in blue.png",
                "made_for": [],
            },
            {
                "url": second,
                "name": "a lake at dusk",
                "origin": "dharmx/walls/lfs/a_lake at dusk.jpg",
                "made_for": [],
            },
        ]})
    );
    let settings = home.settings();
    assert!(settings.contains("[wallpaper.favourites]"), "{settings}");
    client
        .call(
            "wallpaper.favourite",
            json!({"scheme": "nord", "url": PICTURE_URL, "on": false}),
        )
        .unwrap()
        .unwrap();
    client
        .call(
            "wallpaper.favourite",
            json!({"scheme": "nord", "url": second, "on": false}),
        )
        .unwrap()
        .unwrap();
    assert_eq!(snap(&core.socket(), "wallpaper")["favourites"], json!({}));
    assert!(!home.settings().contains("lake"), "{}", home.settings());
}

#[test]
fn an_own_picture_is_never_a_favourite() {
    let home = Home::new("favourite-own");
    let core = home.core("wallpaper");
    let mut client = core.client(Role::Ctl);
    let own = client
        .call(
            "wallpaper.favourite",
            json!({"scheme": "nord", "url": "/home/me/Pictures/a.png", "on": true}),
        )
        .unwrap();
    assert_eq!(own.unwrap_err().code, "bad_request");
    assert!(
        core.dir.join("state/mars/wallpaper").read_dir().is_err(),
        "no picture is kept"
    );
}

fn applied_schemes(home: &Home) -> Vec<String> {
    fs::read_to_string(home.path("bin/applied"))
        .unwrap_or_default()
        .lines()
        .map(String::from)
        .collect()
}

fn trying_core(home: &Home, window_seconds: &str) -> Core {
    logging_script(&home.path("bin"), "mars-theme", RECORDING_MARS_THEME);
    logging_script(
        &home.path("bin"),
        "mars-ui",
        &format!("sleep {window_seconds}"),
    );
    let core = home.core("theme,wallpaper,settings");
    let mut client = core.client(Role::Ctl);
    client
        .call("theme.set", json!({"scheme": "nord"}))
        .unwrap()
        .unwrap();
    eventually(LONG_WAIT, || applied_schemes(home) == ["nord"]);
    core
}

fn scheme_and_trying(socket: &Path) -> (Value, Value) {
    let theme = snap(socket, "theme");
    (theme["scheme"].clone(), theme["trying"].clone())
}

#[test]
fn closing_the_window_while_trying_puts_the_saved_choice_back() {
    let home = Home::new("try-exit");
    let core = trying_core(&home, "1");
    let socket = core.socket();
    let mut client = core.client(Role::Ctl);
    client.call("settings.open", json!({})).unwrap().unwrap();
    client
        .call("theme.try", json!({"scheme": "arctic"}))
        .unwrap()
        .unwrap();
    assert_eq!(scheme_and_trying(&socket), (json!("arctic"), json!(true)));
    assert!(
        home.settings().contains("scheme = \"nord\""),
        "{}",
        home.settings()
    );
    eventually(LONG_WAIT, || {
        applied_schemes(&home).last().map(String::as_str) == Some("arctic")
    });
    eventually(LONG_WAIT, || {
        scheme_and_trying(&socket) == (json!("nord"), json!(false))
    });
    eventually(LONG_WAIT, || {
        applied_schemes(&home).last().map(String::as_str) == Some("nord")
    });
    assert!(!core.dir.join("trial-settings.toml").exists());
}

#[test]
fn saving_a_tried_choice_keeps_it() {
    let home = Home::new("try-save");
    let core = trying_core(&home, "30");
    let socket = core.socket();
    let mut client = core.client(Role::Ctl);
    client
        .call("theme.try", json!({"scheme": "ember", "accent": "green"}))
        .unwrap()
        .unwrap();
    client.call("settings.save", json!({})).unwrap().unwrap();
    assert_eq!(scheme_and_trying(&socket), (json!("ember"), json!(false)));
    let settings = home.settings();
    assert!(
        settings.contains("scheme = \"ember\"") && settings.contains("accent = \"green\""),
        "{settings}"
    );
    assert!(!core.dir.join("trial-settings.toml").exists());
    eventually(LONG_WAIT, || {
        applied_schemes(&home).last().map(String::as_str) == Some("ember")
    });
}

#[test]
fn reverting_after_two_tries_lands_on_the_saved_choice() {
    let home = Home::new("try-revert");
    let core = trying_core(&home, "30");
    let socket = core.socket();
    let mut client = core.client(Role::Ctl);
    for scheme in ["arctic", "ember"] {
        client
            .call("theme.try", json!({"scheme": scheme}))
            .unwrap()
            .unwrap();
    }
    client.call("settings.revert", json!({})).unwrap().unwrap();
    assert_eq!(scheme_and_trying(&socket), (json!("nord"), json!(false)));
    assert_eq!(bg_of(&socket), "#2E3440");
    eventually(LONG_WAIT, || {
        applied_schemes(&home).last().map(String::as_str) == Some("nord")
    });
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(
        applied_schemes(&home).last().map(String::as_str),
        Some("nord")
    );
    assert!(home.settings().contains("scheme = \"nord\""));
}

#[test]
fn the_saved_wallpaper_survives_a_trial() {
    let home = Home::new("try-wallpaper");
    let core = trying_core(&home, "30");
    let mut client = core.client(Role::Ctl);
    set_from_github(&mut client);
    let saved = wallpaper_files(&core);
    let shown_file = || snap(&core.socket(), "wallpaper")["file"].clone();
    let saved_file = shown_file();
    assert!(
        saved_file
            .as_str()
            .unwrap()
            .starts_with(core.dir.join("state/mars/wallpaper").to_str().unwrap()),
        "{saved_file}"
    );
    let try_picture = |client: &mut Client, number: u32| {
        let url = format!("{PICTURE_URL}?{number}");
        client
            .call("wallpaper.try", json!({"url": url}))
            .unwrap()
            .unwrap();
    };
    try_picture(&mut client, 1);
    assert_ne!(shown_file(), saved_file, "the tried picture shows at once");
    try_picture(&mut client, 2);
    client
        .call("wallpaper.strength", json!({"value": 0.5, "try": true}))
        .unwrap()
        .unwrap();
    let during = wallpaper_files(&core);
    assert!(
        saved.iter().all(|file| during.contains(file)),
        "{saved:?} in {during:?}"
    );
    assert!(during.len() >= 4, "the tried picture too: {during:?}");
    let settings = home.settings();
    assert!(
        settings.contains(&saved[0]) && !settings.contains("strength = 0.5"),
        "{settings}"
    );
    client.call("settings.revert", json!({})).unwrap().unwrap();
    eventually(SHORT_WAIT, || shown_file() == saved_file);
    eventually(LONG_WAIT, || wallpaper_files(&core) == saved);

    try_picture(&mut client, 3);
    client.call("settings.save", json!({})).unwrap().unwrap();
    let kept = wallpaper_files(&core);
    assert_eq!(kept.len(), 2, "{kept:?}");
    assert!(saved.iter().all(|file| !kept.contains(file)));
    assert!(
        home.settings().contains("a_face in blue.png?3"),
        "{}",
        home.settings()
    );
}

#[test]
fn a_window_from_before_a_core_restart_still_puts_the_trial_back() {
    let home = Home::new("try-restart");
    let mut core = trying_core(&home, "30");
    logging_script(&home.path("bin"), "mars-ui", LOCKING_MARS_UI);
    let mut client = core.client(Role::Ctl);
    client.call("settings.open", json!({})).unwrap().unwrap();
    eventually(SHORT_WAIT, || {
        fs::read_to_string(core.dir.join("settings.pid")).is_ok_and(|pid| !pid.trim().is_empty())
    });
    client
        .call("theme.try", json!({"scheme": "arctic"}))
        .unwrap()
        .unwrap();
    drop(client);
    core.stop();
    core.restart();
    let socket = core.socket();
    eventually(SHORT_WAIT, || scheme_and_trying(&socket).1 == true);
    assert_eq!(
        scheme_and_trying(&socket).0,
        "arctic",
        "the window is still open"
    );
    eventually(LONG_WAIT, || {
        scheme_and_trying(&socket) == (json!("nord"), json!(false))
    });
}

#[test]
fn a_command_that_finds_a_window_from_before_this_core_keeps_its_trial() {
    let home = Home::new("try-adopted");
    let core = trying_core(&home, "30");
    let socket = core.socket();
    let mut window = std::process::Command::new("sh")
        .args(["-c", LOCKING_MARS_UI, "mars-ui"])
        .args(["--app", "settings", "--profile", "dev", "--socket"])
        .arg(&socket)
        .spawn()
        .unwrap();
    eventually(SHORT_WAIT, || {
        fs::read_to_string(core.dir.join("settings.pid"))
            .is_ok_and(|pid| pid.trim() == window.id().to_string())
    });
    let mut client = core.client(Role::Ctl);
    client
        .call("theme.try", json!({"scheme": "arctic"}))
        .unwrap()
        .unwrap();
    client.call("settings.open", json!({})).unwrap().unwrap();
    assert_eq!(snap(&socket, "settings.window")["open"], true);
    eventually(LONG_WAIT, || {
        applied_schemes(&home).last().map(String::as_str) == Some("arctic")
    });
    assert_eq!(
        scheme_and_trying(&socket),
        (json!("arctic"), json!(true)),
        "the window it is tried in was only found, not opened"
    );
    window.wait().unwrap();
    eventually(LONG_WAIT, || {
        scheme_and_trying(&socket) == (json!("nord"), json!(false))
    });
    assert_eq!(home.calls_of("mars-ui"), 0);
}

#[test]
fn opening_settings_over_a_left_over_trial_puts_it_back_first() {
    let home = Home::new("try-left");
    let core = trying_core(&home, "30");
    let socket = core.socket();
    let mut client = core.client(Role::Ctl);
    client
        .call("theme.try", json!({"scheme": "ember"}))
        .unwrap()
        .unwrap();
    assert_eq!(scheme_and_trying(&socket).1, true);
    client.call("settings.open", json!({})).unwrap().unwrap();
    eventually(SHORT_WAIT, || {
        scheme_and_trying(&socket) == (json!("nord"), json!(false))
    });
    eventually(SHORT_WAIT, || home.calls_of("mars-ui") == 1);
}

#[test]
fn saved_wallpapers_move_out_of_the_folded_data_folder() {
    let home = Home::new("moved");
    let old = home.path("data/mars/wallpaper");
    fs::create_dir_all(&old).unwrap();
    for name in ["1-original.png", "1.jpg", "2.jpg"] {
        fs::write(old.join(name), b"\x89PNG\r\n\x1a\nkept").unwrap();
    }
    fs::write(
        home.path(".config/mars/settings.toml"),
        format!(
            "[theme]\nscheme = \"nord\"\n\n[wallpaper]\nfile = \"{0}/1.jpg\"\noriginal = \"{0}/1-original.png\"\nfollow = false\n",
            old.display()
        ),
    )
    .unwrap();
    let core = home.core("theme,wallpaper");
    let new = core.dir.join("state/mars/wallpaper");
    eventually(SHORT_WAIT, || !old.exists());
    assert_eq!(wallpaper_files(&core), ["1-original.png", "1.jpg"]);
    let settings = home.settings();
    assert!(
        settings.contains(&format!("file = \"{}/1.jpg\"", new.display())),
        "{settings}"
    );
    assert!(settings.contains("follow = false"), "{settings}");
    eventually(LONG_WAIT, || home.calls_of("mars-theme") == 1);
}

const NORDIC_TREES_URL: &str =
    "https://api.github.com/repos/linuxdotexe/nordic-wallpapers/git/trees/HEAD?recursive=1";

fn scheme_picked(core: &Core, scheme: &str) -> Value {
    let mut client = core.client(Role::Ctl);
    client
        .call("theme.try", json!({"scheme": scheme, "wallpaper": true}))
        .unwrap()
        .unwrap()
}

fn tried_origin(core: &Core) -> Value {
    snap(&core.socket(), "wallpaper")["origin"].clone()
}

#[test]
fn a_picked_scheme_brings_its_first_favourite() {
    let home = Home::new("pick-favourite");
    let core = home.core("theme,wallpaper");
    let mut client = core.client(Role::Ctl);
    client
        .call(
            "wallpaper.favourite",
            json!({"scheme": "ember", "url": PICTURE_URL, "on": true}),
        )
        .unwrap()
        .unwrap();
    assert_eq!(
        scheme_picked(&core, "ember"),
        json!({"wallpaper": "changed"})
    );
    assert_eq!(snap(&core.socket(), "theme")["scheme"], "ember");
    assert_eq!(
        tried_origin(&core),
        "dharmx/walls/abstract/a_face in blue.png"
    );
    eventually(LONG_WAIT, || home.calls_of("mars-theme") == 1);
    assert_eq!(
        home.calls_of("mars-recolour"),
        1,
        "not made for ember: recoloured"
    );
    assert!(
        !home.settings().contains("origin"),
        "only tried: {}",
        home.settings()
    );
}

#[test]
fn a_picked_scheme_brings_the_first_picture_of_its_collection() {
    let home = Home::new("pick-catalog");
    recorded(&home, NORDIC_TREES_URL, TREES);
    let core = home.core("theme,wallpaper");
    assert_eq!(
        scheme_picked(&core, "arctic"),
        json!({"wallpaper": "changed"})
    );
    assert_eq!(
        tried_origin(&core),
        "linuxdotexe/nordic-wallpapers/abstract/a_black_and_white_drawing_of_a_person_with_a_blindfold.png"
    );
    eventually(LONG_WAIT, || home.calls_of("mars-theme") == 1);
    assert_eq!(
        home.calls_of("mars-recolour"),
        0,
        "made for the scheme: as it is"
    );
}

#[test]
fn with_a_chosen_accent_a_picked_scheme_recolours_its_own_picture() {
    let home = Home::new("pick-accent");
    recorded(&home, NORDIC_TREES_URL, TREES);
    let core = home.core("theme,wallpaper");
    let recolours = || snap(&core.socket(), "wallpaper")["recolours"].clone();
    assert_eq!(
        recolours(),
        json!({"made_for_scheme": false, "other": true})
    );
    let mut client = core.client(Role::Ctl);
    client
        .call("theme.set", json!({"accent": "green"}))
        .unwrap()
        .unwrap();
    eventually(SHORT_WAIT, || {
        recolours() == json!({"made_for_scheme": true, "other": true})
    });
    assert_eq!(
        scheme_picked(&core, "arctic"),
        json!({"wallpaper": "changed"})
    );
    eventually(LONG_WAIT, || home.calls_of("mars-recolour") == 1);
    let wallpaper = snap(&core.socket(), "wallpaper");
    assert_eq!(wallpaper["recolour"], true, "it follows the green accent");
}

#[test]
fn a_picture_made_for_the_scheme_is_recoloured_only_while_it_follows_a_chosen_accent() {
    let home = Home::new("made-for-follows");
    recorded(&home, NORDIC_TREES_URL, TREES);
    let core = home.core("theme,wallpaper");
    let mut client = core.client(Role::Ctl);
    let recolour = || snap(&core.socket(), "wallpaper")["recolour"].clone();
    let mut call = |verb: &str, args: Value| client.call(verb, args).unwrap().unwrap();
    call("theme.set", json!({"scheme": "arctic", "wallpaper": true}));
    eventually(LONG_WAIT, || home.calls_of("mars-theme") == 1);
    let original = wallpaper_files(&core);
    assert_eq!(original.len(), 1, "{original:?}");
    assert_eq!(recolour(), false);

    call("theme.set", json!({"accent": "green"}));
    eventually(LONG_WAIT, || wallpaper_files(&core).len() == 2);
    assert_eq!(home.calls_of("mars-recolour"), 1);
    eventually(SHORT_WAIT, || recolour() == true);

    call("theme.set", json!({"accent": ""}));
    eventually(LONG_WAIT, || wallpaper_files(&core) == original);
    eventually(SHORT_WAIT, || recolour() == false);

    call("theme.set", json!({"accent": "green"}));
    eventually(LONG_WAIT, || wallpaper_files(&core).len() == 2);
    assert_eq!(home.calls_of("mars-recolour"), 2);
    call("wallpaper.follow", json!({"on": false}));
    eventually(LONG_WAIT, || wallpaper_files(&core) == original);
    eventually(SHORT_WAIT, || recolour() == false);
    assert_eq!(home.calls_of("mars-recolour"), 2);
}

fn plain_scheme_added(home: &Home) {
    let plain = NORD
        .replace("\"Nord\"", "\"Plain\"")
        .replace("wallpapers = [\"linuxdotexe/nordic-wallpapers\"]\n", "");
    fs::write(home.path("repo/theme/schemes/plain.toml"), plain).unwrap();
}

#[test]
fn the_topic_says_recolour_only_for_a_picture_shown_recoloured() {
    let home = Home::new("recolour-shown");
    recorded(&home, NORDIC_TREES_URL, TREES);
    plain_scheme_added(&home);
    let core = home.core("theme,wallpaper");
    let mut client = core.client(Role::Ctl);
    let mut call = |verb: &str, args: Value| client.call(verb, args).unwrap().unwrap();
    call("theme.set", json!({"scheme": "arctic", "wallpaper": true}));
    eventually(LONG_WAIT, || home.calls_of("mars-theme") == 1);
    call("wallpaper.follow", json!({"on": false}));
    call("theme.set", json!({"scheme": "plain"}));
    eventually(LONG_WAIT, || home.calls_of("mars-theme") == 2);
    let wallpaper = snap(&core.socket(), "wallpaper");
    assert_eq!(
        wallpaper["recolours"],
        json!({"made_for_scheme": false, "other": true})
    );
    assert_eq!(
        wallpaper["recolour"], false,
        "not made for plain, but nothing recoloured it"
    );
    assert_eq!(home.calls_of("mars-recolour"), 0);
}

#[test]
fn a_recoloured_picture_with_no_origin_stays_recoloured() {
    let home = Home::new("no-origin");
    let old = home.path("data/mars/wallpaper");
    fs::create_dir_all(&old).unwrap();
    for name in ["1-original.png", "1.jpg"] {
        fs::write(old.join(name), b"\x89PNG\r\n\x1a\nkept").unwrap();
    }
    fs::write(
        home.path(".config/mars/settings.toml"),
        format!(
            "[theme]\nscheme = \"nord\"\n\n[wallpaper]\nfile = \"{0}/1.jpg\"\noriginal = \"{0}/1-original.png\"\nmade_for = \"#000000@0.85\"\n",
            old.display()
        ),
    )
    .unwrap();
    let core = home.core("theme,wallpaper");
    eventually(SHORT_WAIT, || !old.exists());
    eventually(LONG_WAIT, || home.calls_of("mars-theme") == 1);
    let mut client = core.client(Role::Ctl);
    client
        .call("theme.set", json!({"scheme": "arctic"}))
        .unwrap()
        .unwrap();
    eventually(LONG_WAIT, || home.calls_of("mars-theme") == 2);
    let settings = home.settings();
    assert!(settings.contains("/1.jpg\""), "{settings}");
    assert!(settings.contains("made_for"), "{settings}");
    assert_eq!(wallpaper_files(&core), ["1-original.png", "1.jpg"]);
    assert_eq!(snap(&core.socket(), "wallpaper")["recolour"], true);
}

#[test]
fn writing_the_wallpaper_table_drops_the_retired_recolour_key() {
    let home = Home::new("retired-recolour");
    fs::write(
        home.path(".config/mars/settings.toml"),
        "[wallpaper]\nrecolour = true\n",
    )
    .unwrap();
    let core = home.core("wallpaper");
    let mut client = core.client(Role::Ctl);
    client
        .call("wallpaper.follow", json!({"on": false}))
        .unwrap()
        .unwrap();
    let settings = home.settings();
    assert!(settings.contains("follow = false"), "{settings}");
    assert!(!settings.contains("recolour"), "{settings}");
}

#[test]
fn a_scheme_with_no_pictures_keeps_the_wallpaper() {
    let home = Home::new("pick-none");
    plain_scheme_added(&home);
    let core = home.core("theme,wallpaper");
    assert_eq!(scheme_picked(&core, "plain"), json!({"wallpaper": "kept"}));
    eventually(LONG_WAIT, || home.calls_of("mars-theme") == 1);
    assert_eq!(home.calls_of("curl"), 0);
}

#[test]
fn offline_only_the_colours_change() {
    let home = Home::new("pick-offline");
    let core = home.core("theme,wallpaper");
    assert_eq!(
        scheme_picked(&core, "arctic"),
        json!({"wallpaper": "unavailable"})
    );
    assert_eq!(snap(&core.socket(), "theme")["scheme"], "arctic");
    eventually(LONG_WAIT, || home.calls_of("mars-theme") == 1);
    assert_eq!(tried_origin(&core), Value::Null);
}

#[test]
fn an_observing_core_changes_nothing() {
    let home = Home::new("observe");
    let path = format!("{}:/usr/bin:/bin", home.path("bin").display());
    let core = Core::start_with(
        &["--modules", "theme,wallpaper", "--observe"],
        &[
            ("MARS_DOTFILES", home.path("repo").to_str().unwrap()),
            ("XDG_CONFIG_HOME", home.path(".config").to_str().unwrap()),
            ("XDG_DATA_HOME", home.path("data").to_str().unwrap()),
            ("PATH", path.as_str()),
        ],
    );
    let mut client = core.client(Role::Ctl);
    for (verb, args) in [
        ("theme.set", json!({"scheme": "nord"})),
        ("wallpaper.set", json!({"url": PICTURE_URL})),
        ("wallpaper.follow", json!({"on": false})),
    ] {
        let refused = client.call(verb, args).unwrap();
        assert_eq!(refused.unwrap_err().code, "denied", "{verb}");
    }
    assert_eq!(home.settings(), "");
    assert!(calls(&home.path("bin")).is_empty());
}

fn recorded(home: &Home, url: &str, body: &str) {
    let digest = Sha1::digest(url.as_bytes())
        .iter()
        .fold(String::new(), |mut hex, byte| {
            write!(hex, "{byte:02x}").unwrap();
            hex
        });
    let name = format!("{digest}.json");
    let answer = json!({"status": 200, "body": body});
    fs::write(home.path("replay").join(name), answer.to_string()).unwrap();
}

#[test]
fn a_catalog_comes_from_github_once_then_from_the_cache() {
    let home = Home::new("catalog");
    recorded(&home, TREES_URL, TREES);
    let core = home.core("wallpaper");
    let mut client = core.client(Role::Ctl);
    let first = client
        .call("wallpaper.catalog", json!({"repo": "dharmx/walls"}))
        .unwrap()
        .unwrap();
    let pictures = first["pictures"].as_array().unwrap();
    assert_eq!(pictures.len(), 4);
    assert!(
        pictures[3]["url"]
            .as_str()
            .unwrap()
            .starts_with("https://media.githubusercontent.com/media/")
    );
    assert!(
        core.dir
            .join("cache/mars/wallpapers/dharmx__walls.json")
            .is_file()
    );
    common::remove_dir_if_present(&home.path("replay"));
    let again = client
        .call("wallpaper.catalog", json!({"repo": "dharmx/walls"}))
        .unwrap()
        .unwrap();
    assert_eq!(again, first);
    let offline = client
        .call("wallpaper.catalog", json!({"repo": "someone/else"}))
        .unwrap();
    assert_eq!(offline.unwrap_err().code, "unavailable");
    let bad = client
        .call("wallpaper.catalog", json!({"repo": "../walls"}))
        .unwrap();
    assert_eq!(bad.unwrap_err().code, "bad_request");
}

fn set_from_github(client: &mut Client) {
    let set = client
        .call("wallpaper.set", json!({"url": PICTURE_URL}))
        .unwrap();
    assert_eq!(set.unwrap(), json!({}));
}

#[test]
fn a_wallpaper_is_kept_alone_on_disk() {
    let home = Home::new("wallpaper");
    let core = home.core("theme,wallpaper");
    let mut client = core.client(Role::Ctl);
    set_from_github(&mut client);
    let files = wallpaper_files(&core);
    assert_eq!(files.len(), 2, "{files:?}");
    assert!(files[0].ends_with("-original.png"), "{files:?}");
    assert_eq!(Path::new(&files[1]).extension(), Some("jpg".as_ref()));
    let settings = home.settings();
    assert!(
        settings.contains("origin = \"dharmx/walls/abstract/a_face in blue.png\""),
        "{settings}"
    );
    let state = snap(&core.socket(), "wallpaper");
    assert_eq!(state["name"], "a face in blue");
    assert_eq!(state["busy"], false);
    assert_eq!(state["follow"], true);
    assert!(state["bytes"].as_u64().unwrap() > 0);

    let picked = home.path("mine.png");
    fs::write(&picked, b"\x89PNG\r\n\x1a\nmine").unwrap();
    let own = client
        .call("wallpaper.set", json!({"path": picked.to_str().unwrap()}))
        .unwrap();
    assert_eq!(own.unwrap(), json!({}));
    let own_files = wallpaper_files(&core);
    assert_eq!(own_files.len(), 2, "{own_files:?}");
    assert!(
        own_files.iter().all(|file| !files.contains(file)),
        "the previous picture went: {own_files:?}"
    );
    assert!(picked.is_file(), "the user's own file stays");
    assert_eq!(
        home.calls_of("mars-recolour"),
        2,
        "a picture of your own is never made for a scheme"
    );

    let html = home.path("page.png");
    fs::write(&html, "<html></html>").unwrap();
    let wrong = client
        .call("wallpaper.set", json!({"path": html.to_str().unwrap()}))
        .unwrap();
    assert_eq!(wrong.unwrap_err().code, "failed");
    assert_eq!(wallpaper_files(&core).len(), 2);
}

#[test]
fn a_recoloured_wallpaper_follows_the_scheme_in_one_reload() {
    let home = Home::new("follow");
    let core = home.core("theme,wallpaper");
    let mut client = core.client(Role::Ctl);
    set_from_github(&mut client);
    let before = wallpaper_files(&core);
    assert_eq!(
        home.calls_of("mars-theme"),
        1,
        "the settings made no second run"
    );
    client
        .call("theme.set", json!({"accent": "purple"}))
        .unwrap()
        .unwrap();
    eventually(LONG_WAIT, || home.calls_of("mars-theme") == 2);
    eventually(SHORT_WAIT, || {
        let after = wallpaper_files(&core);
        after.len() == 2 && after != before
    });
    assert_eq!(home.calls_of("mars-recolour"), 2);
    let recoloured = calls(&home.path("bin"))
        .into_iter()
        .rfind(|call| call.starts_with("mars-recolour"))
        .unwrap();
    assert!(recoloured.contains("#B48EAD,#81A1C1"), "{recoloured}");

    client
        .call("wallpaper.follow", json!({"on": false}))
        .unwrap()
        .unwrap();
    client
        .call("theme.set", json!({"accent": "green"}))
        .unwrap()
        .unwrap();
    eventually(LONG_WAIT, || home.calls_of("mars-theme") == 3);
    assert_eq!(home.calls_of("mars-recolour"), 2);
    assert_eq!(snap(&core.socket(), "wallpaper")["follow"], false);
}

fn last_recolour(home: &Home) -> String {
    calls(&home.path("bin"))
        .into_iter()
        .rfind(|call| call.starts_with("mars-recolour"))
        .unwrap()
}

#[test]
fn a_new_strength_recolours_the_kept_original() {
    let home = Home::new("strength");
    let core = home.core("theme,wallpaper");
    let mut client = core.client(Role::Ctl);
    set_from_github(&mut client);
    assert_eq!(snap(&core.socket(), "wallpaper")["strength"], 0.85);
    client
        .call("wallpaper.strength", json!({"value": 0.5}))
        .unwrap()
        .unwrap();
    assert_eq!(snap(&core.socket(), "wallpaper")["strength"], 0.5);
    assert!(
        home.settings().contains("strength = 0.5"),
        "{}",
        home.settings()
    );
    eventually(LONG_WAIT, || home.calls_of("mars-recolour") == 2);
    assert!(
        last_recolour(&home).ends_with("--strength 0.5"),
        "{}",
        last_recolour(&home)
    );
    client
        .call("wallpaper.follow", json!({"on": false}))
        .unwrap()
        .unwrap();
    client
        .call("theme.set", json!({"accent": "red"}))
        .unwrap()
        .unwrap();
    client
        .call("wallpaper.strength", json!({"value": 0.4}))
        .unwrap()
        .unwrap();
    eventually(LONG_WAIT, || home.calls_of("mars-recolour") == 3);
    let again = last_recolour(&home);
    assert!(
        again.contains("#8FBCBB,#88C0D0") && again.ends_with("--strength 0.4"),
        "not following: the palette it was made for, at the new strength: {again}"
    );
    let wrong = client
        .call("wallpaper.strength", json!({"value": 1.5}))
        .unwrap();
    assert_eq!(wrong.unwrap_err().code, "bad_request");
    let set = client
        .call(
            "wallpaper.set",
            json!({"url": PICTURE_URL, "strength": 0.3}),
        )
        .unwrap();
    assert_eq!(set.unwrap(), json!({}));
    assert!(last_recolour(&home).ends_with("--strength 0.3"));
    assert_eq!(
        home.calls_of("mars-recolour"),
        4,
        "made once, not again by the apply"
    );
}

fn bg_of(socket: &Path) -> Value {
    snap(socket, "theme")["colors"]["bg"].clone()
}

#[test]
fn fast_scheme_changes_end_on_the_last_one_asked_for() {
    let home = Home::new("race");
    logging_script(&home.path("bin"), "mars-theme", SLOW_MARS_THEME);
    let core = home.core("theme");
    let socket = core.socket();
    let mut client = core.client(Role::Ctl);
    for (scheme, bg) in [
        ("arctic", "#101820"),
        ("ember", "#201010"),
        ("nord", "#2E3440"),
    ] {
        client
            .call("theme.set", json!({"scheme": scheme}))
            .unwrap()
            .unwrap();
        assert_eq!(bg_of(&socket), bg, "{scheme} shows at once");
    }
    eventually(LONG_WAIT, || {
        let written = fs::read_to_string(home.path(".config/mars/theme/colors.css"));
        written.is_ok_and(|text| text.contains("#2E3440")) && home.calls_of("mars-theme") == 2
    });
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(
        home.calls_of("mars-theme"),
        2,
        "one run, then one for the latest"
    );
    assert_eq!(bg_of(&socket), "#2E3440");
    assert_eq!(snap(&socket, "theme")["scheme"], "nord");
}

#[test]
fn the_colours_shown_at_once_are_the_ones_mars_theme_writes() {
    let home = Home::new("render");
    let real = Path::new(REAL_DOTFILES).join("mars/.local/share/mars/bin/mars-theme");
    let render = format!("exec python3 -I {} render > /dev/null", real.display());
    logging_script(&home.path("bin"), "mars-theme", &render);
    let core = home.core_over("theme", Path::new(REAL_DOTFILES));
    let socket = core.socket();
    let mut client = core.client(Role::Ctl);
    for choice in [
        json!({"scheme": "dracula", "accent": "green"}),
        json!({"scheme": "catppuccin-mocha", "accent": ""}),
    ] {
        let runs = home.calls_of("mars-theme");
        client.call("theme.set", choice.clone()).unwrap().unwrap();
        let shown = snap(&socket, "theme");
        eventually(LONG_WAIT, || home.calls_of("mars-theme") == runs + 1);
        eventually(LONG_WAIT, || {
            fs::read_to_string(home.path(".config/mars/theme/colors.css"))
                .is_ok_and(|text| text.contains(shown["colors"]["bg"].as_str().unwrap()))
        });
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(
            snap(&socket, "theme"),
            shown,
            "{choice}: nothing changed after mars-theme"
        );
    }
}

#[test]
fn thumbnails_are_made_once_and_kept() {
    let home = Home::new("thumbs");
    let core = home.core("wallpaper");
    let thumbs = core.dir.join("cache/mars/wallpapers/thumbs");
    let mut client = core.client(Role::Ctl);
    let first = client
        .call("wallpaper.thumb", json!({"url": PICTURE_URL}))
        .unwrap()
        .unwrap();
    let path = PathBuf::from(first["path"].as_str().unwrap());
    assert!(path.is_file());
    assert_eq!(path.parent().unwrap(), thumbs);
    assert_eq!(path.extension(), Some("jpg".as_ref()));
    let again = client
        .call("wallpaper.thumb", json!({"url": PICTURE_URL}))
        .unwrap()
        .unwrap();
    assert_eq!(again, first);
    let fetches = calls(&home.path("bin"));
    let fetches: Vec<&String> = fetches
        .iter()
        .filter(|call| call.starts_with("curl"))
        .collect();
    assert_eq!(fetches.len(), 1);
    assert!(
        fetches[0].contains("https://wsrv.nl/?url="),
        "{}",
        fetches[0]
    );
    assert_eq!(home.calls_of("mars-recolour"), 0);
    let bad = client
        .call("wallpaper.thumb", json!({"url": "file:///etc/passwd"}))
        .unwrap();
    assert_eq!(bad.unwrap_err().code, "bad_request");
}

#[test]
fn without_the_resizer_thumbnails_are_shrunk_from_the_whole_picture() {
    let home = Home::new("shrunk");
    logging_script(
        &home.path("bin"),
        "curl",
        "case \"$*\" in *wsrv.nl*) printf 503; exit 0;; esac\nwhile [ $# -gt 1 ]; do [ \"$1\" = -o ] && out=$2; shift; done\nprintf '\\211PNG\\r\\n\\032\\npicture' > \"$out\"\nprintf 200",
    );
    let core = home.core("wallpaper");
    let thumbs = core.dir.join("cache/mars/wallpapers/thumbs");
    let mut client = core.client(Role::Ctl);
    for number in 0..6 {
        let url = format!("{PICTURE_URL}?{number}");
        let made = client.call("wallpaper.thumb", json!({"url": url})).unwrap();
        assert!(made.is_ok());
    }
    assert_eq!(home.calls_of("curl"), 12);
    let covering = calls(&home.path("bin"))
        .into_iter()
        .find(|call| call.starts_with("mars-recolour"))
        .unwrap();
    assert!(covering.ends_with("--cover 480x300"), "{covering}");
    let names: Vec<String> = fs::read_dir(&thumbs)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), 6, "only the thumbnails stay: {names:?}");
}

fn subscribed(core: &Core) -> Client {
    let mut events = core.client(Role::Ctl);
    events.sub(&["settings.events"]).unwrap().unwrap();
    events
}

fn next_event(events: &mut Client) -> String {
    let msg = until(events, LONG_WAIT, |msg| matches!(msg, FromCore::Ev { .. }));
    match msg {
        FromCore::Ev { channel, ev, .. } if channel == "settings.events" => ev.to_string(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_settings_window_starts_once_then_is_raised_and_closed() {
    let home = Home::new("window");
    let core = home.core("settings");
    let mut events = subscribed(&core);
    let door = UnixDatagram::unbound().unwrap();
    door.send_to(b"open\0settings", core.front()).unwrap();
    eventually(SHORT_WAIT, || home.calls_of("mars-ui") == 1);
    let started = calls(&home.path("bin"))[0].clone();
    let socket = core.socket();
    assert_eq!(
        started,
        format!(
            "mars-ui --app settings --profile dev --socket {}",
            socket.display()
        )
    );
    door.send_to(b"open\0settings", core.front()).unwrap();
    assert_eq!(next_event(&mut events), "settings.raise");
    door.send_to(b"toggle\0settings", core.front()).unwrap();
    assert_eq!(
        next_event(&mut events),
        "settings.raise",
        "not focused: raised"
    );
    let mut client = core.client(Role::Ctl);
    client.call("settings.close", json!({})).unwrap().unwrap();
    assert_eq!(next_event(&mut events), "settings.close");
    assert_eq!(home.calls_of("mars-ui"), 1);
}

#[test]
fn a_settings_window_from_before_a_restart_is_found_by_its_lock() {
    let home = Home::new("lock");
    let core = home.core("settings");
    let lock = core.dir.join("settings.pid");
    let mut window = std::process::Command::new("sh")
        .args(["-c", LOCKING_MARS_UI, "mars-ui"])
        .args(["--app", "settings", "--profile", "dev", "--socket"])
        .arg(core.socket())
        .spawn()
        .unwrap();
    eventually(SHORT_WAIT, || {
        fs::read_to_string(&lock).is_ok_and(|pid| pid.trim() == window.id().to_string())
    });
    let mut events = subscribed(&core);
    let mut client = core.client(Role::Ctl);
    client.call("settings.open", json!({})).unwrap().unwrap();
    assert_eq!(next_event(&mut events), "settings.raise");
    assert_eq!(home.calls_of("mars-ui"), 0);
    window.wait().unwrap();
    let reply: Value = client.call("settings.close", json!({})).unwrap().unwrap();
    assert_eq!(reply, json!({}));
    client.call("settings.open", json!({})).unwrap().unwrap();
    eventually(SHORT_WAIT, || home.calls_of("mars-ui") == 1);
}

const BROWSER_RECORDING_MARS_THEME: &str = r#"follows=$(sed -n 's/^follow_theme = //p' "$MARS_THEME_SETTINGS")
echo "${follows:-true}" >> "$(dirname "$0")/browser""#;

fn applied_browser(home: &Home) -> Vec<String> {
    fs::read_to_string(home.path("bin/browser"))
        .unwrap_or_default()
        .lines()
        .map(String::from)
        .collect()
}

fn last_applied_browser(home: &Home) -> Option<String> {
    applied_browser(home).pop()
}

fn browser_switches(socket: &Path) -> Value {
    let browser = snap(socket, "apps")["browser"].clone();
    json!([
        browser["follow_theme"],
        browser["translucent"],
        browser["sites"]["on"]
    ])
}

#[test]
fn the_browser_switches_write_their_table_and_apply() {
    let home = Home::new("browser");
    logging_script(&home.path("bin"), "zen-browser", "exit 0");
    logging_script(
        &home.path("bin"),
        "mars-theme",
        BROWSER_RECORDING_MARS_THEME,
    );
    let core = home.core("theme,apps");
    let socket = core.socket();
    eventually(SHORT_WAIT, || {
        snap(&socket, "apps")["browser"]["installed"] == json!(true)
    });
    assert_eq!(browser_switches(&socket), json!([true, true, true]));
    let mut client = core.client(Role::Ctl);
    let done = client
        .call("apps.browser", json!({"follow_theme": false}))
        .unwrap();
    assert_eq!(done.unwrap(), json!({}));
    assert_eq!(
        browser_switches(&socket),
        json!([false, false, false]),
        "translucent and sites count as off while the theme isn't followed"
    );
    assert!(
        home.settings()
            .contains("[browser]\nfollow_theme = false\n"),
        "{}",
        home.settings()
    );
    eventually(LONG_WAIT, || {
        last_applied_browser(&home).as_deref() == Some("false")
    });
    client
        .call(
            "apps.browser",
            json!({"follow_theme": true, "translucent": false}),
        )
        .unwrap()
        .unwrap();
    assert_eq!(browser_switches(&socket), json!([true, false, true]));
    eventually(LONG_WAIT, || {
        last_applied_browser(&home).as_deref() == Some("true")
    });
    for args in [json!({}), json!({"translucent": "yes"})] {
        let refused = client.call("apps.browser", args).unwrap();
        assert_eq!(refused.unwrap_err().code, "bad_request");
    }
}

const SITES_RECORDING_MARS_THEME: &str = r#"switches=$(grep -E '^(sites|youtube) = ' "$MARS_THEME_SETTINGS" | tr '\n' ' ')
echo "$switches" >> "$(dirname "$0")/browser""#;

fn sites_shown(socket: &Path) -> Value {
    snap(socket, "apps")["browser"]["sites"].clone()
}

fn home_with_sites(name: &str) -> Home {
    let home = Home::new(name);
    let sites = home.path("repo/theme/zen-sites");
    fs::create_dir_all(&sites).unwrap();
    for file in [
        "YouTube.css",
        "Example.css",
        "youtube-slots",
        "LICENSE.example",
    ] {
        fs::write(sites.join(file), "").unwrap();
    }
    logging_script(&home.path("bin"), "mars-theme", SITES_RECORDING_MARS_THEME);
    home
}

#[test]
fn the_site_switches_list_the_repos_sites_and_write_their_table() {
    let home = home_with_sites("browser-sites");
    let core = home.core("theme,apps");
    let socket = core.socket();
    eventually(SHORT_WAIT, || {
        sites_shown(&socket)
            == json!({"on": true, "list": [
                {"id": "example", "name": "Example", "on": true},
                {"id": "youtube", "name": "YouTube", "on": true},
            ]})
    });
    let mut client = core.client(Role::Ctl);
    client
        .call(
            "apps.browser",
            json!({"site": {"id": "youtube", "on": false}}),
        )
        .unwrap()
        .unwrap();
    assert_eq!(sites_shown(&socket)["list"][1]["on"], json!(false));
    assert!(
        home.settings()
            .contains("[browser.site]\nyoutube = false\n"),
        "{}",
        home.settings()
    );
    eventually(LONG_WAIT, || {
        last_applied_browser(&home).as_deref() == Some("youtube = false ")
    });
    client
        .call("apps.browser", json!({"sites": false}))
        .unwrap()
        .unwrap();
    assert_eq!(
        sites_shown(&socket),
        json!({"on": false, "list": [
            {"id": "example", "name": "Example", "on": true},
            {"id": "youtube", "name": "YouTube", "on": false},
        ]}),
        "a site keeps its own switch while all sites are off"
    );
    eventually(LONG_WAIT, || {
        last_applied_browser(&home).as_deref() == Some("sites = false youtube = false ")
    });
}

#[test]
fn a_site_file_added_shows_and_an_unknown_site_writes_nothing() {
    let home = home_with_sites("browser-sites-refused");
    let core = home.core("theme,apps");
    let socket = core.socket();
    let mut client = core.client(Role::Ctl);
    client
        .call("apps.browser", json!({"sites": false}))
        .unwrap()
        .unwrap();
    let before = home.settings();
    let refused = client
        .call(
            "apps.browser",
            json!({"sites": true, "site": {"id": "vimeo", "on": true}}),
        )
        .unwrap();
    assert_eq!(refused.unwrap_err().code, "not_found");
    assert_eq!(home.settings(), before, "a refused change writes nothing");
    for args in [
        json!({"site": {"id": "youtube"}}),
        json!({"site": "youtube"}),
        json!({"sites": "yes"}),
    ] {
        let refused = client.call("apps.browser", args).unwrap();
        assert_eq!(refused.unwrap_err().code, "bad_request");
    }
    fs::write(home.path("repo/theme/zen-sites/Wiki.css"), "").unwrap();
    eventually(SHORT_WAIT, || {
        sites_shown(&socket)["list"][1] == json!({"id": "wiki", "name": "Wiki", "on": true})
    });
}

#[test]
fn a_browser_switch_during_a_trial_is_applied_and_outlives_it() {
    let home = Home::new("browser-trial");
    logging_script(
        &home.path("bin"),
        "mars-theme",
        BROWSER_RECORDING_MARS_THEME,
    );
    let core = home.core("theme,settings,apps");
    let mut client = core.client(Role::Ctl);
    client
        .call("theme.try", json!({"scheme": "arctic"}))
        .unwrap()
        .unwrap();
    assert!(core.dir.join("trial-settings.toml").exists());
    client
        .call("apps.browser", json!({"follow_theme": false}))
        .unwrap()
        .unwrap();
    eventually(LONG_WAIT, || {
        last_applied_browser(&home).as_deref() == Some("false")
    });
    let before_revert = applied_browser(&home).len();
    client.call("settings.revert", json!({})).unwrap().unwrap();
    assert!(!core.dir.join("trial-settings.toml").exists());
    assert!(
        home.settings().contains("follow_theme = false"),
        "{}",
        home.settings()
    );
    eventually(LONG_WAIT, || applied_browser(&home).len() > before_revert);
    assert_eq!(last_applied_browser(&home).as_deref(), Some("false"));
}
