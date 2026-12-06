use std::io;
use std::process::{Command, Output};
use std::sync::LazyLock;
use std::thread;

use regex::Regex;
use serde_json::Value;

use super::error::VpnError;
use super::model::{self, Files, Paths, Profile};
use super::root_helper;
use super::state_file::{self, Changes};
use crate::util::now_s;
use crate::util::py;

const PICK_FROM: usize = 6;
const JOURNAL_LINES: &str = "8";
const LAN_UNIT: &str = "mars-vpn-lan.service";

static AVERAGE_ROUND_TRIP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"= [\d.]+/([\d.]+)/").expect("a valid pattern"));

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Started {
    ByHand,
    ForUntrustedNetwork,
}

fn run(program: &str, args: &[&str]) -> io::Result<Output> {
    Command::new(program).args(args).output()
}

fn last_line(text: &str) -> Option<&str> {
    text.trim().lines().next_back()
}

fn systemctl(verb: &str, units: &[String]) -> Result<(), VpnError> {
    if units.is_empty() {
        return Ok(());
    }
    let mut args = vec!["--no-ask-password", verb];
    args.extend(units.iter().map(String::as_str));
    let out = run("systemctl", &args)?;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    let lower = err.to_lowercase();
    if lower.contains("authentication required") || lower.contains("access denied") {
        return Err(VpnError::NoAccess);
    }
    Err(VpnError::Refused(last_line(&err).map_or_else(
        || format!("systemctl {verb} failed"),
        String::from,
    )))
}

fn wg_unit(name: &str) -> String {
    format!("wg-quick@{name}.service")
}

fn killswitch_unit(name: &str) -> String {
    format!("mars-vpn-killswitch@{name}.service")
}

pub(super) fn raise_killswitch(name: &str) -> Result<(), VpnError> {
    systemctl("reload-or-restart", &[killswitch_unit(name)])
}

fn active_killswitches() -> io::Result<Vec<String>> {
    let listing = run(
        "systemctl",
        &[
            "list-units",
            "--plain",
            "--no-legend",
            "--state=active",
            "mars-vpn-killswitch@*.service",
        ],
    )?;
    Ok(String::from_utf8_lossy(&listing.stdout)
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .map(String::from)
        .collect())
}

pub(super) fn lower_killswitches(keep: Option<&str>) -> Result<(), VpnError> {
    let kept = keep.map(killswitch_unit);
    let units: Vec<String> = active_killswitches()?
        .into_iter()
        .filter(|unit| kept.as_deref() != Some(unit.as_str()))
        .collect();
    systemctl("stop", &units)
}

pub(super) fn reload_killswitches() -> Result<(), VpnError> {
    systemctl("reload-or-restart", &active_killswitches()?)
}

pub(super) fn switch_lan(on: bool) -> Result<(), VpnError> {
    let verb = if on { "start" } else { "stop" };
    systemctl(verb, &[LAN_UNIT.to_string()])
}

pub(super) fn restart(name: &str) -> Result<(), VpnError> {
    systemctl("restart", &[wg_unit(name)])
}

pub(super) fn wg_error(name: &str, fallback: VpnError) -> VpnError {
    let unit = format!("_SYSTEMD_UNIT={}", wg_unit(name));
    let journal = run(
        "journalctl",
        &[
            &unit,
            "--since",
            "-2min",
            "-n",
            JOURNAL_LINES,
            "-o",
            "cat",
            "--no-pager",
        ],
    );
    let text = journal
        .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
        .unwrap_or_default();
    text.lines()
        .rfind(|line| !line.trim().is_empty() && !line.starts_with("[#]"))
        .map_or(fallback, |line| VpnError::Refused(line.to_string()))
}

fn save(paths: &Paths, changes: Changes) -> Result<(), VpnError> {
    state_file::save_state(paths, changes)?;
    Ok(())
}

fn flag_or_none(on: bool) -> Value {
    if on { Value::Bool(true) } else { Value::Null }
}

pub(super) fn connect(paths: &Paths, name: &str, started: Started) -> Result<(), VpnError> {
    let files = model::read(paths);
    if !files.profiles().iter().any(|p| p.name == name) {
        return Err(VpnError::NoServer(name.to_string()));
    }
    let killswitch = py::truthy_opt(files.state.get("killswitch"));
    let before = files.tunnel().map(|t| t.name.clone());
    let switching = before.as_deref() != Some(name);
    if killswitch {
        raise_killswitch(name)?;
    }
    if let Some(before) = before.as_deref().filter(|_| switching) {
        log_if_failed(systemctl("stop", &[wg_unit(before)]));
    }
    let now = now_s();
    let up_since = if switching {
        now.into()
    } else {
        files.state.get("up_since").cloned().unwrap_or(now.into())
    };
    save(
        paths,
        vec![
            ("profile", name.into()),
            ("last", name.into()),
            (
                "auto_on",
                flag_or_none(started == Started::ForUntrustedNetwork),
            ),
            ("changed", now.into()),
            ("up_since", up_since),
        ],
    )?;
    if switching && let Err(started) = systemctl("start", &[wg_unit(name)]) {
        let error = wg_error(name, started);
        go_back(paths, before.as_deref(), killswitch)?;
        return Err(error);
    }
    if killswitch {
        log_if_failed(raise_killswitch(name));
    }
    lower_killswitches(killswitch.then_some(name))
}

fn go_back(paths: &Paths, before: Option<&str>, killswitch: bool) -> Result<(), VpnError> {
    if let Some(before) = before
        && systemctl("start", &[wg_unit(before)]).is_ok()
    {
        let now = now_s();
        save(
            paths,
            vec![
                ("profile", before.into()),
                ("last", before.into()),
                ("changed", now.into()),
                ("up_since", now.into()),
            ],
        )?;
        if killswitch {
            log_if_failed(raise_killswitch(before));
        }
        return Ok(());
    }
    save(
        paths,
        vec![
            ("profile", Value::Null),
            ("auto_on", Value::Null),
            ("up_since", Value::Null),
            ("changed", now_s().into()),
        ],
    )?;
    log_if_failed(lower_killswitches(None));
    Ok(())
}

fn log_if_failed(outcome: Result<(), VpnError>) {
    if let Err(e) = outcome {
        log::info!("vpn: {e}");
    }
}

pub(super) fn connect_to(paths: &Paths, key: &str, started: Started) -> Result<(), VpnError> {
    let files = model::read(paths);
    let profiles = files.profiles();
    let names = model::resolve(&profiles, Some(key));
    if names.is_empty() {
        return Err(nothing_in(&profiles, key));
    }
    let already_on = files.tunnel().is_some_and(|t| names.contains(&t.name));
    if !already_on {
        connect(paths, &fastest(&profiles, &names), started)?;
    }
    if started == Started::ForUntrustedNetwork {
        return Ok(());
    }
    let mut chosen = vec![("location", key.into())];
    if !already_on {
        chosen.push(("used", used_once_more(&files, key)));
    }
    save(paths, chosen)
}

fn nothing_in(profiles: &[Profile], key: &str) -> VpnError {
    match key.strip_prefix("server/") {
        Some(name) => VpnError::NoServer(name.to_string()),
        None => VpnError::NothingIn(
            model::key_title(profiles, Some(key)).unwrap_or_else(|| key.to_string()),
        ),
    }
}

pub(super) fn remember_place(paths: &Paths, key: &str) -> Result<(), VpnError> {
    save(paths, vec![("location", key.into())])
}

fn used_once_more(files: &Files, key: &str) -> Value {
    let mut used = files
        .state
        .get("used")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let times = used.get(key).and_then(Value::as_u64).unwrap_or(0) + 1;
    used.insert(key.to_string(), times.into());
    Value::Object(used)
}

pub(super) fn connect_to_target(paths: &Paths) -> Result<(), VpnError> {
    let files = model::read(paths);
    let target = files.target(&files.profiles()).ok_or(VpnError::NoServers)?;
    connect_to(paths, &target, Started::ByHand)
}

pub(super) fn disconnect(paths: &Paths) -> Result<(), VpnError> {
    save(
        paths,
        vec![
            ("profile", Value::Null),
            ("auto_on", Value::Null),
            ("up_since", Value::Null),
            ("bypassed", Value::Null),
            ("changed", now_s().into()),
        ],
    )?;
    let lowered = lower_killswitches(None);
    let Some(current) = model::read(paths).tunnel().map(|t| t.name.clone()) else {
        return lowered;
    };
    log::info!("vpn: disconnecting {current}");
    systemctl("stop", &[wg_unit(&current)]).and(lowered)
}

pub(super) fn set_killswitch(paths: &Paths, on: bool) -> Result<(), VpnError> {
    let state = state_file::save_state(paths, vec![("killswitch", flag_or_none(on))])?;
    let outcome = if !on {
        lower_killswitches(None)
    } else if let Some(name) = state.get("profile").and_then(Value::as_str) {
        raise_killswitch(name)
    } else {
        Ok(())
    };
    if on && outcome.is_err() {
        save(paths, vec![("killswitch", Value::Null)])?;
    }
    outcome
}

pub(super) fn set_auto(paths: &Paths, on: bool) -> Result<(), VpnError> {
    save(paths, vec![("auto", on.into())])
}

pub(super) fn set_lan(paths: &Paths, on: bool) -> Result<(), VpnError> {
    switch_lan(on)?;
    log_if_failed(reload_killswitches());
    save(paths, vec![("lan", on.into())])
}

pub(super) fn set_auto_place(paths: &Paths, place: &str) -> Result<(), VpnError> {
    let value = match place {
        model::MOST_USED => Value::Null,
        model::LAST_USED => place.into(),
        key => {
            let profiles = model::read(paths).profiles();
            if model::resolve(&profiles, Some(key)).is_empty() {
                return Err(nothing_in(&profiles, key));
            }
            key.into()
        }
    };
    save(paths, vec![("auto_place", value)])
}

pub(super) fn set_trusted(paths: &Paths, ssid: &str, trusted: bool) -> Result<(), VpnError> {
    let files = model::read(paths);
    let mut networks: Vec<String> = model::trusted(&files)
        .into_iter()
        .filter(|s| s != ssid)
        .collect();
    if trusted {
        networks.push(ssid.to_string());
    }
    networks.sort();
    let value = if networks.is_empty() {
        Value::Null
    } else {
        networks.into()
    };
    save(paths, vec![("trusted", value)])
}

pub(super) fn remove(paths: &Paths, names: &[String]) -> Result<(), VpnError> {
    let mut args = vec!["remove"];
    args.extend(names.iter().map(String::as_str));
    root_helper::run(paths, &args, &[], root_helper::REMOVING_FAILED)
}

pub(super) fn disconnect_if_using(paths: &Paths, names: &[String]) {
    let files = model::read(paths);
    let intended = files.state.get("profile").and_then(Value::as_str);
    if intended.is_some_and(|name| names.iter().any(|n| n == name)) {
        log_if_failed(disconnect(paths));
    }
}

pub(super) fn intends_or_has_tunnel(files: &Files) -> bool {
    py::truthy_opt(files.state.get("profile")) || files.tunnel().is_some()
}

fn endpoint_host(endpoint: &str) -> &str {
    let host = endpoint.rsplit_once(':').map_or(endpoint, |(host, _)| host);
    host.trim_matches(['[', ']'])
}

fn round_trip_ms(host: &str) -> Option<f64> {
    let out = run("ping", &["-c", "1", "-W", "1", "-n", "-q", host]).ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    AVERAGE_ROUND_TRIP
        .captures(&text)?
        .get(1)?
        .as_str()
        .parse()
        .ok()
}

fn fastest(profiles: &[Profile], names: &[String]) -> String {
    if let [only] = names {
        return only.clone();
    }
    let sample = fastrand::choose_multiple(names.iter(), PICK_FROM);
    let answered: Vec<(f64, &String)> = thread::scope(|scope| {
        let pings: Vec<_> = sample
            .iter()
            .map(|name| {
                let endpoint = profiles
                    .iter()
                    .find(|p| &p.name == *name)
                    .and_then(|p| p.endpoints.first());
                scope.spawn(move || {
                    endpoint
                        .and_then(|e| round_trip_ms(endpoint_host(e)))
                        .map(|ms| (ms, *name))
                })
            })
            .collect();
        pings
            .into_iter()
            .filter_map(|ping| ping.join().ok().flatten())
            .collect()
    });
    answered
        .iter()
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, name)| *name)
        .or(sample.first().copied())
        .cloned()
        .unwrap_or_default()
}
