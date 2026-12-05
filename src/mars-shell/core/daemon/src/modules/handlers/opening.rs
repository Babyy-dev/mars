use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use serde_json::{Value, json};

use super::commands::Read;
use crate::args;
use crate::mailbox::CmdError;
use crate::modules::files::mime;
use crate::modules::files::mime::MimeDb;

const PHONE_SCHEME: &str = "phone://";
pub(super) const NO_APP: &str = "no_app";

#[derive(Debug, PartialEq)]
pub(super) struct Launch {
    pub app: String,
    pub paths: Vec<String>,
}

#[derive(Debug)]
pub(super) struct OpenRequest {
    pub paths: Vec<String>,
    pub app: Option<String>,
    pub remember: bool,
}

impl OpenRequest {
    pub(super) fn parse(request: &Value) -> Result<OpenRequest, CmdError> {
        let wrong = || CmdError::bad_request("paths: a list of absolute paths".into());
        let listed = request
            .get("paths")
            .and_then(Value::as_array)
            .filter(|listed| !listed.is_empty())
            .ok_or_else(wrong)?;
        let mut paths = Vec::new();
        for path in listed {
            let path = path.as_str().ok_or_else(wrong)?;
            if path.starts_with(PHONE_SCHEME) {
                return Err(CmdError::bad_request(format!(
                    "{path}: phone files open once fetched"
                )));
            }
            if !path.starts_with('/') {
                return Err(wrong());
            }
            paths.push(path.to_string());
        }
        let app = args::optional_text(request, "app")?.map(String::from);
        let remember = match request.get("remember") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(remember)) => *remember,
            Some(_) => return Err(CmdError::bad_request("remember: true or false".into())),
        };
        if remember && app.is_none() {
            return Err(CmdError::bad_request("remember: only with app".into()));
        }
        Ok(OpenRequest {
            paths,
            app,
            remember,
        })
    }
}

pub(super) fn launches(read: &Read, request: OpenRequest) -> Result<Vec<Launch>, CmdError> {
    let mut typed = Vec::new();
    for path in request.paths {
        let mime = type_of(&read.types, &path)?.to_string();
        typed.push((path, mime));
    }
    if let Some(app) = request.app {
        read.app_opening_files(&app)?;
        if request.remember {
            let mut mimes: Vec<String> = Vec::new();
            for (_, mime) in &typed {
                let mime = read.types.canonical(mime).to_string();
                if !mimes.contains(&mime) {
                    mimes.push(mime);
                }
            }
            read.remember(&app, &mimes)?;
        }
        let paths = typed.into_iter().map(|(path, _)| path).collect();
        return Ok(vec![Launch { app, paths }]);
    }
    by_default_app(read, typed)
}

fn by_default_app(read: &Read, typed: Vec<(String, String)>) -> Result<Vec<Launch>, CmdError> {
    let mut defaults: HashMap<String, (String, Option<String>)> = HashMap::new();
    let mut launches: Vec<Launch> = Vec::new();
    let mut without_app: Vec<String> = Vec::new();
    for (path, mime) in typed {
        let (opened_as, default) = defaults
            .entry(mime)
            .or_insert_with_key(|mime| {
                let (opened_as, choices) = read.opening_choices(mime);
                (opened_as, choices.default)
            })
            .clone();
        let Some(app) = default else {
            if !without_app.contains(&opened_as) {
                without_app.push(opened_as);
            }
            continue;
        };
        match launches.iter_mut().find(|launch| launch.app == app) {
            Some(launch) => launch.paths.push(path),
            None => launches.push(Launch {
                app,
                paths: vec![path],
            }),
        }
    }
    if !without_app.is_empty() {
        let message = format!("no app opens {}", without_app.join(", "));
        return Err(CmdError::new(NO_APP, message).with_detail(json!({"mimes": without_app})));
    }
    Ok(launches)
}

pub(super) fn type_of<'db>(types: &'db MimeDb, path: &str) -> Result<&'db str, CmdError> {
    let metadata = fs::metadata(path).map_err(|error| match error.kind() {
        ErrorKind::NotFound => CmdError::not_found(format!("{path}: not found")),
        _ => CmdError::new("failed", format!("{path}: {error}")),
    })?;
    if metadata.is_dir() {
        return Ok(mime::FOLDER);
    }
    let name = Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy())
        .unwrap_or_default();
    Ok(types.by_name(&name))
}
