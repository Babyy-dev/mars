use std::env;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

const STEAM_LAUNCH_WORD: &str = "SteamLaunch";
const STEAM_PROGRAM: &str = "steam";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct SteamProcesses {
    pub steam: bool,
    pub a_game: bool,
}

#[must_use]
pub(super) fn sysroot() -> PathBuf {
    env::var_os("MARS_SYSROOT")
        .filter(|root| !root.is_empty())
        .map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

#[must_use]
pub(super) fn proc_folder() -> PathBuf {
    sysroot().join("proc")
}

#[must_use]
pub(super) fn is_a_steam_launch(process: &Path) -> bool {
    fs::read(process.join("cmdline")).is_ok_and(|line| {
        line.split(|&byte| byte == 0)
            .any(|word| word == STEAM_LAUNCH_WORD.as_bytes())
    })
}

fn is_steam(process: &Path) -> bool {
    fs::read_to_string(process.join("comm")).is_ok_and(|name| name.trim_end() == STEAM_PROGRAM)
}

#[must_use]
pub(super) fn running(proc: &Path) -> SteamProcesses {
    let mut found = SteamProcesses::default();
    let Ok(listing) = fs::read_dir(proc) else {
        return found;
    };
    for process in listing.flatten() {
        let is_a_process = process
            .file_name()
            .to_str()
            .is_some_and(|name| name.bytes().all(|byte| byte.is_ascii_digit()));
        if !is_a_process {
            continue;
        }
        let folder = process.path();
        found.steam |= is_steam(&folder);
        found.a_game |= is_a_steam_launch(&folder);
    }
    found
}

#[cfg(test)]
mod tests {
    use std::process;

    use super::*;

    fn proc_with(name: &str, processes: &[(u32, &str, &str)]) -> PathBuf {
        let proc = env::temp_dir().join(format!("mars-core-processes-{}-{name}", process::id()));
        if proc.exists() {
            fs::remove_dir_all(&proc).unwrap();
        }
        fs::create_dir_all(proc.join("self")).unwrap();
        for (pid, program, command_line) in processes {
            let folder = proc.join(pid.to_string());
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("comm"), format!("{program}\n")).unwrap();
            fs::write(folder.join("cmdline"), command_line.replace(' ', "\0")).unwrap();
        }
        proc
    }

    #[test]
    fn steam_and_a_game_it_launched_are_told_apart() {
        let steam_alone = proc_with(
            "steam",
            &[
                (900, "steam", "/s/ubuntu12_32/steam -silent"),
                (901, "steamwebhelper", "x"),
            ],
        );
        assert_eq!(
            running(&steam_alone),
            SteamProcesses {
                steam: true,
                a_game: false
            }
        );
        let playing = proc_with(
            "playing",
            &[
                (900, "steam", "steam"),
                (1000, "reaper", "/s/reaper SteamLaunch AppId=70 -- /s/hl"),
            ],
        );
        assert_eq!(
            running(&playing),
            SteamProcesses {
                steam: true,
                a_game: true
            }
        );
        let neither = proc_with("neither", &[(3000, "steam.sh", "bash steam.sh")]);
        assert_eq!(running(&neither), SteamProcesses::default());
        for proc in [steam_alone, playing, neither] {
            fs::remove_dir_all(proc).unwrap();
        }
    }
}
