#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use common::user_manager::FakeUserManager;
use common::{Core, calls, eventually, logging_script};
use mars_core_proto::Role;
use serde_json::json;

const LAUNCH_WAIT: Duration = Duration::from_secs(3);

struct Tree {
    root: PathBuf,
    user_manager: FakeUserManager,
}

impl Tree {
    fn new(name: &str) -> Tree {
        let root =
            env::temp_dir().join(format!("mars-core-handlers-{}-{name}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        for dir in ["bin", "config", "etc", "data/applications", "files"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        logging_script(&root.join("bin"), "fakeedit", "");
        fs::write(
            root.join("data/applications/editor.desktop"),
            "[Desktop Entry]\nType=Application\nName=Editor\nExec=fakeedit %F\nMimeType=text/plain;\n",
        )
        .unwrap();
        Tree {
            root,
            user_manager: FakeUserManager::start(),
        }
    }

    fn core(&self, observe: bool) -> Core {
        let dir = |name: &str| self.root.join(name).display().to_string();
        let mut args = vec!["--modules", "handlers"];
        if observe {
            args.push("--observe");
        }
        let (bin, config, etc, data) = (dir("bin"), dir("config"), dir("etc"), dir("data"));
        Core::start_with(
            &args,
            &[
                ("PATH", &bin),
                ("XDG_CONFIG_HOME", &config),
                ("XDG_CONFIG_DIRS", &etc),
                ("XDG_DATA_HOME", &data),
                ("XDG_DATA_DIRS", "/usr/share"),
                ("XDG_CURRENT_DESKTOP", "Hyprland"),
                ("DBUS_SESSION_BUS_ADDRESS", self.user_manager.address()),
            ],
        )
    }

    fn file(&self, name: &str) -> String {
        let path = self.root.join("files").join(name);
        fs::write(&path, "x").unwrap();
        path.display().to_string()
    }

    fn bin(&self) -> PathBuf {
        self.root.join("bin")
    }

    fn user_list(&self) -> PathBuf {
        self.root.join("config/mimeapps.list")
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).ok();
    }
}

fn launched(bin: &Path) -> Vec<String> {
    calls(bin)
        .into_iter()
        .filter(|call| call.starts_with("fakeedit"))
        .collect()
}

#[test]
fn an_observing_core_answers_lists_and_refuses_to_act() {
    let tree = Tree::new("observe");
    let core = tree.core(true);
    let mut client = core.client(Role::Ui);
    let listed = client
        .call("handlers.list", json!({"mime": "text/plain"}))
        .unwrap()
        .unwrap();
    assert_eq!(listed["default"]["id"], "editor.desktop");
    assert_eq!(listed["default"]["name"], "Editor");
    let file = tree.file("a.txt");
    for (verb, args) in [
        ("handlers.open", json!({"paths": [file]})),
        (
            "handlers.set_default",
            json!({"mime": "text/plain", "app": "editor.desktop"}),
        ),
    ] {
        let refused = client.call(verb, args).unwrap().unwrap_err();
        assert_eq!(refused.code, "denied", "{verb}");
    }
    assert!(launched(&tree.bin()).is_empty());
    assert!(!tree.user_list().exists());
}

#[test]
fn opening_runs_the_default_app_in_a_scope_of_its_own_and_set_default_writes_the_users_list() {
    let tree = Tree::new("act");
    let core = tree.core(false);
    let mut client = core.client(Role::Ui);
    let (a, b) = (tree.file("a.txt"), tree.file("b.txt"));
    let opened = client
        .call("handlers.open", json!({"paths": [a, b]}))
        .unwrap()
        .unwrap();
    assert_eq!(
        opened,
        json!({"launched": [{"app": "editor.desktop", "count": 2}]})
    );
    eventually(LAUNCH_WAIT, || !launched(&tree.bin()).is_empty());
    assert_eq!(launched(&tree.bin()), [format!("fakeedit {a} {b}")]);
    let scopes = tree.user_manager.scopes();
    assert_eq!(scopes.len(), 1);
    assert!(
        scopes[0].unit.starts_with("app-Hyprland-editor-"),
        "{}",
        scopes[0].unit
    );
    client
        .call(
            "handlers.set_default",
            json!({"mime": "text/plain", "app": "editor.desktop"}),
        )
        .unwrap()
        .unwrap();
    assert_eq!(
        fs::read_to_string(tree.user_list()).unwrap(),
        "[Default Applications]\ntext/plain=editor.desktop;\n\n[Added Associations]\ntext/plain=editor.desktop;\n"
    );
}
