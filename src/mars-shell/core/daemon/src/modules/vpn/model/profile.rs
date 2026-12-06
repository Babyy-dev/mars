use serde_json::Value;

use crate::util::py;

use super::cloudflare::{WARP_PROVIDER, WARP_TITLE};
use super::countries::{MULLVAD_NAME, NAME, country_name, country_of};
use super::files::{Files, s, str_of, strings};

#[derive(Default)]
struct Place {
    cc: String,
    country: String,
    city: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::modules::vpn) struct Profile {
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
    pub(in crate::modules::vpn) fn key(&self) -> String {
        format!("server/{}", self.name)
    }

    pub(super) fn provider_note(&self) -> Option<&str> {
        (!self.own && !self.title.starts_with(&self.provider)).then_some(self.provider.as_str())
    }
}

impl Files {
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

    pub(in crate::modules::vpn) fn profiles(&self) -> Vec<Profile> {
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
}

pub(in crate::modules::vpn) fn resolve(ps: &[Profile], key: Option<&str>) -> Vec<String> {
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

pub(in crate::modules::vpn) fn key_title(ps: &[Profile], key: Option<&str>) -> Option<String> {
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

pub(in crate::modules::vpn) fn describe(ps: &[Profile], name: Option<&str>) -> String {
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
