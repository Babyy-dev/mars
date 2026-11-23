use super::commands::Read;
use super::opening::type_of;
use crate::mailbox::CmdError;
use crate::util::file_uri;

const SCHEME_HANDLER: &str = "x-scheme-handler/";
const SCHEME_END: char = ':';
const SCHEME_MARKS: [char; 3] = ['+', '-', '.'];

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct AppOpening {
    pub app: String,
    pub argument: String,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Opened {
    File(String),
    Link { scheme: String, uri: String },
    Unknown,
}

impl Opened {
    #[must_use]
    pub(super) fn of(uri: &str) -> Opened {
        if uri.starts_with('/') {
            return Opened::File(uri.to_string());
        }
        if let Some(path) = file_uri::uri_path(uri) {
            return Opened::File(path);
        }
        match scheme_of(uri) {
            Some(scheme) => Opened::Link {
                scheme: scheme.to_ascii_lowercase(),
                uri: uri.to_string(),
            },
            None => Opened::Unknown,
        }
    }
}

fn scheme_of(uri: &str) -> Option<&str> {
    let (scheme, _) = uri.split_once(SCHEME_END)?;
    let mut characters = scheme.chars();
    let starts_with_letter = characters.next()?.is_ascii_alphabetic();
    let rest_allowed = characters.all(|c| c.is_ascii_alphanumeric() || SCHEME_MARKS.contains(&c));
    (starts_with_letter && rest_allowed).then_some(scheme)
}

pub(super) fn default_opening(read: &Read, uri: &str) -> Result<Option<AppOpening>, CmdError> {
    let (mime, argument) = match Opened::of(uri) {
        Opened::File(path) => (type_of(&read.types, &path)?.to_string(), path),
        Opened::Link { scheme, uri } => (format!("{SCHEME_HANDLER}{scheme}"), uri),
        Opened::Unknown => return Ok(None),
    };
    let (_, choices) = read.opening_choices(&mime);
    Ok(choices.default.map(|app| AppOpening { app, argument }))
}
