use std::time::Duration;

use serde_json::{Map, Value, json};

use crate::util::age;
use crate::util::py;

use super::NO_HELPER;
use super::countries::flag;
use super::files::{Files, s, str_of};
use super::glyphs::{GLYPH_EARTH, GLYPH_HOME};
use super::profile::{Profile, describe, key_title, resolve};
use super::status::{Status, StatusKind};

const EXIT_FRESH: Duration = Duration::from_mins(10);

fn bar_tooltip(f: &Files, ps: &[Profile], st: &Status) -> String {
    let where_ = describe(ps, st.name.as_deref());
    match st.kind {
        StatusKind::On => {
            let exit_ip = f
                .state_object("exit")
                .filter(|ex| {
                    st.name.is_some()
                        && ex.get("for").and_then(Value::as_str) == st.name.as_deref()
                        && py::truthy_opt(ex.get("ip"))
                })
                .map(|ex| str_of(&ex["ip"]));
            match exit_ip {
                Some(ip) => format!("VPN: {where_}\n{ip}"),
                None => format!("VPN: {where_}"),
            }
        }
        StatusKind::Connecting | StatusKind::Wait => format!("Connecting to {where_}…"),
        StatusKind::Silent => format!("{where_} isn't responding"),
        StatusKind::Bypassed => {
            format!("{where_} is up, but traffic isn't going through it · reconnecting")
        }
        StatusKind::Blocked => "VPN disconnected · internet blocked until it's back".to_string(),
        StatusKind::Off => "VPN off".to_string(),
    }
}

pub(in crate::modules::vpn) fn bar(f: &Files, ps: &[Profile], st: &Status) -> Value {
    let class = match st.kind {
        StatusKind::Connecting => "wait",
        StatusKind::Silent | StatusKind::Bypassed => "blocked",
        kind => kind.as_str(),
    };
    json!({"text": st.kind.glyph(), "class": class, "alt": st.kind.as_str(), "tooltip": bar_tooltip(f, ps, st)})
}

pub(in crate::modules::vpn) fn cli(ps: &[Profile], st: &Status) -> String {
    match &st.name {
        Some(n) => format!("{}: {}", st.kind.as_str(), describe(ps, Some(n))),
        None => st.kind.as_str().to_string(),
    }
}

fn connected_for(since: f64, now: f64) -> String {
    let elapsed = now - since;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "whole seconds, truncated toward zero as Python's int() does"
    )]
    let seconds = if elapsed.is_finite() {
        elapsed.trunc() as i64
    } else {
        0
    };
    age::clock(seconds)
}

pub(in crate::modules::vpn) fn exit_is_fresh(exit: &Map<String, Value>, now: f64) -> bool {
    now - py::number(exit.get("at"), 0.0) < EXIT_FRESH.as_secs_f64()
}

pub(in crate::modules::vpn) fn cached_exit<'a>(
    f: &'a Files,
    tunnel: Option<&str>,
) -> Option<&'a Map<String, Value>> {
    let exit = f.state_object("exit")?;
    let looked_up_for = exit.get("for");
    let same_tunnel = match tunnel {
        Some(n) => looked_up_for.and_then(Value::as_str) == Some(n),
        None => looked_up_for.is_none_or(Value::is_null),
    };
    same_tunnel.then_some(exit)
}

fn status_line(f: &Files, kind: StatusKind, now: f64) -> String {
    if !f.helper {
        return NO_HELPER.to_string();
    }
    match kind {
        StatusKind::On => {
            let since = f.state.get("up_since");
            if py::truthy_opt(since) {
                format!("Connected · {}", connected_for(py::number(since, 0.0), now))
            } else {
                "Connected".into()
            }
        }
        StatusKind::Connecting | StatusKind::Wait => "Connecting…".into(),
        StatusKind::Silent => "Not responding · trying again".into(),
        StatusKind::Bypassed => "Not protected · reconnecting".into(),
        StatusKind::Blocked => "Disconnected · internet blocked".into(),
        StatusKind::Off => "Not connected".into(),
    }
}

struct ExitShown {
    location: String,
    ip: String,
}

fn exit_shown(kind: StatusKind, exit: Option<&Map<String, Value>>) -> ExitShown {
    let unknown = || "—".to_string();
    if !matches!(kind, StatusKind::On | StatusKind::Off) {
        return ExitShown {
            location: unknown(),
            ip: unknown(),
        };
    }
    let Some(ex) = exit else {
        return ExitShown {
            location: "Checking…".into(),
            ip: unknown(),
        };
    };
    let place = [ex.get("city"), ex.get("country")]
        .into_iter()
        .flatten()
        .filter(|v| py::truthy(v))
        .map(str_of)
        .collect::<Vec<_>>()
        .join(", ");
    ExitShown {
        location: if place.is_empty() {
            "Unknown".into()
        } else {
            place
        },
        ip: ex.get("ip").map(str_of).unwrap_or_default(),
    }
}

pub(super) fn country_glyph(cc: &str) -> String {
    Some(flag(cc))
        .filter(|f| !f.is_empty())
        .unwrap_or_else(|| GLYPH_EARTH.into())
}

fn server_row_key(f: &Files, ps: &[Profile], st: &Status) -> Option<String> {
    if st.kind == StatusKind::Off {
        return f.target(ps);
    }
    let key = s(&f.state, "location")
        .filter(|l| !l.is_empty())
        .map(String::from)
        .or_else(|| f.target(ps));
    let name = st.name.clone().unwrap_or_default();
    if resolve(ps, key.as_deref()).contains(&name) {
        key
    } else {
        Some(format!("server/{name}"))
    }
}

fn server_row(ps: &[Profile], key: Option<&str>) -> Value {
    let servers = resolve(ps, key);
    let Some(p) = servers
        .first()
        .and_then(|n| ps.iter().find(|p| &p.name == n))
    else {
        return json!({"title": "Choose a Server", "glyph": GLYPH_EARTH, "value": ""});
    };
    let glyph = if p.own {
        GLYPH_HOME.to_string()
    } else {
        country_glyph(&p.cc)
    };
    json!({"title": key_title(ps, key), "glyph": glyph, "value": p.provider_note().unwrap_or("")})
}

pub(in crate::modules::vpn) fn panel(
    f: &Files,
    ps: &[Profile],
    st: &Status,
    now: f64,
    exit: Option<&Map<String, Value>>,
) -> Value {
    let kind = st.kind;
    let error = (!f.helper).then_some(NO_HELPER);
    let alert = kind.is_alert();
    let shown = exit_shown(kind, exit);
    let key = server_row_key(f, ps, st);
    let auto = f.auto_on();
    json!({
        "badge": kind.glyph(), "badge_on": kind == StatusKind::On, "badge_alert": alert,
        "line": status_line(f, kind, now), "line_error": error.is_some() || alert, "line_tip": error,
        "power": kind != StatusKind::Off, "power_sensitive": !ps.is_empty(),
        "location": shown.location, "ip": shown.ip,
        "server": server_row(ps, key.as_deref()), "here": key,
        "killswitch": py::truthy_opt(f.state.get("killswitch")), "auto": auto, "on_demand": if auto { "On" } else { "Off" },
        "manage": if ps.is_empty() { "None".to_string() } else { ps.len().to_string() },
    })
}
