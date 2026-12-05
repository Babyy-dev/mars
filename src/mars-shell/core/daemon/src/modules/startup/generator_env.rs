use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::util::shell_words::shell_argv;
use crate::util::xdg;

const MANAGER_PID: &str = "MANAGERPID";
const DEFAULT_PATH_QUERY: &str = "search-binaries-default";
const ENVIRONMENT_GENERATOR_FOLDERS: [&str; 4] = [
    "/run/systemd/user-environment-generators",
    "/etc/systemd/user-environment-generators",
    "/usr/local/lib/systemd/user-environment-generators",
    "/usr/lib/systemd/user-environment-generators",
];
const NOT_PASSED_ON: [&str; 7] = [
    "XDG_SESSION_ID",
    "XDG_SESSION_CLASS",
    "XDG_SESSION_TYPE",
    "XDG_SESSION_DESKTOP",
    "XDG_SESSION_EXTRA_DEVICE_ACCESS",
    "XDG_SEAT",
    "XDG_VTNR",
];
const PATH: &str = "PATH";
const HOME: &str = "HOME";
const CONFIG_HOME: &str = "XDG_CONFIG_HOME";
const CONFIG_DIRS: &str = "XDG_CONFIG_DIRS";
const CONFIG_UNDER_HOME: &str = ".config";
const DEFAULT_CONFIG_DIRS: &str = "/etc/xdg";
const MASKED: &str = "/dev/null";

type Environment = BTreeMap<String, String>;

#[derive(Debug)]
pub(super) struct GeneratorEnv {
    pub path: Vec<PathBuf>,
    pub config_home: PathBuf,
    pub config_dirs: Vec<PathBuf>,
}

pub(super) fn generator_env() -> io::Result<GeneratorEnv> {
    let mut environment = manager_environment();
    for name in NOT_PASSED_ON {
        environment.remove(name);
    }
    environment.insert(PATH.into(), default_user_path()?);
    for generator in environment_generators() {
        let set = set_by(&generator, &environment);
        environment.extend(set);
    }
    Ok(GeneratorEnv::of(&environment))
}

impl GeneratorEnv {
    #[must_use]
    fn of(environment: &Environment) -> GeneratorEnv {
        let home = environment.get(HOME).map_or_else(xdg::home, PathBuf::from);
        let config_home = environment
            .get(CONFIG_HOME)
            .filter(|dir| Path::new(dir).is_absolute())
            .map_or_else(|| home.join(CONFIG_UNDER_HOME), PathBuf::from);
        let config_dirs = environment
            .get(CONFIG_DIRS)
            .map_or(DEFAULT_CONFIG_DIRS, String::as_str)
            .split(':')
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from)
            .collect();
        GeneratorEnv {
            path: environment
                .get(PATH)
                .map_or_else(Vec::new, |path| env::split_paths(path).collect()),
            config_home,
            config_dirs,
        }
    }
}

fn manager_environment() -> Environment {
    let from_manager = env::var(MANAGER_PID)
        .ok()
        .and_then(|pid| fs::read(format!("/proc/{pid}/environ")).ok());
    let Some(block) = from_manager else {
        return env::vars_os()
            .map(|(name, value)| {
                (
                    name.to_string_lossy().into_owned(),
                    value.to_string_lossy().into_owned(),
                )
            })
            .collect();
    };
    block
        .split(|byte| *byte == 0)
        .filter_map(|item| {
            let item = String::from_utf8_lossy(item);
            let (name, value) = item.split_once('=')?;
            Some((name.to_string(), value.to_string()))
        })
        .collect()
}

fn default_user_path() -> io::Result<String> {
    let output = Command::new("systemd-path")
        .arg(DEFAULT_PATH_QUERY)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|error| io::Error::new(error.kind(), format!("systemd-path: {error}")))?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "systemd-path {DEFAULT_PATH_QUERY}: {}",
            output.status
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn environment_generators() -> Vec<PathBuf> {
    let mut by_name: BTreeMap<String, PathBuf> = BTreeMap::new();
    for folder in ENVIRONMENT_GENERATOR_FOLDERS {
        let Ok(listing) = fs::read_dir(folder) else {
            continue;
        };
        for item in listing.flatten() {
            if let Ok(name) = item.file_name().into_string() {
                by_name.entry(name).or_insert_with(|| item.path());
            }
        }
    }
    by_name
        .into_values()
        .filter(|generator| {
            fs::canonicalize(generator).is_ok_and(|target| target != Path::new(MASKED))
        })
        .collect()
}

fn set_by(generator: &Path, environment: &Environment) -> Vec<(String, String)> {
    let Ok(output) = Command::new(generator)
        .env_clear()
        .envs(environment)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(assignment)
        .collect()
}

#[must_use]
pub(super) fn assignment(line: &str) -> Option<(String, String)> {
    let line = line.trim();
    if line.starts_with('#') {
        return None;
    }
    let (name, value) = line.split_once('=')?;
    let name = name.trim();
    let valid_name = !name.starts_with(|c: char| c.is_ascii_digit())
        && !name.is_empty()
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !valid_name {
        return None;
    }
    let value = value.trim();
    let value = match shell_argv(value).as_deref() {
        Some([word]) => word.clone(),
        _ => value.to_string(),
    };
    Some((name.to_string(), value))
}
