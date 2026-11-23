#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

pub mod common;

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use common::Core;
use common::calls;
use common::eventually;
use common::game::Desk;
use common::logging_script;
use common::snap;
use common::user_manager::FakeUserManager;
use mars_core_proto::Role;
use serde_json::Value;
use serde_json::json;

const SOON: Duration = Duration::from_secs(3);
const STEAM_PID: &str = "900";
const GAME_PID: &str = "1000";
const ACCOUNTS: [&str; 2] = ["11", "22"];
const CONFIG: &str = "\"UserLocalConfigStore\"\n{\n\t\"Software\"\n\t{\n\t\t\"Valve\"\n\t\t{\n\t\t\t\"Steam\"\n\t\t\t{\n\t\t\t\t\"apps\"\n\t\t\t\t{\n\t\t\t\t\t\"70\"\n\t\t\t\t\t{\n\t\t\t\t\t\t\"LastPlayed\"\t\t\"1528825254\"\n\t\t\t\t\t\t\"LaunchOptions\"\t\t\"-novid\"\n\t\t\t\t\t}\n\t\t\t\t}\n\t\t\t}\n\t\t}\n\t}\n}\n";

struct Gamer {
    desk: Desk,
    steam: PathBuf,
    bin: PathBuf,
    proc: PathBuf,
    user_manager: FakeUserManager,
}

impl Gamer {
    fn new(name: &str) -> Gamer {
        let desk = Desk::new(name);
        let steam = desk.root.join("data/Steam");
        let bin = desk.root.join("bin");
        let proc = desk.root.join("sys/proc");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(&proc).unwrap();
        let steam_comm = proc.join(STEAM_PID).join("comm");
        logging_script(
            &bin,
            "steam",
            &format!(
                "case \"$1\" in -shutdown) echo exited > {} ;; esac\n",
                steam_comm.display()
            ),
        );
        Gamer {
            desk,
            steam,
            bin,
            proc,
            user_manager: FakeUserManager::start(),
        }
    }

    fn install_steam(&self) {
        fs::create_dir_all(self.steam.join("steamapps")).unwrap();
        fs::write(
            self.steam.join("steamapps/libraryfolders.vdf"),
            format!(
                "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}\n",
                self.steam.display()
            ),
        )
        .unwrap();
        for (app_id, name) in [("70", "Half-Life"), ("80", "Portal")] {
            fs::write(
                self.steam
                    .join(format!("steamapps/appmanifest_{app_id}.acf")),
                format!(
                    "\"AppState\"\n{{\n\t\"appid\"\t\t\"{app_id}\"\n\t\"name\"\t\t\"{name}\"\n}}\n"
                ),
            )
            .unwrap();
        }
        for account in ACCOUNTS {
            let config = self.config_file(account);
            fs::create_dir_all(config.parent().unwrap()).unwrap();
            fs::write(config, CONFIG).unwrap();
        }
    }

    fn config_file(&self, account: &str) -> PathBuf {
        self.steam
            .join(format!("userdata/{account}/config/localconfig.vdf"))
    }

    fn configs(&self) -> Vec<String> {
        ACCOUNTS
            .iter()
            .map(|account| fs::read_to_string(self.config_file(account)).unwrap())
            .collect()
    }

    fn process(&self, pid: &str, program: &str, command_line: &str) {
        let folder = self.proc.join(pid);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("comm"), format!("{program}\n")).unwrap();
        fs::write(folder.join("cmdline"), command_line.replace(' ', "\0")).unwrap();
    }

    fn core(&self) -> Core {
        let data = self.desk.root.join("data");
        let sysroot = self.desk.root.join("sys");
        self.desk.core(
            "hypr,gamemode",
            &[],
            &[
                ("XDG_DATA_HOME", data.to_str().unwrap()),
                ("MARS_SYSROOT", sysroot.to_str().unwrap()),
                ("PATH", self.bin.to_str().unwrap()),
                ("DBUS_SESSION_BUS_ADDRESS", self.user_manager.address()),
            ],
        )
    }
}

fn steam_state(core: &Core) -> Value {
    snap(&core.socket(), "gamemode")["steam"].clone()
}

fn launch_options(core: &Core, on: bool) -> Result<Value, String> {
    core.client(Role::Ui)
        .call("gamemode.launch_options", json!({"on": on}))
        .unwrap()
        .map_err(|refused| refused.code)
}

#[test]
fn every_game_gets_mars_game_and_loses_it_again_while_steam_is_closed() {
    let gamer = Gamer::new("closed");
    gamer.install_steam();
    let core = gamer.core();
    eventually(SOON, || {
        steam_state(&core) == json!({"games": 2, "with_mars_game": 0, "busy": false})
    });

    assert_eq!(
        launch_options(&core, true),
        Ok(json!({"games": 2, "changed": 2}))
    );
    assert_eq!(
        steam_state(&core),
        json!({"games": 2, "with_mars_game": 2, "busy": false})
    );
    for config in gamer.configs() {
        assert!(
            config.contains("\t\t\t\t\t\t\"LaunchOptions\"\t\t\"mars-game %command% -novid\"\n"),
            "{config}"
        );
        assert!(
            config.contains("\t\t\t\t\t\"80\"\n\t\t\t\t\t{\n\t\t\t\t\t\t\"LaunchOptions\"\t\t\"mars-game %command%\"\n\t\t\t\t\t}\n\t\t\t\t}\n"),
            "{config}"
        );
    }
    let backup = gamer.config_file("11").with_extension("vdf.mars-backup");
    assert_eq!(fs::read_to_string(&backup).unwrap(), CONFIG);
    assert_eq!(
        launch_options(&core, true),
        Ok(json!({"games": 2, "changed": 0}))
    );

    assert_eq!(
        launch_options(&core, false),
        Ok(json!({"games": 2, "changed": 2}))
    );
    assert_eq!(steam_state(&core)["with_mars_game"], 0);
    for config in gamer.configs() {
        assert!(config.contains("\"%command% -novid\""), "{config}");
        assert!(config.contains("\"LaunchOptions\"\t\t\"\""), "{config}");
    }
    assert_eq!(fs::read_to_string(&backup).unwrap(), CONFIG);
    assert_eq!(calls(&gamer.bin), Vec::<String>::new());
}

#[test]
fn a_running_steam_is_closed_for_the_change_and_started_again() {
    let gamer = Gamer::new("running");
    gamer.install_steam();
    gamer.process(STEAM_PID, "steam", "/s/ubuntu12_32/steam -silent");
    let core = gamer.core();
    eventually(SOON, || steam_state(&core)["games"] == 2);

    assert_eq!(
        launch_options(&core, true),
        Ok(json!({"games": 2, "changed": 2}))
    );
    assert_eq!(steam_state(&core)["with_mars_game"], 2);
    eventually(SOON, || calls(&gamer.bin).len() == 2);
    assert_eq!(calls(&gamer.bin), ["steam -shutdown", "steam -silent"]);
    let scopes = gamer.user_manager.scopes();
    assert_eq!(scopes.len(), 1);
    assert!(scopes[0].unit.starts_with("app-"), "{}", scopes[0].unit);
    assert!(scopes[0].unit.contains("-steam-"), "{}", scopes[0].unit);
}

#[test]
fn nothing_changes_while_a_game_is_played() {
    let gamer = Gamer::new("playing");
    gamer.install_steam();
    gamer.process(STEAM_PID, "steam", "/s/ubuntu12_32/steam -silent");
    gamer.process(
        GAME_PID,
        "reaper",
        "/s/reaper SteamLaunch AppId=70 -- /s/hl",
    );
    let core = gamer.core();
    eventually(SOON, || steam_state(&core)["games"] == 2);

    assert_eq!(launch_options(&core, true), Err("playing".to_string()));
    assert_eq!(gamer.configs(), [CONFIG, CONFIG]);
    assert_eq!(steam_state(&core)["busy"], false);
    assert_eq!(calls(&gamer.bin), Vec::<String>::new());
}

#[test]
fn without_steam_there_is_nothing_to_count_until_a_recount_finds_it() {
    let gamer = Gamer::new("absent");
    let core = gamer.core();
    eventually(SOON, || snap(&core.socket(), "gamemode")["on"] == false);
    assert_eq!(steam_state(&core), Value::Null);
    assert_eq!(launch_options(&core, true), Err("unavailable".to_string()));

    gamer.install_steam();
    core.client(Role::Ui)
        .call("gamemode.recount", json!({}))
        .unwrap()
        .unwrap();
    assert_eq!(
        steam_state(&core),
        json!({"games": 2, "with_mars_game": 0, "busy": false})
    );
}

#[test]
fn an_observing_core_changes_no_launch_options() {
    let gamer = Gamer::new("observing");
    gamer.install_steam();
    let core = gamer.desk.core(
        "hypr,gamemode",
        &["--observe"],
        &[(
            "XDG_DATA_HOME",
            gamer.desk.root.join("data").to_str().unwrap(),
        )],
    );
    eventually(SOON, || steam_state(&core)["games"] == 2);
    assert_eq!(launch_options(&core, true), Err("denied".to_string()));
    assert_eq!(gamer.configs(), [CONFIG, CONFIG]);
}
