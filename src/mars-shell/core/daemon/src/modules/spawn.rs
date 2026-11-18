use std::env;
use std::io;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

use crate::mailbox::{Cmd, CmdError};
use crate::module::{BoxFuture, Ctx, Module};
use crate::options;
use crate::util;

pub(super) struct Spawn;

impl Module for Spawn {
    fn id(&self) -> &'static str {
        "spawn"
    }

    fn run(&self, ctx: Ctx) -> BoxFuture {
        Box::pin(async move {
            loop {
                let cmd = ctx.cmd().await;
                handle(&ctx, cmd);
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Launch {
    pub argv: Vec<String>,
    pub cwd: Option<PathBuf>,
    pub token: Option<String>,
}

const TERMINAL: &str = "ghostty";

struct Args<'args>(&'args Value);

impl Args<'_> {
    fn text(&self, key: &str) -> Result<Option<String>, CmdError> {
        match self.0.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(text)) => Ok(Some(text.clone())),
            Some(_) => Err(CmdError::bad_request(format!("{key}: a string"))),
        }
    }

    fn non_empty_text(&self, key: &str) -> Result<Option<String>, CmdError> {
        Ok(self.text(key)?.filter(|text| !text.is_empty()))
    }

    fn flag(&self, key: &str) -> Result<bool, CmdError> {
        match self.0.get(key) {
            None | Some(Value::Null) => Ok(false),
            Some(Value::Bool(flag)) => Ok(*flag),
            Some(_) => Err(CmdError::bad_request(format!("{key}: true or false"))),
        }
    }

    fn strings(&self, key: &str) -> Result<Vec<String>, CmdError> {
        let wrong = || CmdError::bad_request(format!("{key}: a list of strings"));
        let list = self
            .0
            .get(key)
            .and_then(Value::as_array)
            .ok_or_else(wrong)?;
        list.iter()
            .map(|item| item.as_str().map(String::from).ok_or_else(wrong))
            .collect()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Started {
    AsApp,
    AsItIs,
}

fn plan(
    verb: &str,
    args: &Value,
    env: &dyn Fn(&str) -> Option<String>,
    have: &dyn Fn(&str) -> bool,
) -> Result<Launch, CmdError> {
    let args = Args(args);
    let token = args.non_empty_text("token")?;
    let (mut argv, started) = match verb {
        "spawn.cmd" => command_argv(&args, env)?,
        "spawn.open" => {
            let uri = args
                .non_empty_text("uri")?
                .ok_or_else(|| CmdError::bad_request("uri: a string".into()))?;
            (vec!["xdg-open".to_string(), uri], Started::AsApp)
        }
        "spawn.app" => {
            let id = args
                .non_empty_text("desktop_id")?
                .ok_or_else(|| CmdError::bad_request("desktop_id: a string".into()))?;
            let id = match args.non_empty_text("action")? {
                Some(action) => format!("{id}:{action}"),
                None => id,
            };
            (vec![id], Started::AsApp)
        }
        other => return Err(CmdError::unknown(format!("no command {other}"))),
    };
    if started == Started::AsApp && have("uwsm-app") {
        argv.splice(0..0, ["uwsm-app".to_string(), "--".to_string()]);
    }
    let cwd = match args.text("cwd")? {
        None => None,
        Some(cwd) => {
            let cwd = PathBuf::from(&cwd);
            if !cwd.is_absolute() {
                return Err(CmdError::bad_request("cwd: an absolute path".into()));
            }
            Some(cwd)
        }
    };
    Ok(Launch { argv, cwd, token })
}

fn command_argv(
    args: &Args<'_>,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<(Vec<String>, Started), CmdError> {
    let argv = args.strings("argv")?;
    let terminal = args.flag("terminal")?;
    if argv.is_empty() && !terminal {
        return Err(CmdError::bad_request("argv: empty".into()));
    }
    let folder = args.text("folder")?;
    if !terminal {
        if folder.is_some() {
            return Err(CmdError::bad_request("folder: only with terminal".into()));
        }
        let started = if args.flag("app")? {
            Started::AsApp
        } else {
            Started::AsItIs
        };
        return Ok((argv, started));
    }
    let mut in_terminal = vec![env("TERMINAL").unwrap_or_else(|| TERMINAL.to_string())];
    if let Some(folder) = folder {
        if !folder.starts_with('/') {
            return Err(CmdError::bad_request("folder: an absolute path".into()));
        }
        in_terminal.push(format!("--working-directory={folder}"));
    }
    if !argv.is_empty() {
        in_terminal.push("-e".into());
    }
    in_terminal.extend(argv);
    Ok((in_terminal, Started::AsApp))
}

fn handle(ctx: &Ctx, cmd: Cmd) {
    if !cmd.verb.starts_with("spawn.") {
        let verb = &cmd.verb;
        return cmd
            .reply
            .err(CmdError::unknown(format!("no command {verb}")));
    }
    if let Err(error) = ctx.acting() {
        return cmd.reply.err(error);
    }
    let planned = plan(
        &cmd.verb,
        &cmd.args,
        &|name| env::var(name).ok(),
        &|program| util::which(program).is_some(),
    );
    let launch = match planned {
        Ok(launch) => launch,
        Err(error) => return cmd.reply.err(error),
    };
    if let Some(cwd) = &launch.cwd
        && !cwd.is_dir()
    {
        return cmd.reply.err(CmdError::bad_request(format!(
            "cwd: {} isn't a folder",
            cwd.display()
        )));
    }
    log::info!("starting {:?}", launch.argv);
    cmd.reply.send(start(&launch).map(|()| json!({})));
}

pub(super) fn open_as_app(uri: &str) -> Result<(), CmdError> {
    let launch = plan(
        "spawn.open",
        &json!({"uri": uri}),
        &|name| env::var(name).ok(),
        &|program| util::which(program).is_some(),
    )?;
    start(&launch)
}

pub(super) fn start_as_app(argv: &[&str]) -> Result<(), CmdError> {
    let launch = plan(
        "spawn.cmd",
        &json!({"argv": argv, "app": true}),
        &|name| env::var(name).ok(),
        &|program| util::which(program).is_some(),
    )?;
    start(&launch)
}

fn start(launch: &Launch) -> Result<(), CmdError> {
    let mut command = Command::new(&launch.argv[0]);
    command
        .args(&launch.argv[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    child_env(&mut command, launch.token.as_deref());
    if let Some(dir) = launch.cwd.clone().or_else(home_dir) {
        command.current_dir(dir);
    }
    util::spawn_detached(command).map_err(|error| {
        let name = &launch.argv[0];
        log::warn!("{name}: {error}");
        CmdError::new("failed", format!("{name}: {}", io_text(&error)))
    })
}

fn home_dir() -> Option<PathBuf> {
    env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
        .filter(|home| home.is_dir())
}

fn io_text(error: &io::Error) -> String {
    let text = error.to_string();
    match text.find(" (os error") {
        Some(errno_at) => text[..errno_at].to_string(),
        None => text,
    }
}

pub(super) fn child_env(command: &mut Command, token: Option<&str>) {
    for var in [
        "LD_PRELOAD",
        "PYTHONPATH",
        "XDG_ACTIVATION_TOKEN",
        "DESKTOP_STARTUP_ID",
    ] {
        command.env_remove(var);
    }
    for var in ["XDG_STATE_HOME", "XDG_CACHE_HOME"] {
        let marker = format!("MARS_CORE_USER_{var}");
        if env::var_os(&marker).is_some() {
            match options::user_dir(var) {
                Some(value) => command.env(var, value),
                None => command.env_remove(var),
            };
            command.env_remove(marker);
        }
    }
    if let Some(token) = token {
        command.env("XDG_ACTIVATION_TOKEN", token);
    }
}

#[cfg(test)]
mod goldens {
    use super::*;

    const GOLDENS: &str = include_str!("../../../goldens/spawn.jsonl");

    #[test]
    fn the_ui_commands_run_what_launch_ran() {
        let mut n = 0;
        for line in GOLDENS.lines() {
            let c: Value = serde_json::from_str(line).unwrap();
            if c["case"] == "host env" {
                let removed: Vec<String> = serde_json::from_value(c["removed"].clone()).unwrap();
                assert_eq!(
                    removed,
                    ["LD_PRELOAD", "PYTHONPATH"],
                    "host.main() changed: update child_env()"
                );
                continue;
            }
            let py = &c["py"];
            assert_eq!(
                (
                    py["start_new_session"].clone(),
                    py["stdin"].clone(),
                    py["stdout"].clone(),
                    py["stderr"].clone()
                ),
                (json!(true), json!(true), json!(true), json!(true)),
                "{c}"
            );
            assert_eq!(
                (py["env"].clone(), py["cwd"].clone()),
                (json!(false), Value::Null),
                "{c}"
            );
            let terminal = c["terminal"].as_str().map(String::from);
            let uwsm = c["uwsm"].as_bool().unwrap();
            let got = plan(
                c["ui"]["do"].as_str().unwrap(),
                &c["ui"]["args"],
                &|k| (k == "TERMINAL").then(|| terminal.clone()).flatten(),
                &|p| uwsm && p == "uwsm-app",
            )
            .unwrap();
            assert_eq!(json!(got.argv), py["argv"], "{}", c["name"]);
            n += 1;
        }
        assert_eq!(n, 24);
    }

    #[test]
    fn bad_commands_are_refused_before_anything_runs() {
        let none = |_: &str| None;
        let no = |_: &str| false;
        for (verb, args) in [
            ("spawn.cmd", json!({})),
            ("spawn.cmd", json!({"argv": []})),
            ("spawn.cmd", json!({"argv": "pavucontrol"})),
            ("spawn.cmd", json!({"argv": ["a", 1]})),
            ("spawn.cmd", json!({"argv": ["a"], "app": "yes"})),
            ("spawn.cmd", json!({"argv": ["a"], "cwd": "relative/dir"})),
            ("spawn.cmd", json!({"argv": ["a"], "folder": "/tmp"})),
            (
                "spawn.cmd",
                json!({"argv": [], "terminal": true, "folder": "tmp"}),
            ),
            ("spawn.open", json!({})),
            ("spawn.open", json!({"uri": ""})),
            ("spawn.app", json!({"desktop_id": 3})),
        ] {
            assert_eq!(
                plan(verb, &args, &none, &no).unwrap_err().code,
                "bad_request",
                "{verb} {args}"
            );
        }
        assert_eq!(
            plan("spawn.fork", &json!({}), &none, &no).unwrap_err().code,
            "unknown"
        );
        let t = plan(
            "spawn.cmd",
            &json!({"argv": [], "terminal": true}),
            &none,
            &|p| p == "uwsm-app",
        )
        .unwrap();
        assert_eq!(t.argv, ["uwsm-app", "--", "ghostty"]);
        let t = plan(
            "spawn.cmd",
            &json!({"argv": ["x"], "cwd": "/tmp", "token": "abc"}),
            &none,
            &no,
        )
        .unwrap();
        assert_eq!(
            t,
            Launch {
                argv: vec!["x".into()],
                cwd: Some("/tmp".into()),
                token: Some("abc".into())
            }
        );
    }
}
