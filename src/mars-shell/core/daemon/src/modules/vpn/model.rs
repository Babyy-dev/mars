use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use serde_json::{Map, Value, json};

use crate::util::age;
use crate::util::py;
use crate::util::xdg;

pub(super) const NO_HELPER: &str = "mars-vpn isn't set up here yet: run setup.sh first.";
const VERIFY_FOR: Duration = Duration::from_secs(12);
const EXIT_FRESH: Duration = Duration::from_mins(10);
const PROVIDER_ORDER: [&str; 4] = ["Mullvad", "Proton", "Self-hosted", WARP_PROVIDER];

pub(super) const WARP_PROVIDER: &str = "Cloudflare";
pub(super) const WARP_NAME: &str = "warp";
pub(super) const WARP_OFFER: &str = "offer/warp";
const WARP_TITLE: &str = "Cloudflare WARP";
const WARP_VALUE: &str = "Free";
const WARP_PAGE: &str = "warp";

pub(super) const MOST_USED: &str = "most-used";
pub(super) const LAST_USED: &str = "last-used";

const REGIONAL_INDICATOR_A: u32 = 0x1f1e6;

const GLYPH_OFF: &str = "\u{F0499}";
const GLYPH_ON: &str = "\u{F099D}";
const GLYPH_WAIT: &str = "\u{F0780}";
const GLYPH_ALERT: &str = "\u{F0ECC}";
const GLYPH_HOME: &str = "\u{F02DC}";
const GLYPH_EARTH: &str = "\u{F059F}";

static NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_=+.-]{1,15}$").expect("a valid pattern"));
static MULLVAD_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-z]{2}-[a-z]{3}-wg-\d+$").expect("a valid pattern"));

const COUNTRIES: &[(&str, &str)] = &[
    ("AE", "United Arab Emirates"),
    ("AL", "Albania"),
    ("AM", "Armenia"),
    ("AR", "Argentina"),
    ("AT", "Austria"),
    ("AU", "Australia"),
    ("AZ", "Azerbaijan"),
    ("BA", "Bosnia"),
    ("BD", "Bangladesh"),
    ("BE", "Belgium"),
    ("BG", "Bulgaria"),
    ("BH", "Bahrain"),
    ("BR", "Brazil"),
    ("BT", "Bhutan"),
    ("BY", "Belarus"),
    ("CA", "Canada"),
    ("CH", "Switzerland"),
    ("CL", "Chile"),
    ("CN", "China"),
    ("CO", "Colombia"),
    ("CR", "Costa Rica"),
    ("CY", "Cyprus"),
    ("CZ", "Czechia"),
    ("DE", "Germany"),
    ("DK", "Denmark"),
    ("DZ", "Algeria"),
    ("EC", "Ecuador"),
    ("EE", "Estonia"),
    ("EG", "Egypt"),
    ("ES", "Spain"),
    ("FI", "Finland"),
    ("FR", "France"),
    ("GB", "United Kingdom"),
    ("GE", "Georgia"),
    ("GR", "Greece"),
    ("GT", "Guatemala"),
    ("HK", "Hong Kong"),
    ("HR", "Croatia"),
    ("HU", "Hungary"),
    ("ID", "Indonesia"),
    ("IE", "Ireland"),
    ("IL", "Israel"),
    ("IN", "India"),
    ("IS", "Iceland"),
    ("IT", "Italy"),
    ("JO", "Jordan"),
    ("JP", "Japan"),
    ("KE", "Kenya"),
    ("KH", "Cambodia"),
    ("KR", "South Korea"),
    ("KW", "Kuwait"),
    ("KZ", "Kazakhstan"),
    ("LA", "Laos"),
    ("LK", "Sri Lanka"),
    ("LT", "Lithuania"),
    ("LU", "Luxembourg"),
    ("LV", "Latvia"),
    ("MA", "Morocco"),
    ("MD", "Moldova"),
    ("MK", "North Macedonia"),
    ("MM", "Myanmar"),
    ("MN", "Mongolia"),
    ("MT", "Malta"),
    ("MX", "Mexico"),
    ("MY", "Malaysia"),
    ("NG", "Nigeria"),
    ("NL", "Netherlands"),
    ("NO", "Norway"),
    ("NP", "Nepal"),
    ("NZ", "New Zealand"),
    ("OM", "Oman"),
    ("PA", "Panama"),
    ("PE", "Peru"),
    ("PH", "Philippines"),
    ("PK", "Pakistan"),
    ("PL", "Poland"),
    ("PR", "Puerto Rico"),
    ("PT", "Portugal"),
    ("QA", "Qatar"),
    ("RO", "Romania"),
    ("RS", "Serbia"),
    ("RU", "Russia"),
    ("SA", "Saudi Arabia"),
    ("SE", "Sweden"),
    ("SG", "Singapore"),
    ("SI", "Slovenia"),
    ("SK", "Slovakia"),
    ("TH", "Thailand"),
    ("TN", "Tunisia"),
    ("TR", "Türkiye"),
    ("TW", "Taiwan"),
    ("UA", "Ukraine"),
    ("US", "United States"),
    ("UY", "Uruguay"),
    ("VE", "Venezuela"),
    ("VN", "Vietnam"),
    ("ZA", "South Africa"),
];

pub(super) fn country_name(cc: &str) -> Option<&'static str> {
    COUNTRIES.iter().find(|(c, _)| *c == cc).map(|(_, n)| *n)
}

pub(super) fn country_code(name: &str) -> Option<&'static str> {
    COUNTRIES.iter().find(|(_, n)| *n == name).map(|(c, _)| *c)
}

pub(super) fn is_mullvad_name(name: &str) -> bool {
    MULLVAD_NAME.is_match(name)
}

#[derive(Clone, Debug)]
pub(super) struct Paths {
    pub net: PathBuf,
    pub index: PathBuf,
    pub ks_mark: PathBuf,
    pub lan_mark: PathBuf,
    pub helper: PathBuf,
    pub state_dir: PathBuf,
}

impl Paths {
    pub(super) fn from_env() -> Paths {
        let root = std::env::var_os("MARS_SYSROOT")
            .filter(|v| !v.is_empty())
            .map_or_else(|| PathBuf::from("/"), PathBuf::from);
        let state_home = xdg::user_state();
        Paths::under(&root, &state_home.join("mars"))
    }

    pub(super) fn under(root: &Path, state_dir: &Path) -> Paths {
        Paths {
            net: root.join("sys/class/net"),
            index: root.join("var/lib/mars-vpn/profiles.json"),
            ks_mark: root.join("run/mars-vpn/killswitch"),
            lan_mark: root.join("run/mars-vpn/lan"),
            helper: root.join("etc/mars/vpn-helper"),
            state_dir: state_dir.to_path_buf(),
        }
    }

    pub(super) fn state(&self) -> PathBuf {
        self.state_dir.join("vpn.json")
    }

    pub(super) fn places(&self) -> PathBuf {
        self.state_dir.join("vpn-places.json")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Iface {
    pub name: String,
    pub wireguard: bool,
    pub rx_packets: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Files {
    pub index: Vec<Value>,
    pub state: Map<String, Value>,
    pub places: Map<String, Value>,
    pub killswitch: Option<String>,
    pub lan_in_effect: bool,
    pub net: Vec<Iface>,
    pub helper: bool,
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

pub(super) fn read(p: &Paths) -> Files {
    let index = match read_json(&p.index) {
        Some(Value::Array(a)) => a,
        _ => Vec::new(),
    };
    let obj = |v: Option<Value>| match v {
        Some(Value::Object(m)) => m,
        _ => Map::new(),
    };
    let killswitch = std::fs::read(&p.ks_mark)
        .ok()
        .map(|b| py::strip(&String::from_utf8_lossy(&b)).to_string())
        .filter(|s| !s.is_empty());
    let mut net = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&p.net) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let dir = p.net.join(&name);
            let wireguard = std::fs::read(dir.join("uevent"))
                .is_ok_and(|b| String::from_utf8_lossy(&b).contains("DEVTYPE=wireguard"));
            let rx_packets = if wireguard { rx_packets(&dir) } else { 0 };
            net.push(Iface {
                name,
                wireguard,
                rx_packets,
            });
        }
    }
    Files {
        index,
        state: obj(read_json(&p.state())),
        places: obj(read_json(&p.places())),
        killswitch,
        lan_in_effect: p.lan_mark.exists(),
        net,
        helper: p.helper.exists(),
    }
}

fn rx_packets(dir: &Path) -> i64 {
    let stats = dir.join("statistics");
    let mut out = [0i64; 4];
    for (i, f) in ["rx_bytes", "tx_bytes", "rx_packets", "tx_packets"]
        .iter()
        .enumerate()
    {
        let Some(n) = std::fs::read(stats.join(f))
            .ok()
            .and_then(|b| py::int(&String::from_utf8_lossy(&b)))
        else {
            return 0;
        };
        out[i] = n;
    }
    out[2]
}

fn s<'a>(m: &'a Map<String, Value>, k: &str) -> Option<&'a str> {
    m.get(k).and_then(Value::as_str)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StatusKind {
    Off,
    Wait,
    Connecting,
    Silent,
    Bypassed,
    Blocked,
    On,
}

impl StatusKind {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            StatusKind::Off => "off",
            StatusKind::Wait => "wait",
            StatusKind::Connecting => "connecting",
            StatusKind::Silent => "silent",
            StatusKind::Bypassed => "bypassed",
            StatusKind::Blocked => "blocked",
            StatusKind::On => "on",
        }
    }

    fn glyph(self) -> &'static str {
        match self {
            StatusKind::On => GLYPH_ON,
            StatusKind::Off => GLYPH_OFF,
            StatusKind::Connecting | StatusKind::Wait => GLYPH_WAIT,
            StatusKind::Silent | StatusKind::Bypassed | StatusKind::Blocked => GLYPH_ALERT,
        }
    }

    fn is_alert(self) -> bool {
        matches!(
            self,
            StatusKind::Silent | StatusKind::Bypassed | StatusKind::Blocked
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Status {
    pub kind: StatusKind,
    pub name: Option<String>,
}

impl Status {
    pub(super) fn tunnel_up(&self) -> Option<&str> {
        let up = matches!(
            self.kind,
            StatusKind::On | StatusKind::Connecting | StatusKind::Silent | StatusKind::Bypassed
        );
        if up { self.name.as_deref() } else { None }
    }
}

impl Files {
    pub(super) fn tunnel(&self) -> Option<&Iface> {
        self.net.iter().filter(|i| i.wireguard).find(|i| {
            self.index
                .iter()
                .any(|e| e.get("name").and_then(Value::as_str) == Some(i.name.as_str()))
        })
    }

    fn up_since(&self) -> f64 {
        py::number(self.state.get("up_since"), 0.0)
    }

    pub(super) fn status(&self, now: f64) -> Status {
        let intended = s(&self.state, "profile").filter(|p| !p.is_empty());
        if let Some(t) = self.tunnel() {
            let kind = if s(&self.state, "bypassed") == Some(t.name.as_str()) {
                StatusKind::Bypassed
            } else if t.rx_packets > 0 {
                StatusKind::On
            } else if now - self.up_since() < VERIFY_FOR.as_secs_f64() {
                StatusKind::Connecting
            } else {
                StatusKind::Silent
            };
            return Status {
                kind,
                name: Some(t.name.clone()),
            };
        }
        if let Some(owner) = &self.killswitch {
            return Status {
                kind: StatusKind::Blocked,
                name: Some(intended.map_or_else(|| owner.clone(), String::from)),
            };
        }
        match intended {
            Some(i) => Status {
                kind: StatusKind::Wait,
                name: Some(i.to_string()),
            },
            None => Status {
                kind: StatusKind::Off,
                name: None,
            },
        }
    }

    pub(super) fn silent_edge(&self, now: f64) -> Option<f64> {
        let t = self.tunnel()?;
        if t.rx_packets > 0 || s(&self.state, "bypassed") == Some(t.name.as_str()) {
            return None;
        }
        let at = self.up_since() + VERIFY_FOR.as_secs_f64();
        (at > now).then_some(at)
    }

    fn state_object(&self, key: &str) -> Option<&Map<String, Value>> {
        self.state.get(key).and_then(Value::as_object)
    }

    fn own_server_count(&self) -> usize {
        self.index
            .iter()
            .filter(|e| {
                !py::truthy_opt(e.get("provider"))
                    && !MULLVAD_NAME.is_match(e.get("name").and_then(Value::as_str).unwrap_or(""))
            })
            .count()
    }

    fn place_of(&self, name: &str, own: bool) -> Place {
        if let Some(saved) = self
            .places
            .get(name)
            .and_then(Value::as_array)
            .filter(|a| a.len() == 3)
        {
            return Place {
                cc: str_of(&saved[0]),
                country: str_of(&saved[1]),
                city: str_of(&saved[2]),
            };
        }
        let seen = self
            .state_object("seen")
            .and_then(|m| m.get(name))
            .and_then(Value::as_object);
        let cc = seen
            .and_then(|m| s(m, "cc"))
            .filter(|c| !c.is_empty())
            .map_or_else(
                || if own { String::new() } else { country_of(name) },
                String::from,
            );
        Place {
            country: country_name(&cc).map_or_else(|| cc.clone(), String::from),
            cc,
            city: seen.and_then(|m| s(m, "city")).unwrap_or("").to_string(),
        }
    }

    fn given_title(&self, name: &str) -> Option<String> {
        self.state_object("names")
            .and_then(|m| m.get(name))
            .filter(|v| py::truthy(v))
            .map(str_of)
    }

    fn title_of(&self, name: &str, own: bool, own_count: usize, place: &Place) -> String {
        if let Some(given) = self.given_title(name) {
            return given;
        }
        if own {
            return if own_count == 1 {
                "Home Server".to_string()
            } else {
                name.to_string()
            };
        }
        let city_country = [place.city.as_str(), place.country.as_str()]
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
            .join(", ");
        if city_country.is_empty() {
            name.to_string()
        } else {
            city_country
        }
    }

    pub(super) fn profiles(&self) -> Vec<Profile> {
        let own_count = self.own_server_count();
        let mut out = Vec::new();
        for e in &self.index {
            let Some(name) = e
                .get("name")
                .and_then(Value::as_str)
                .filter(|n| NAME.is_match(n))
            else {
                continue;
            };
            let given = e
                .get("provider")
                .and_then(Value::as_str)
                .filter(|p| !p.is_empty());
            let provider = given.or(MULLVAD_NAME.is_match(name).then_some("Mullvad"));
            let own = provider.is_none();
            let (place, title) = if provider == Some(WARP_PROVIDER) {
                let title = self.given_title(name).unwrap_or_else(|| WARP_TITLE.into());
                (Place::default(), title)
            } else {
                let place = self.place_of(name, own);
                let title = self.title_of(name, own, own_count, &place);
                (place, title)
            };
            out.push(Profile {
                name: name.to_string(),
                provider: provider.unwrap_or("Self-hosted").to_string(),
                own,
                cc: place.cc,
                country: place.country,
                city: place.city,
                title,
                full: py::truthy_opt(e.get("full")),
                endpoints: strings(e.get("endpoints")),
            });
        }
        out
    }

    pub(super) fn target(&self, ps: &[Profile]) -> Option<String> {
        if let Some(loc) = s(&self.state, "location")
            && !resolve(ps, Some(loc)).is_empty()
        {
            return Some(loc.to_string());
        }
        if let Some(last) = s(&self.state, "last")
            && ps.iter().any(|p| p.name == last)
        {
            return Some(format!("server/{last}"));
        }
        let full = ps.iter().find(|p| p.full).or(ps.first())?;
        Some(full.key())
    }

    fn on_unless_turned_off(&self, setting: &str) -> bool {
        self.state.get(setting).is_none_or(py::truthy)
    }

    pub(super) fn auto_on(&self) -> bool {
        self.on_unless_turned_off("auto")
    }

    pub(super) fn lan_on(&self) -> bool {
        self.on_unless_turned_off("lan")
    }

    pub(super) fn auto_choice(&self, ps: &[Profile]) -> &str {
        match s(&self.state, "auto_place") {
            Some(LAST_USED) => LAST_USED,
            Some(chosen) if !resolve(ps, Some(chosen)).is_empty() => chosen,
            _ => MOST_USED,
        }
    }

    pub(super) fn auto_target(&self, ps: &[Profile]) -> Option<String> {
        match self.auto_choice(ps) {
            LAST_USED => self.target(ps),
            MOST_USED => self.most_used(ps),
            chosen => Some(chosen.to_string()),
        }
    }

    fn most_used(&self, ps: &[Profile]) -> Option<String> {
        let target = self.target(ps);
        let used = self.state_object("used");
        let counted = used
            .into_iter()
            .flatten()
            .filter(|(key, _)| !resolve(ps, Some(key)).is_empty())
            .max_by_key(|(key, times)| {
                (
                    times.as_u64().unwrap_or(0),
                    target.as_deref() == Some(key.as_str()),
                )
            });
        match counted {
            Some((key, _)) => Some(key.clone()),
            None => target,
        }
    }
}

pub(super) fn warp_profile(ps: &[Profile]) -> Option<&Profile> {
    ps.iter().find(|p| p.provider == WARP_PROVIDER)
}

#[derive(Default)]
struct Place {
    cc: String,
    country: String,
    city: String,
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

fn str_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Profile {
    pub name: String,
    pub provider: String,
    pub own: bool,
    pub cc: String,
    pub country: String,
    pub city: String,
    pub title: String,
    pub full: bool,
    pub endpoints: Vec<String>,
}

impl Profile {
    pub(super) fn key(&self) -> String {
        format!("server/{}", self.name)
    }

    fn provider_note(&self) -> Option<&str> {
        (!self.own && !self.title.starts_with(&self.provider)).then_some(self.provider.as_str())
    }
}

fn country_of(name: &str) -> String {
    if !name.chars().any(|c| c.is_ascii_digit()) {
        return String::new();
    }
    let mut words: Vec<String> = name
        .split(|c: char| !c.is_ascii_alphabetic())
        .filter(|w| !w.is_empty())
        .map(str::to_ascii_uppercase)
        .collect();
    if words
        .first()
        .is_some_and(|w| ["WG", "PROTON", "PVPN", "MULLVAD", "VPN"].contains(&w.as_str()))
    {
        words.remove(0);
    }
    let mut cc = words.into_iter().next().unwrap_or_default();
    if cc == "UK" {
        cc = "GB".into();
    }
    if country_name(&cc).is_some() {
        cc
    } else {
        String::new()
    }
}

fn flag(cc: &str) -> String {
    let chars: Vec<char> = cc.chars().collect();
    if chars.len() != 2 {
        return String::new();
    }
    chars
        .iter()
        .filter_map(|c| char::from_u32(REGIONAL_INDICATOR_A + u32::from(*c) - u32::from('A')))
        .collect()
}

pub(super) fn resolve(ps: &[Profile], key: Option<&str>) -> Vec<String> {
    let Some(key) = key.filter(|k| !k.is_empty()) else {
        return Vec::new();
    };
    let parts: Vec<&str> = key.split('/').collect();
    if parts[0] == "server" {
        return ps
            .iter()
            .filter(|p| parts.len() > 1 && p.name == parts[1])
            .map(|p| p.name.clone())
            .collect();
    }
    if parts.len() < 2 {
        return Vec::new();
    }
    ps.iter()
        .filter(|p| {
            p.provider == parts[0] && p.cc == parts[1] && (parts.len() < 3 || p.city == parts[2])
        })
        .map(|p| p.name.clone())
        .collect()
}

pub(super) fn key_title(ps: &[Profile], key: Option<&str>) -> Option<String> {
    let Some(key) = key.filter(|k| !k.is_empty()) else {
        return Some(String::new());
    };
    let parts: Vec<&str> = key.split('/').collect();
    if parts[0] == "server" {
        let p = if parts.len() > 1 {
            ps.iter().find(|p| p.name == parts[1])
        } else {
            None
        };
        return Some(p.map_or_else(|| parts[parts.len() - 1].to_string(), |p| p.title.clone()));
    }
    let cc = *parts.get(1)?;
    let country = match ps.iter().find(|p| p.provider == parts[0] && p.cc == cc) {
        Some(p) => p.country.clone(),
        None => country_name(cc).unwrap_or(cc).to_string(),
    };
    Some(if parts.len() > 2 {
        format!("{}, {country}", parts[2])
    } else {
        country
    })
}

pub(super) fn describe(ps: &[Profile], name: Option<&str>) -> String {
    match name
        .filter(|n| !n.is_empty())
        .and_then(|n| ps.iter().find(|p| p.name == n))
    {
        Some(p) => match p.provider_note() {
            Some(provider) => format!("{} ({provider})", p.title),
            None => p.title.clone(),
        },
        None => name.unwrap_or("").to_string(),
    }
}

#[derive(Clone, Debug)]
pub(super) struct City {
    pub key: String,
    pub name: String,
    pub servers: Vec<String>,
}

#[derive(Clone, Debug)]
pub(super) struct Country {
    pub key: String,
    pub cc: String,
    pub name: String,
    pub servers: Vec<String>,
    pub cities: Vec<City>,
}

#[derive(Clone, Debug)]
pub(super) struct Group {
    pub provider: String,
    pub countries: Vec<Country>,
    pub servers: Vec<Profile>,
}

fn provider_rank(provider: &str) -> f64 {
    PROVIDER_ORDER
        .iter()
        .position(|x| *x == provider)
        .map_or(1.5, |i| i as f64)
}

fn country_entry<'g>(countries: &'g mut Vec<Country>, p: &Profile) -> &'g mut Country {
    if let Some(i) = countries.iter().position(|c| c.cc == p.cc) {
        return &mut countries[i];
    }
    countries.push(Country {
        key: format!("{}/{}", p.provider, p.cc),
        cc: p.cc.clone(),
        name: if p.country.is_empty() {
            p.cc.clone()
        } else {
            p.country.clone()
        },
        servers: Vec::new(),
        cities: Vec::new(),
    });
    countries.last_mut().expect("a country was just pushed")
}

fn add_to_city(country: &mut Country, p: &Profile) {
    if let Some(city) = country.cities.iter_mut().find(|c| c.name == p.city) {
        city.servers.push(p.name.clone());
        return;
    }
    country.cities.push(City {
        key: format!("{}/{}", country.key, p.city),
        name: p.city.clone(),
        servers: vec![p.name.clone()],
    });
}

pub(super) fn locations(ps: &[Profile]) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for p in ps {
        let gi = groups
            .iter()
            .position(|g| g.provider == p.provider)
            .unwrap_or_else(|| {
                groups.push(Group {
                    provider: p.provider.clone(),
                    countries: Vec::new(),
                    servers: Vec::new(),
                });
                groups.len() - 1
            });
        let group = &mut groups[gi];
        if p.own || p.cc.is_empty() {
            group.servers.push(p.clone());
            continue;
        }
        let country = country_entry(&mut group.countries, p);
        country.servers.push(p.name.clone());
        if !p.city.is_empty() {
            add_to_city(country, p);
        }
    }
    groups.sort_by(|a, b| {
        provider_rank(&a.provider)
            .total_cmp(&provider_rank(&b.provider))
            .then_with(|| a.provider.cmp(&b.provider))
    });
    for group in &mut groups {
        for country in &mut group.countries {
            country.cities.sort_by(|a, b| a.name.cmp(&b.name));
        }
        group.countries.sort_by(|a, b| a.name.cmp(&b.name));
        group.servers.sort_by(|a, b| a.title.cmp(&b.title));
    }
    groups
}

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

pub(super) fn bar(f: &Files, ps: &[Profile], st: &Status) -> Value {
    let class = match st.kind {
        StatusKind::Connecting => "wait",
        StatusKind::Silent | StatusKind::Bypassed => "blocked",
        kind => kind.as_str(),
    };
    json!({"text": st.kind.glyph(), "class": class, "alt": st.kind.as_str(), "tooltip": bar_tooltip(f, ps, st)})
}

pub(super) fn cli(ps: &[Profile], st: &Status) -> String {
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

pub(super) fn exit_is_fresh(exit: &Map<String, Value>, now: f64) -> bool {
    now - py::number(exit.get("at"), 0.0) < EXIT_FRESH.as_secs_f64()
}

pub(super) fn cached_exit<'a>(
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

fn country_glyph(cc: &str) -> String {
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

pub(super) fn panel(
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

fn auto_footer(on: bool, title: &str) -> String {
    match (on, title) {
        (false, _) => "When on, the VPN connects by itself on Wi-Fi you haven't trusted, and turns off again on Wi-Fi you have.".into(),
        (true, "") => "Add a server first: Auto-Connect has nothing to connect to yet.".into(),
        (true, title) => format!("On Wi-Fi you haven't trusted, the VPN turns on and connects to {title}. It turns off again when you join a trusted network."),
    }
}

pub(super) fn auto_connect(f: &Files, ps: &[Profile]) -> Map<String, Value> {
    let title_of = |key: Option<String>| {
        key.and_then(|k| key_title(ps, Some(&k)))
            .unwrap_or_default()
    };
    let on = f.auto_on();
    let title = title_of(f.auto_target(ps));
    let choices = if ps.is_empty() {
        json!([])
    } else {
        json!([
            {"id": MOST_USED, "title": "Most Used", "value": title_of(f.most_used(ps))},
            {"id": LAST_USED, "title": "Last Used", "value": title_of(f.target(ps))},
        ])
    };
    let fields = [
        ("auto_row", json!(if on { title.as_str() } else { "Off" })),
        ("auto_choice", json!(f.auto_choice(ps))),
        ("auto_footer", json!(auto_footer(on, &title))),
        ("auto_title", json!(title)),
        ("auto_choices", choices),
    ];
    fields
        .into_iter()
        .map(|(name, value)| (name.to_string(), value))
        .collect()
}

pub(super) fn warp(ps: &[Profile], st: &Status) -> Value {
    let Some(warp) = warp_profile(ps) else {
        return json!({"place": WARP_OFFER, "action": "Add and Connect"});
    };
    let on_warp = st.kind != StatusKind::Off && st.name.as_deref() == Some(warp.name.as_str());
    json!({"place": warp.key(), "action": if on_warp { "" } else { "Connect" }})
}

fn server_place_row(p: &Profile, here: Option<&str>) -> Value {
    let key = p.key();
    let warp = p.provider == WARP_PROVIDER;
    json!({"id": key, "kind": "server", "parent": null, "provider": p.provider, "title": p.title,
        "glyph": if p.own { GLYPH_HOME } else { GLYPH_EARTH }, "search": p.title.to_lowercase(), "cities": 0,
        "here": here == Some(key.as_str()), "pending": false,
        "value": if warp { WARP_VALUE } else { "" }, "about": if warp { WARP_PAGE } else { "" },
        "offer": false})
}

fn warp_offer_row(here: Option<&str>) -> Value {
    json!({"id": WARP_OFFER, "kind": "server", "parent": null, "provider": WARP_PROVIDER, "title": WARP_TITLE,
        "glyph": GLYPH_EARTH, "search": WARP_TITLE.to_lowercase(), "cities": 0,
        "here": here == Some(WARP_OFFER), "pending": false,
        "value": WARP_VALUE, "about": WARP_PAGE, "offer": true})
}

pub(super) fn place_rows(ps: &[Profile], groups: &[Group], here: Option<&str>) -> Vec<Value> {
    let mut rows = Vec::new();
    for g in groups {
        for c in &g.countries {
            let lead = country_glyph(&c.cc);
            rows.push(json!({"id": c.key, "kind": "country", "parent": null, "provider": g.provider, "title": c.name, "cc": c.cc,
                "glyph": lead, "search": c.name.to_lowercase(), "cities": c.cities.len(), "here": here == Some(c.key.as_str()), "pending": false,
                "value": "", "about": "", "offer": false}));
            for city in &c.cities {
                rows.push(json!({"id": city.key, "kind": "city", "parent": c.key, "provider": g.provider, "title": city.name, "glyph": "",
                    "search": city.name.to_lowercase(), "cities": 0, "here": here == Some(city.key.as_str()), "pending": false,
                    "value": "", "about": "", "offer": false}));
            }
        }
        rows.extend(g.servers.iter().map(|p| server_place_row(p, here)));
    }
    if warp_profile(ps).is_none() {
        rows.push(warp_offer_row(here));
    }
    rows
}

fn provider_row(g: &Group) -> Value {
    let mut names: Vec<String> = g
        .countries
        .iter()
        .flat_map(|c| c.servers.iter().cloned())
        .collect();
    let countries = g.countries.len();
    let sub = format!(
        "{} servers in {countries} countr{}",
        names.len(),
        if countries == 1 { "y" } else { "ies" }
    );
    names.extend(g.servers.iter().map(|p| p.name.clone()));
    json!({"id": format!("provider/{}", g.provider), "title": g.provider, "sub": sub, "glyph": GLYPH_EARTH, "names": names})
}

fn lone_server_row(p: &Profile) -> Value {
    let mut parts = vec![p.provider.clone()];
    parts.extend(p.endpoints.iter().take(1).map(|e| endpoint_host(e)));
    json!({"id": p.key(), "title": p.title, "sub": parts.join(" · "),
        "glyph": if p.own { GLYPH_HOME } else { GLYPH_EARTH }, "names": [p.name]})
}

pub(super) fn server_rows(groups: &[Group]) -> Vec<Value> {
    let mut rows = Vec::new();
    for g in groups {
        if g.countries.is_empty() {
            rows.extend(g.servers.iter().map(lone_server_row));
        } else {
            rows.push(provider_row(g));
        }
    }
    rows
}

fn endpoint_host(e: &str) -> String {
    let host = e.rsplit_once(':').map_or(e, |(h, _)| h);
    host.trim_matches(|c| c == '[' || c == ']').to_string()
}

pub(super) fn trusted(f: &Files) -> Vec<String> {
    strings(f.state.get("trusted"))
}
