use std::env;
use std::fs;
use std::io;
use std::process::{Command, Stdio};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value, json};

use super::model::{self, Paths};
use super::state_file;
use crate::options::{Options, Profile};
use crate::util::now_s;

const EXIT_URLS: [&str; 2] = ["https://am.i.mullvad.net/json", "https://ipinfo.io/json"];
const TEST_EXIT_URLS: &str = "MARS_CORE_VPN_EXIT_URLS";
const MULLVAD_RELAYS: &str = "https://api.mullvad.net/www/relays/wireguard/";
const EXIT_LOOKUP_SECONDS: &str = "6";
const RELAYS_SECONDS: &str = "15";
const AGENT: &str = "mars-vpn";
const COUNTRY_CODE_LENGTH: usize = 2;

static AUTONOMOUS_SYSTEM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^AS\d+\s+").expect("a valid pattern"));

#[must_use]
pub(super) fn exit_urls(opts: &Options) -> Vec<String> {
    if let Some(urls) = env::var_os(TEST_EXIT_URLS) {
        return urls
            .to_string_lossy()
            .split(',')
            .filter(|u| !u.is_empty())
            .map(String::from)
            .collect();
    }
    if opts.profile == Profile::Test {
        return Vec::new();
    }
    EXIT_URLS.iter().map(ToString::to_string).collect()
}

fn fetch(url: &str, seconds: &str) -> Option<Value> {
    let out = Command::new("curl")
        .args(["-fsS", "--max-time", seconds, "-A", AGENT, url])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    serde_json::from_slice(&out.stdout).ok()
}

fn text(found: &Map<String, Value>, key: &str) -> String {
    found
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn exit_from(found: &Map<String, Value>) -> Option<Map<String, Value>> {
    let ip = found
        .get("ip")
        .and_then(Value::as_str)
        .filter(|ip| !ip.is_empty())?;
    let said = text(found, "country");
    let (country, code) = if said.chars().count() == COUNTRY_CODE_LENGTH {
        let code = said.to_uppercase();
        let name = model::country_name(&code).map_or_else(|| code.clone(), String::from);
        (name, code)
    } else {
        let code = model::country_code(&said).unwrap_or_default().to_string();
        (said, code)
    };
    let organization = Some(text(found, "organization"))
        .filter(|o| !o.is_empty())
        .unwrap_or_else(|| text(found, "org"));
    let organization = AUTONOMOUS_SYSTEM.replace(&organization, "").into_owned();
    let exit = json!({"ip": ip, "city": text(found, "city"), "country": country, "cc": code, "org": organization});
    exit.as_object().cloned()
}

fn look_up_exit(urls: &[String]) -> Option<Map<String, Value>> {
    urls.iter()
        .find_map(|url| match fetch(url, EXIT_LOOKUP_SECONDS)? {
            Value::Object(found) => exit_from(&found),
            _ => None,
        })
}

pub(super) fn remember_exit(paths: &Paths, urls: &[String]) -> io::Result<()> {
    let name = model::read(paths).tunnel().map(|t| t.name.clone());
    let Some(mut exit) = look_up_exit(urls) else {
        return Ok(());
    };
    let files = model::read(paths);
    if files.tunnel().map(|t| t.name.clone()) != name {
        return Ok(());
    }
    let (city, code) = (exit["city"].clone(), exit["cc"].clone());
    exit.insert("for".into(), name.clone().into());
    exit.insert("at".into(), now_s().into());
    let mut changes = vec![("exit", Value::Object(exit))];
    if let Some(name) = name.filter(|n| !model::truthy(files.places.get(n))) {
        let mut seen = files
            .state
            .get("seen")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let known_code = seen.get(&name).and_then(|s| s.get("cc")).cloned();
        let code = if model::truthy(Some(&code)) {
            code
        } else {
            known_code.unwrap_or_else(|| "".into())
        };
        seen.insert(name, json!({"city": city, "cc": code}));
        changes.push(("seen", Value::Object(seen)));
    }
    state_file::save_state(paths, changes)?;
    Ok(())
}

pub(super) fn fetch_places(paths: &Paths) -> io::Result<()> {
    let Some(Value::Array(relays)) = fetch(MULLVAD_RELAYS, RELAYS_SECONDS) else {
        return Ok(());
    };
    let mut places = Map::new();
    for relay in &relays {
        let field = |key: &str| relay.get(key).and_then(Value::as_str);
        let Some(host) = field("hostname").filter(|h| !h.is_empty()) else {
            continue;
        };
        let (Some(code), Some(country), Some(city)) = (
            field("country_code"),
            field("country_name"),
            field("city_name"),
        ) else {
            return Ok(());
        };
        places.insert(host.into(), json!([code.to_uppercase(), country, city]));
    }
    fs::create_dir_all(&paths.state_dir)?;
    let path = paths.places();
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, Value::Object(places).to_string())?;
    fs::rename(&temporary, &path)
}
