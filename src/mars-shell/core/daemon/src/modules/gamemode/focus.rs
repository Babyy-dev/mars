use std::env;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

use serde_json::Value;

const PROTON_CLASS_START: &str = "steam_app_";
const STEAM_LAUNCH_WORD: &str = "SteamLaunch";
const INIT: u32 = 1;
const ANCESTORS_LOOKED_AT: usize = 64;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Focused {
    window: Option<String>,
    class: String,
    pid: Option<u32>,
    pub title: String,
}

impl Focused {
    #[must_use]
    pub(super) fn of(active: Option<&Value>) -> Focused {
        let text = |key: &str| {
            active
                .and_then(|window| window.get(key)?.as_str())
                .unwrap_or("")
                .to_string()
        };
        Focused {
            window: active
                .and_then(|window| window.get("window")?.as_str())
                .map(String::from),
            class: text("class"),
            pid: active
                .and_then(|window| window.get("pid")?.as_u64())
                .and_then(|pid| u32::try_from(pid).ok()),
            title: text("title"),
        }
    }

    #[must_use]
    pub(super) fn is_the_window_of(&self, other: &Focused) -> bool {
        self.window == other.window && self.class == other.class && self.pid == other.pid
    }

    #[must_use]
    pub(super) fn started_by_steam(&self, proc: &Path) -> bool {
        self.window.is_some()
            && (self.class.to_lowercase().starts_with(PROTON_CLASS_START)
                || self.pid.is_some_and(|pid| under_a_steam_launch(proc, pid)))
    }
}

#[must_use]
pub(super) fn proc_folder() -> PathBuf {
    env::var_os("MARS_SYSROOT")
        .filter(|root| !root.is_empty())
        .map_or_else(|| PathBuf::from("/"), PathBuf::from)
        .join("proc")
}

fn under_a_steam_launch(proc: &Path, pid: u32) -> bool {
    let mut process = pid;
    for _ in 0..ANCESTORS_LOOKED_AT {
        if process <= INIT {
            return false;
        }
        let folder = proc.join(process.to_string());
        if is_a_steam_launch(&folder) {
            return true;
        }
        let Some(parent) = parent_of(&folder) else {
            return false;
        };
        process = parent;
    }
    false
}

fn is_a_steam_launch(process: &Path) -> bool {
    fs::read(process.join("cmdline")).is_ok_and(|line| {
        line.split(|&byte| byte == 0)
            .any(|word| word == STEAM_LAUNCH_WORD.as_bytes())
    })
}

fn parent_of(process: &Path) -> Option<u32> {
    let stat = fs::read_to_string(process.join("stat")).ok()?;
    let after_name = &stat[stat.rfind(')')? + 1..];
    after_name.split_whitespace().nth(1)?.parse().ok()
}

#[cfg(test)]
mod tests {
    use std::process;

    use serde_json::json;

    use super::*;

    fn proc_with(name: &str, processes: &[(u32, u32, &str)]) -> PathBuf {
        let proc = env::temp_dir().join(format!("mars-core-gamemode-{}-{name}", process::id()));
        if proc.exists() {
            fs::remove_dir_all(&proc).unwrap();
        }
        for (pid, parent, command_line) in processes {
            let folder = proc.join(pid.to_string());
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("cmdline"), command_line.replace(' ', "\0")).unwrap();
            fs::write(
                folder.join("stat"),
                format!("{pid} (a (game) name) S {parent} {pid} {pid} 0 -1"),
            )
            .unwrap();
        }
        proc
    }

    fn window(class: &str, pid: u32) -> Focused {
        Focused::of(Some(
            &json!({"window": "0xabc", "class": class, "title": "A Game", "pid": pid}),
        ))
    }

    #[test]
    fn a_proton_games_window_class_says_steam_started_it() {
        let proc = proc_with("class", &[]);
        assert!(window("steam_app_374320", 4000).started_by_steam(&proc));
        assert!(!window("zen", 4000).started_by_steam(&proc));
    }

    #[test]
    fn a_window_whose_process_descends_from_a_steam_launch_is_a_game() {
        let proc = proc_with(
            "ancestry",
            &[
                (900, 1, "steam -silent"),
                (1000, 900, "/s/reaper SteamLaunch AppId=70 -- /s/wrapper"),
                (1001, 1000, "mars-game hl_linux"),
                (1002, 1001, "gamescope -f -- hl_linux"),
                (2000, 900, "steamwebhelper"),
                (3000, 1, "zen"),
            ],
        );
        assert!(window("gamescope", 1002).started_by_steam(&proc));
        assert!(!window("steam", 2000).started_by_steam(&proc));
        assert!(!window("zen", 3000).started_by_steam(&proc));
        assert!(!window("gone", 4242).started_by_steam(&proc));
        fs::remove_dir_all(proc).unwrap();
    }

    #[test]
    fn no_window_is_no_game() {
        let proc = proc_with("none", &[]);
        let nothing = Focused::of(Some(&json!({"window": null, "class": "steam_app_70"})));
        assert!(!nothing.started_by_steam(&proc));
        assert!(!Focused::of(None).started_by_steam(&proc));
    }

    #[test]
    fn a_new_title_is_still_the_same_window() {
        let before = window("steam_app_70", 5);
        let mut after = before.clone();
        after.title = "Paused".into();
        assert!(after.is_the_window_of(&before));
        assert!(!window("zen", 5).is_the_window_of(&before));
    }
}
