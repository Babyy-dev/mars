use std::ffi::OsStr;
use std::io::ErrorKind;
use std::process::Stdio;
use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use tokio::process::Command;
use tokio::{task, time};

use super::error::VpnError;
use super::model::{self, Paths, Profile, WARP_NAME};
use super::root_helper;
use super::work_dir::WorkDir;

const WGCF: &str = "wgcf";
const ACCOUNT: &str = "account.toml";
const PROFILE: &str = "warp.conf";
const CLOUDFLARE_ANSWERS_WITHIN: Duration = Duration::from_secs(30);

static LOGGED_AT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\d{4}/\d{2}/\d{2} \d{2}:\d{2}:\d{2} ").expect("a valid pattern")
});

pub(super) async fn added(paths: &Paths) -> Result<String, VpnError> {
    let profiles = model::read(paths).profiles();
    if let Some(warp) = model::warp_profile(&profiles) {
        return Ok(warp.key());
    }
    root_helper::installed(paths)?;
    let work = WorkDir::new("warp")?;
    wgcf(&work, &["register", "--accept-tos"]).await?;
    wgcf(&work, &["generate", "--profile", PROFILE]).await?;
    let name = free_name(&profiles);
    let key = format!("server/{name}");
    let paths = paths.clone();
    task::spawn_blocking(move || {
        let profile = work.path().join(PROFILE);
        root_helper::run(
            &paths,
            &[OsStr::new("import"), OsStr::new(&name), profile.as_os_str()],
            root_helper::ADDING_FAILED,
        )
    })
    .await??;
    Ok(key)
}

fn free_name(profiles: &[Profile]) -> String {
    let taken = |name: &str| profiles.iter().any(|p| p.name == name);
    std::iter::once(WARP_NAME.to_string())
        .chain((2..=profiles.len() + 1).map(|n| format!("{WARP_NAME}-{n}")))
        .find(|name| !taken(name))
        .expect("more names than servers")
}

async fn wgcf(work: &WorkDir, args: &[&str]) -> Result<(), VpnError> {
    let answered = time::timeout(
        CLOUDFLARE_ANSWERS_WITHIN,
        Command::new(WGCF)
            .args(args)
            .arg("--config")
            .arg(work.path().join(ACCOUNT))
            .current_dir(work.path())
            .stdin(Stdio::null())
            .kill_on_drop(true)
            .output(),
    )
    .await;
    let out = answered
        .map_err(|_| VpnError::WarpRefused("no answer".into()))?
        .map_err(|e| match e.kind() {
            ErrorKind::NotFound => VpnError::NoWgcf,
            _ => VpnError::Io(e),
        })?;
    if out.status.success() {
        return Ok(());
    }
    Err(VpnError::WarpRefused(last_said(&String::from_utf8_lossy(
        &out.stderr,
    ))))
}

fn last_said(stderr: &str) -> String {
    let logged = stderr
        .lines()
        .rev()
        .find_map(|line| LOGGED_AT.find(line).map(|at| &line[at.end()..]));
    let last_line = || stderr.lines().rev().find(|line| !line.trim().is_empty());
    logged
        .or_else(last_line)
        .unwrap_or("no answer")
        .trim()
        .to_string()
}
