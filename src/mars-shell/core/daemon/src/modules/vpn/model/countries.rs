use std::sync::LazyLock;

use regex::Regex;

const REGIONAL_INDICATOR_A: u32 = 0x1f1e6;

pub(super) static NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_=+.-]{1,15}$").expect("a valid pattern"));
pub(super) static MULLVAD_NAME: LazyLock<Regex> =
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

pub(in crate::modules::vpn) fn country_name(cc: &str) -> Option<&'static str> {
    COUNTRIES.iter().find(|(c, _)| *c == cc).map(|(_, n)| *n)
}

pub(in crate::modules::vpn) fn country_code(name: &str) -> Option<&'static str> {
    COUNTRIES.iter().find(|(_, n)| *n == name).map(|(c, _)| *c)
}

pub(in crate::modules::vpn) fn is_mullvad_name(name: &str) -> bool {
    MULLVAD_NAME.is_match(name)
}

pub(super) fn country_of(name: &str) -> String {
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

pub(super) fn flag(cc: &str) -> String {
    let chars: Vec<char> = cc.chars().collect();
    if chars.len() != 2 {
        return String::new();
    }
    chars
        .iter()
        .filter_map(|c| char::from_u32(REGIONAL_INDICATOR_A + u32::from(*c) - u32::from('A')))
        .collect()
}
