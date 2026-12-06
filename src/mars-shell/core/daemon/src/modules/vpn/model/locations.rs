use serde_json::{Value, json};

use super::cloudflare::{WARP_PAGE, WARP_PROVIDER, WARP_VALUE, warp_offer_row, warp_profile};
use super::glyphs::{GLYPH_EARTH, GLYPH_HOME};
use super::profile::Profile;
use super::view::country_glyph;

const PROVIDER_ORDER: [&str; 4] = ["Mullvad", "Proton", "Self-hosted", WARP_PROVIDER];

#[derive(Clone, Debug)]
pub(in crate::modules::vpn) struct City {
    pub key: String,
    pub name: String,
    pub servers: Vec<String>,
}

#[derive(Clone, Debug)]
pub(in crate::modules::vpn) struct Country {
    pub key: String,
    pub cc: String,
    pub name: String,
    pub servers: Vec<String>,
    pub cities: Vec<City>,
}

#[derive(Clone, Debug)]
pub(in crate::modules::vpn) struct Group {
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

pub(in crate::modules::vpn) fn locations(ps: &[Profile]) -> Vec<Group> {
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

pub(in crate::modules::vpn) fn place_rows(
    ps: &[Profile],
    groups: &[Group],
    here: Option<&str>,
) -> Vec<Value> {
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

fn server_place_row(p: &Profile, here: Option<&str>) -> Value {
    let key = p.key();
    let warp = p.provider == WARP_PROVIDER;
    json!({"id": key, "kind": "server", "parent": null, "provider": p.provider, "title": p.title,
        "glyph": if p.own { GLYPH_HOME } else { GLYPH_EARTH }, "search": p.title.to_lowercase(), "cities": 0,
        "here": here == Some(key.as_str()), "pending": false,
        "value": if warp { WARP_VALUE } else { "" }, "about": if warp { WARP_PAGE } else { "" },
        "offer": false})
}

fn provider_row(g: &Group) -> Value {
    let mut names: Vec<&str> = g
        .countries
        .iter()
        .flat_map(|c| c.servers.iter().map(String::as_str))
        .collect();
    let countries = g.countries.len();
    let sub = format!(
        "{} servers in {countries} countr{}",
        names.len(),
        if countries == 1 { "y" } else { "ies" }
    );
    names.extend(g.servers.iter().map(|p| p.name.as_str()));
    json!({"id": format!("provider/{}", g.provider), "title": g.provider, "sub": sub, "glyph": GLYPH_EARTH, "names": names})
}

fn lone_server_row(p: &Profile) -> Value {
    let mut parts = vec![p.provider.clone()];
    parts.extend(p.endpoints.iter().take(1).map(|e| endpoint_host(e)));
    json!({"id": p.key(), "title": p.title, "sub": parts.join(" · "),
        "glyph": if p.own { GLYPH_HOME } else { GLYPH_EARTH }, "names": [p.name]})
}

pub(in crate::modules::vpn) fn server_rows(groups: &[Group]) -> Vec<Value> {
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
