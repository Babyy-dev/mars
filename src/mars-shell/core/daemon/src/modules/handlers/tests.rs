use std::env;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::Arc;

use serde_json::{Value, json};

use super::commands::Read;
use super::opening::{Launch, OpenRequest, launches};
use super::search_path::SearchPath;
use super::uri_opener::{AppOpening, Opened, Opening, default_opening};
use crate::modules::files::mime::MimeDb;
use crate::util::desktop;
use crate::util::desktop::AppIndex;

struct World {
    root: PathBuf,
    search: SearchPath,
}

impl World {
    fn new(name: &str) -> World {
        let root = env::temp_dir().join(format!("mars-handlers-{}-{name}", process::id()));
        if root.exists() {
            fs::remove_dir_all(&root).unwrap();
        }
        let search = SearchPath {
            config_home: root.join("config"),
            config_dirs: vec![root.join("etc")],
            data_dirs: vec![root.join("home-data"), root.join("usr")],
            desktops: vec!["Hyprland".into()],
        };
        for dir in [&search.config_home, &search.config_dirs[0]] {
            fs::create_dir_all(dir).unwrap();
        }
        for dir in &search.data_dirs {
            fs::create_dir_all(dir.join("applications")).unwrap();
        }
        World { root, search }
    }

    fn app(&self, id: &str, extra: &str) {
        let text = format!("[Desktop Entry]\nType=Application\nName={id}\nExec=true %U\n{extra}\n");
        let path = self.search.data_dirs[1].join("applications").join(id);
        fs::write(path, text).unwrap();
    }

    fn config_list(&self, name: &str) -> PathBuf {
        self.search.config_home.join(name)
    }

    fn read(&self) -> Read {
        let apps = AppIndex::read(
            &self.search.data_dirs,
            &["C".to_string()],
            &desktop::path_dirs(),
        );
        let types = MimeDb::from_folders(vec![PathBuf::from("/usr/share/mime")]);
        Read::now(self.search.clone(), Arc::new(apps), types).unwrap()
    }

    fn file(&self, name: &str) -> String {
        let path = self.root.join(name);
        fs::write(&path, "x").unwrap();
        path.to_string_lossy().into_owned()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).ok();
    }
}

fn write(path: &Path, text: &str) {
    fs::write(path, text).unwrap();
}

fn ids(apps: &Value) -> Vec<String> {
    apps.as_array()
        .unwrap()
        .iter()
        .map(|app| app["id"].as_str().unwrap().to_string())
        .collect()
}

fn default_id(read: &Read, mime: &str) -> Option<String> {
    read.choices(mime).default
}

fn request(args: &Value) -> OpenRequest {
    OpenRequest::parse(args).unwrap()
}

#[test]
fn a_desktop_specific_list_beats_the_generic_one_and_config_beats_data() {
    let world = World::new("order");
    for id in ["a.desktop", "b.desktop", "c.desktop"] {
        world.app(id, "MimeType=text/plain;");
    }
    let data_list = world.search.data_dirs[0].join("applications/mimeapps.list");
    write(&data_list, "[Default Applications]\ntext/plain=c.desktop\n");
    assert_eq!(
        default_id(&world.read(), "text/plain").as_deref(),
        Some("c.desktop")
    );
    write(
        &world.config_list("mimeapps.list"),
        "[Default Applications]\ntext/plain=a.desktop\n",
    );
    assert_eq!(
        default_id(&world.read(), "text/plain").as_deref(),
        Some("a.desktop")
    );
    write(
        &world.config_list("hyprland-mimeapps.list"),
        "[Default Applications]\ntext/plain=b.desktop\n",
    );
    assert_eq!(
        default_id(&world.read(), "text/plain").as_deref(),
        Some("b.desktop")
    );
}

#[test]
fn an_uninstalled_default_falls_through_to_the_next() {
    let world = World::new("uninstalled");
    world.app("a.desktop", "MimeType=text/plain;");
    world.app("b.desktop", "MimeType=image/png;");
    write(
        &world.config_list("mimeapps.list"),
        "[Default Applications]\ntext/plain=gone.desktop;b.desktop\nimage/png=gone.desktop\n",
    );
    let read = world.read();
    assert_eq!(
        default_id(&read, "text/plain").as_deref(),
        Some("b.desktop")
    );
    assert_eq!(default_id(&read, "image/png").as_deref(), Some("b.desktop"));
}

#[test]
fn added_ids_come_first_in_order_and_removed_ones_block_only_lower_levels() {
    let world = World::new("associations");
    for id in ["a.desktop", "b.desktop", "c.desktop", "d.desktop"] {
        world.app(id, "MimeType=text/plain;");
    }
    write(
        &world.config_list("mimeapps.list"),
        "[Added Associations]\ntext/plain=c.desktop;a.desktop;\n",
    );
    write(
        &world.search.config_dirs[0].join("mimeapps.list"),
        "[Removed Associations]\ntext/plain=a.desktop;b.desktop;\n",
    );
    let listed = world.read().list("text/plain");
    assert_eq!(
        ids(&listed["recommended"]),
        ["c.desktop", "a.desktop", "d.desktop"]
    );
    assert_eq!(listed["default"]["id"], "c.desktop");
}

#[test]
fn a_subclass_offers_its_parents_apps_as_related() {
    let world = World::new("related");
    world.app("editor.desktop", "MimeType=text/plain;");
    world.app("python.desktop", "MimeType=text/x-python;");
    let listed = world.read().list("text/x-python3");
    assert_eq!(listed["mime"], "text/x-python3");
    assert_eq!(ids(&listed["recommended"]), Vec::<String>::new());
    assert_eq!(
        ids(&listed["related"]),
        ["python.desktop", "editor.desktop"]
    );
    assert_eq!(listed["default"]["id"], "python.desktop");
}

#[test]
fn hidden_apps_and_apps_that_take_no_files_are_not_offered() {
    let world = World::new("shown");
    world.app("hidden.desktop", "MimeType=text/plain;\nNoDisplay=true");
    world.app("named.desktop", "MimeType=text/plain;\nNoDisplay=true");
    world.app("elsewhere.desktop", "MimeType=text/plain;\nOnlyShowIn=KDE;");
    world.app("plain.desktop", "MimeType=text/plain;");
    write(
        &world.search.data_dirs[1].join("applications/nofiles.desktop"),
        "[Desktop Entry]\nType=Application\nName=n\nExec=true\nMimeType=text/plain;\n",
    );
    write(
        &world.config_list("mimeapps.list"),
        "[Added Associations]\ntext/plain=nofiles.desktop;named.desktop;\n",
    );
    let read = world.read();
    let listed = read.list("text/plain");
    assert_eq!(
        ids(&listed["recommended"]),
        ["named.desktop", "plain.desktop"]
    );
    assert_eq!(listed["default"]["id"], "named.desktop");
    assert_eq!(ids(&read.all()["apps"]), ["plain.desktop"]);
}

#[test]
fn runnable_files_open_as_their_text_type_or_not_at_all() {
    let world = World::new("runnable");
    world.app("editor.desktop", "MimeType=text/plain;");
    world.app(
        "runner.desktop",
        "MimeType=application/x-desktop;application/x-executable;",
    );
    let read = world.read();
    let listed = read.list("application/x-desktop");
    assert_eq!(listed["mime"], "text/plain");
    assert_eq!(listed["default"]["id"], "editor.desktop");
    let listed = read.list("application/x-executable");
    assert_eq!(listed["default"], Value::Null);
    assert_eq!(ids(&listed["recommended"]), ["runner.desktop"]);
    let entry = world.file("start.desktop");
    let planned = launches(&read, request(&json!({"paths": [entry]}))).unwrap();
    assert_eq!(planned[0].app, "editor.desktop");
}

#[test]
fn files_are_grouped_by_their_default_app() {
    let world = World::new("grouped");
    world.app("editor.desktop", "MimeType=text/plain;");
    world.app("viewer.desktop", "MimeType=image/png;");
    let (a, b, c) = (
        world.file("a.txt"),
        world.file("b.png"),
        world.file("c.txt"),
    );
    let planned = launches(&world.read(), request(&json!({"paths": [a, b, c]}))).unwrap();
    assert_eq!(
        planned,
        [
            Launch {
                app: "editor.desktop".into(),
                paths: vec![a, c]
            },
            Launch {
                app: "viewer.desktop".into(),
                paths: vec![b]
            },
        ]
    );
    let unknown = world.file("d.unknownsuffix");
    let refused = launches(&world.read(), request(&json!({"paths": [unknown]}))).unwrap_err();
    assert_eq!(refused.code, "no_app");
    assert_eq!(
        refused.detail,
        Some(json!({"mimes": ["application/octet-stream"]}))
    );
}

#[test]
fn bad_open_requests_are_refused() {
    for args in [
        json!({}),
        json!({"paths": []}),
        json!({"paths": ["relative.txt"]}),
        json!({"paths": ["phone://key/1"]}),
        json!({"paths": ["/a"], "remember": true}),
        json!({"paths": ["/a"], "remember": "yes"}),
    ] {
        assert_eq!(
            OpenRequest::parse(&args).unwrap_err().code,
            "bad_request",
            "{args}"
        );
    }
    let world = World::new("refused");
    let read = world.read();
    let missing = world.root.join("missing.txt");
    let refused = launches(&read, request(&json!({"paths": [missing]}))).unwrap_err();
    assert_eq!(refused.code, "not_found");
    let file = world.file("a.txt");
    let refused = launches(
        &read,
        request(&json!({"paths": [file], "app": "x.desktop"})),
    );
    assert_eq!(refused.unwrap_err().code, "not_found");
}

#[test]
fn remembering_puts_the_app_first_among_added_ones() {
    let world = World::new("remember");
    world.app("editor.desktop", "MimeType=text/plain;");
    world.app("other.desktop", "");
    write(
        &world.config_list("mimeapps.list"),
        "[Added Associations]\ntext/plain=editor.desktop;other.desktop;\n",
    );
    let file = world.file("a.txt");
    let open = json!({"paths": [file], "app": "other.desktop", "remember": true});
    let planned = launches(&world.read(), request(&open)).unwrap();
    assert_eq!(planned[0].app, "other.desktop");
    assert_eq!(
        fs::read_to_string(world.config_list("mimeapps.list")).unwrap(),
        "[Added Associations]\ntext/plain=other.desktop;editor.desktop;\n"
    );
}

const USER_LIST: &str = "\
# kept as written
[Default Applications]
text/plain=old.desktop
image/png=viewer.desktop

[X-Unknown Group]
text/plain=stays.desktop;

[Removed Associations]
text/plain=editor.desktop;other.desktop;
";

const USER_LIST_AFTER: &str = "\
# kept as written
[Default Applications]
text/plain=editor.desktop;
image/png=viewer.desktop

[X-Unknown Group]
text/plain=stays.desktop;

[Removed Associations]
text/plain=other.desktop;

[Added Associations]
text/plain=editor.desktop;
";

#[test]
fn setting_a_default_changes_only_its_keys_and_keeps_the_rest() {
    let world = World::new("set-default");
    world.app("editor.desktop", "MimeType=text/plain;");
    write(&world.config_list("mimeapps.list"), USER_LIST);
    write(
        &world.config_list("hyprland-mimeapps.list"),
        "[Default Applications]\ntext/plain=old.desktop;\n",
    );
    world
        .read()
        .set_default("text/plain", "editor.desktop")
        .unwrap();
    assert_eq!(
        fs::read_to_string(world.config_list("mimeapps.list")).unwrap(),
        USER_LIST_AFTER
    );
    assert_eq!(
        fs::read_to_string(world.config_list("hyprland-mimeapps.list")).unwrap(),
        "[Default Applications]\ntext/plain=editor.desktop;\n"
    );
    assert_eq!(
        default_id(&world.read(), "text/plain").as_deref(),
        Some("editor.desktop")
    );
    let names: Vec<String> = fs::read_dir(&world.search.config_home)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        names.iter().all(|name| !name.contains(".mars-")),
        "{names:?}"
    );
}

#[test]
fn a_symlinked_list_is_written_at_its_target() {
    let world = World::new("symlink");
    world.app("editor.desktop", "MimeType=text/plain;");
    let stowed = world.root.join("stowed-mimeapps.list");
    write(&stowed, "[Default Applications]\n");
    symlink(&stowed, world.config_list("mimeapps.list")).unwrap();
    world
        .read()
        .set_default("text/plain", "editor.desktop")
        .unwrap();
    let link = fs::symlink_metadata(world.config_list("mimeapps.list")).unwrap();
    assert!(link.file_type().is_symlink());
    assert_eq!(
        fs::read_to_string(&stowed).unwrap(),
        "[Default Applications]\ntext/plain=editor.desktop;\n\n[Added Associations]\ntext/plain=editor.desktop;\n"
    );
    let refused = world.read().set_default("text/plain", "gone.desktop");
    assert_eq!(refused.unwrap_err().code, "not_found");
}

const GIO_SAYS: &str = include_str!("../../../tests/fixtures/handlers/gio_mime.tsv");
const GIO_FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/handlers/gio");

#[test]
fn associations_match_what_gio_answers_for_the_same_lists() {
    let fixture = Path::new(GIO_FIXTURE);
    let search = SearchPath {
        config_home: fixture.join("config"),
        config_dirs: vec![fixture.join("etc")],
        data_dirs: vec![fixture.join("data-home"), fixture.join("data")],
        desktops: vec!["Hyprland".into()],
    };
    let apps = AppIndex::read(&search.data_dirs, &["C".to_string()], &desktop::path_dirs());
    let types = MimeDb::from_folders(vec![fixture.join("data/mime")]);
    let read = Read::now(search, Arc::new(apps), types).unwrap();
    let mut differ = Vec::new();
    for line in GIO_SAYS.lines() {
        let [mime, default, recommended] = line.split('\t').collect::<Vec<_>>()[..] else {
            panic!("a golden line has three fields: {line}");
        };
        let choices = read.choices(mime);
        let ours = (
            choices.default.unwrap_or_default(),
            choices.recommended.join(","),
        );
        if ours != (default.to_string(), recommended.to_string()) {
            differ.push(format!("{mime}: {ours:?} (gio {default} / {recommended})"));
        }
    }
    assert!(differ.is_empty(), "{differ:#?}");
}

const BINARY: &str = "application/octet-stream";

fn opening(app: &str, argument: &str) -> Opening {
    Opening::App(AppOpening {
        app: app.into(),
        argument: argument.into(),
    })
}

fn shown(file: &str, opened_as: &str, folder: Option<(&str, &str)>) -> Opening {
    Opening::ShowInFolder {
        file: file.into(),
        opened_as: opened_as.into(),
        folder: folder.map(|(app, folder)| AppOpening {
            app: app.into(),
            argument: folder.into(),
        }),
    }
}

#[test]
fn a_uri_names_a_file_a_link_or_nothing_openable() {
    assert_eq!(Opened::of("/a b"), Opened::File("/a b".into()));
    for local in ["file:///a%20b", "file://localhost/a%20b", "FILE:/a%20b"] {
        assert_eq!(Opened::of(local), Opened::File("/a b".into()), "{local}");
    }
    assert_eq!(
        Opened::of("HTTPS://example.org/"),
        Opened::Link {
            scheme: "https".into(),
            uri: "HTTPS://example.org/".into()
        }
    );
    assert_eq!(
        Opened::of("git+ssh://host/repo"),
        Opened::Link {
            scheme: "git+ssh".into(),
            uri: "git+ssh://host/repo".into()
        }
    );
    for unopenable in [
        "notes.txt",
        "relative/dir",
        "~/notes.txt",
        "file://elsewhere/a",
        "file:a",
        "1up:x",
        ":x",
        "a b:c",
    ] {
        assert_eq!(Opened::of(unopenable), Opened::Unknown, "{unopenable}");
    }
}

#[test]
fn a_uri_opens_in_the_default_app_for_its_scheme_or_file_type() {
    let world = World::new("uri");
    world.app("browser.desktop", "MimeType=x-scheme-handler/https;");
    world.app("mail.desktop", "MimeType=x-scheme-handler/mailto;");
    world.app("editor.desktop", "MimeType=text/plain;");
    world.app("folders.desktop", "MimeType=inode/directory;");
    let read = world.read();
    let link = "https://example.org/?q=a&b";
    assert_eq!(
        default_opening(&read, link).unwrap(),
        opening("browser.desktop", link)
    );
    assert_eq!(
        default_opening(&read, "mailto:someone@example.org").unwrap(),
        opening("mail.desktop", "mailto:someone@example.org")
    );
    let notes = world.file("notes.txt");
    assert_eq!(
        default_opening(&read, &notes).unwrap(),
        opening("editor.desktop", &notes)
    );
    assert_eq!(
        default_opening(&read, &format!("file://{notes}")).unwrap(),
        opening("editor.desktop", &notes)
    );
    let folder = world.root.to_string_lossy().into_owned();
    assert_eq!(
        default_opening(&read, &folder).unwrap(),
        opening("folders.desktop", &folder)
    );
}

#[test]
fn a_uri_without_a_default_app_or_a_file_is_not_opened_here() {
    let world = World::new("uri-none");
    world.app(
        "runner.desktop",
        "MimeType=application/x-executable;x-scheme-handler/steam;",
    );
    let read = world.read();
    assert_eq!(
        default_opening(&read, "gopher://example.org/").unwrap(),
        Opening::UnhandledLink("gopher://example.org/".into())
    );
    for not_absolute in ["notes.txt", "Downloads/received.bin", "file://elsewhere/a"] {
        assert_eq!(
            default_opening(&read, not_absolute).unwrap_err().code,
            "bad_request",
            "{not_absolute}"
        );
    }
    let missing = world.root.join("missing.txt");
    assert_eq!(
        default_opening(&read, &missing.to_string_lossy())
            .unwrap_err()
            .code,
        "not_found"
    );
    assert_eq!(
        default_opening(&read, "steam://run/1").unwrap(),
        opening("runner.desktop", "steam://run/1")
    );
}

#[test]
fn a_file_no_app_opens_shows_its_folder_and_is_never_left_to_xdg_open() {
    let world = World::new("uri-folder");
    world.app("browser.desktop", "MimeType=text/html;");
    world.app("folders.desktop", "MimeType=inode/directory;");
    world.app("runner.desktop", "MimeType=application/x-executable;");
    let read = world.read();
    let folder = world.root.to_string_lossy().into_owned();
    let page_named_as_data = world.file("received.bin");
    fs::write(&page_named_as_data, "<!DOCTYPE html><html></html>").unwrap();
    let shown_page = shown(&page_named_as_data, BINARY, Some(("folders.desktop", &folder)));
    for uri in [
        page_named_as_data.clone(),
        format!("file://localhost{page_named_as_data}"),
        format!("FILE:{page_named_as_data}"),
    ] {
        assert_eq!(default_opening(&read, &uri).unwrap(), shown_page, "{uri}");
    }
    let program = world.file("tool.appimage");
    assert_eq!(
        default_opening(&read, &format!("file://{program}")).unwrap(),
        shown(&program, "application/vnd.appimage", Some(("folders.desktop", &folder)))
    );
    assert_eq!(
        default_opening(&read, &folder).unwrap(),
        opening("folders.desktop", &folder)
    );
}

#[test]
fn a_file_no_app_opens_is_still_shown_when_no_app_is_set_for_folders() {
    let world = World::new("uri-no-folders");
    let read = world.read();
    let unknown = world.file("received.bin");
    let folder = world.root.to_string_lossy().into_owned();
    assert_eq!(
        default_opening(&read, &unknown).unwrap(),
        shown(&unknown, BINARY, None)
    );
    assert_eq!(default_opening(&read, &folder).unwrap_err().code, "no_app");
}

#[test]
fn the_apps_stamp_changes_only_with_the_offered_apps() {
    let world = World::new("stamp");
    world.app("plain.desktop", "MimeType=text/plain;");
    let before = world.read();
    let stamp = before.all()["stamp"].clone();
    assert_eq!(before.list("text/plain")["apps_stamp"], stamp);
    assert_eq!(before.list("image/png")["apps_stamp"], stamp);
    assert_eq!(world.read().all()["stamp"], stamp);
    world.app("viewer.desktop", "MimeType=image/png;");
    let after = world.read();
    assert_ne!(after.all()["stamp"], stamp);
    assert_eq!(after.list("text/plain")["apps_stamp"], after.all()["stamp"]);
}
