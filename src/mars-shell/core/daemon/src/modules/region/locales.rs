use std::fs;
use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};
use thiserror::Error;
use zbus::Connection;

use crate::util::bus_call::{self, Call, CallError, Target};
use crate::util::root_socket::{self, RootFailure};

const SUPPORTED: &str = "/usr/share/i18n/SUPPORTED";
const LOCALE_SOURCES: &str = "/usr/share/i18n/locales";
const LOCALE_CONF: &str = "/etc/locale.conf";
const CHARSET: &str = "UTF-8";
const LANGUAGE_KEY: &str = "LANG";
const FORMAT_KEYS: [&str; 5] = [
    "LC_TIME",
    "LC_NUMERIC",
    "LC_MONETARY",
    "LC_PAPER",
    "LC_MEASUREMENT",
];
const FORMATS_KEY: &str = FORMAT_KEYS[0];
pub(super) const ROOT_SOCKET: &str = "/run/mars/locale.sock";
const MADE_WITHIN: Duration = Duration::from_secs(90);
const LOCALED: Target<'static> = Target {
    service: "org.freedesktop.locale1",
    path: "/org/freedesktop/locale1",
    interface: "org.freedesktop.locale1",
};
const MAY_ASK_PASSWORD: bool = true;
const PASSWORD_ANSWERED_WITHIN: Duration = Duration::from_mins(2);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Named {
    pub id: String,
    pub name: String,
}

impl Named {
    fn of(id: String) -> Named {
        let name = readable_name(&id);
        Named { id, name }
    }

    fn unnamed(id: String) -> Named {
        Named {
            id,
            name: String::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct SystemLocale {
    pub language: Named,
    pub formats: Named,
}

impl SystemLocale {
    #[must_use]
    pub(super) fn named(self) -> SystemLocale {
        SystemLocale {
            language: Named::of(self.language.id),
            formats: Named::of(self.formats.id),
        }
    }
}

pub(super) struct WantedLocale {
    pub language: String,
    pub formats: String,
}

impl WantedLocale {
    #[must_use]
    pub(super) fn chosen(
        current: &SystemLocale,
        language: Option<String>,
        formats: Option<String>,
    ) -> Option<WantedLocale> {
        let language = match (language, &formats) {
            (Some(language), _) => language,
            (None, Some(formats)) if current.language.id.is_empty() => formats.clone(),
            (None, Some(_)) => current.language.id.clone(),
            (None, None) => return None,
        };
        let current_formats = (!current.formats.id.is_empty()).then(|| current.formats.id.clone());
        let formats = formats
            .or(current_formats)
            .unwrap_or_else(|| language.clone());
        Some(WantedLocale { language, formats })
    }

    fn assignments(&self) -> Vec<String> {
        let mut chosen = vec![format!("{LANGUAGE_KEY}={}", self.language)];
        if self.formats != self.language {
            chosen.extend(
                FORMAT_KEYS
                    .iter()
                    .map(|key| format!("{key}={}", self.formats)),
            );
        }
        chosen
    }
}

#[derive(Debug, Error)]
pub(super) enum LocaleFailure {
    #[error("{0} isn't a UTF-8 locale this system lists")]
    NotListed(String),
    #[error("the locale helper: {0}")]
    Root(#[from] RootFailure),
}

fn quoted_value(line: &str, key: &str) -> Option<String> {
    let (first, rest) = line.trim().split_once(char::is_whitespace)?;
    (first == key).then(|| rest.trim().trim_matches('"').to_string())
}

#[must_use]
pub(super) fn system_locale_ids() -> SystemLocale {
    let text = fs::read_to_string(LOCALE_CONF).unwrap_or_default();
    let value_of = |key: &str| {
        text.lines().find_map(|line| {
            let (name, value) = line.trim().split_once('=')?;
            (name == key).then(|| value.trim().trim_matches('"').to_string())
        })
    };
    let language = value_of(LANGUAGE_KEY).unwrap_or_default();
    let formats = value_of(FORMATS_KEY).unwrap_or_else(|| language.clone());
    SystemLocale {
        language: Named::unnamed(language),
        formats: Named::unnamed(formats),
    }
}

#[must_use]
pub(super) fn system_locale() -> SystemLocale {
    system_locale_ids().named()
}

fn supported() -> Vec<String> {
    let listed = fs::read_to_string(SUPPORTED).unwrap_or_default();
    listed
        .lines()
        .filter_map(|line| {
            let (name, charset) = line.trim().split_once(' ')?;
            (charset == CHARSET).then(|| name.to_string())
        })
        .collect()
}

fn source_file(id: &str) -> String {
    let (base, modifier) = id.split_once('@').unwrap_or((id, ""));
    let (territory_part, _) = base.split_once('.').unwrap_or((base, ""));
    if modifier.is_empty() {
        territory_part.to_string()
    } else {
        format!("{territory_part}@{modifier}")
    }
}

fn capitalised(word: &str) -> String {
    let mut letters = word.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

#[must_use]
fn readable_name(id: &str) -> String {
    let source = Path::new(LOCALE_SOURCES).join(source_file(id));
    let Ok(text) = fs::read_to_string(source) else {
        return id.to_string();
    };
    let field = |key: &str| text.lines().find_map(|line| quoted_value(line, key));
    let Some(language) = field("language") else {
        return id.to_string();
    };
    let territory = field("territory").unwrap_or_default();
    let modifier = id
        .split_once('@')
        .map(|(_, modifier)| capitalised(modifier));
    let details: Vec<String> = [Some(territory), modifier]
        .into_iter()
        .flatten()
        .filter(|detail| !detail.is_empty())
        .collect();
    if details.is_empty() {
        language
    } else {
        format!("{language} ({})", details.join(", "))
    }
}

#[must_use]
pub(super) fn catalog() -> Vec<Value> {
    let mut locales: Vec<Named> = supported().into_iter().map(Named::of).collect();
    locales.sort_by(|one, other| one.name.cmp(&other.name));
    locales
        .into_iter()
        .map(|locale| {
            let search = format!("{} {}", locale.name, locale.id).to_lowercase();
            json!({"id": locale.id, "name": locale.name, "search": search})
        })
        .collect()
}

pub(super) fn made_by_root(socket: &Path, wanted: &WantedLocale) -> Result<(), LocaleFailure> {
    let listed = supported();
    for id in [&wanted.language, &wanted.formats] {
        if !listed.contains(id) {
            return Err(LocaleFailure::NotListed(id.clone()));
        }
    }
    let request = format!("{} {}", wanted.language, wanted.formats);
    Ok(root_socket::asked(socket, &request, MADE_WITHIN)?)
}

pub(super) async fn set_through_localed(
    connection: &Connection,
    wanted: &WantedLocale,
) -> Result<(), CallError> {
    let body = (wanted.assignments(), MAY_ASK_PASSWORD);
    let call = Call::may_ask_password("SetLocale", PASSWORD_ANSWERED_WITHIN);
    bus_call::answered(connection, &LOCALED, &call, &body).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locale_is_read_from_its_source_without_the_character_set() {
        assert_eq!(source_file("en_US.UTF-8"), "en_US");
        assert_eq!(source_file("agr_PE"), "agr_PE");
        assert_eq!(source_file("ca_ES.UTF-8@valencia"), "ca_ES@valencia");
        assert_eq!(source_file("sr_RS@latin"), "sr_RS@latin");
    }

    #[test]
    fn formats_are_set_only_when_they_differ_from_the_language() {
        let same = WantedLocale {
            language: "en_US.UTF-8".into(),
            formats: "en_US.UTF-8".into(),
        };
        assert_eq!(same.assignments(), ["LANG=en_US.UTF-8"]);
        let apart = WantedLocale {
            language: "en_US.UTF-8".into(),
            formats: "de_DE.UTF-8".into(),
        };
        assert_eq!(apart.assignments().len(), 6);
        assert_eq!(apart.assignments()[1], "LC_TIME=de_DE.UTF-8");
    }

    #[test]
    fn formats_chosen_without_a_language_become_the_language_too() {
        let unset = SystemLocale::default();
        let wanted = WantedLocale::chosen(&unset, None, Some("de_DE.UTF-8".into())).unwrap();
        assert_eq!(wanted.language, "de_DE.UTF-8");
        assert_eq!(wanted.formats, "de_DE.UTF-8");
        let set = SystemLocale {
            language: Named::unnamed("en_US.UTF-8".into()),
            formats: Named::unnamed("en_US.UTF-8".into()),
        };
        let wanted = WantedLocale::chosen(&set, None, Some("de_DE.UTF-8".into())).unwrap();
        assert_eq!(wanted.language, "en_US.UTF-8");
        assert_eq!(wanted.formats, "de_DE.UTF-8");
        let wanted = WantedLocale::chosen(&unset, Some("fr_FR.UTF-8".into()), None).unwrap();
        assert_eq!(wanted.formats, "fr_FR.UTF-8");
        assert!(WantedLocale::chosen(&set, None, None).is_none());
    }

    #[test]
    fn identification_values_lose_their_quotes() {
        assert_eq!(
            quoted_value("language   \"English\"", "language").as_deref(),
            Some("English")
        );
        assert_eq!(
            quoted_value("territory\t\"India\"", "territory").as_deref(),
            Some("India")
        );
        assert_eq!(quoted_value("language_x \"No\"", "language"), None);
    }
}
