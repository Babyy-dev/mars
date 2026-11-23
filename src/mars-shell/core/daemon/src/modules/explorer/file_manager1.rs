use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::json;
use zbus::fdo::{RequestNameFlags, RequestNameReply};

use super::request::{self, Request};
use crate::hub::Hub;
use crate::module::Ctx;
use crate::modules::files::places;
use crate::modules::theme::settings_file;
use crate::options::Profile;
use crate::util::file_uri;

const PATH: &str = "/org/freedesktop/FileManager1";
const LIVE_NAME: &str = "org.freedesktop.FileManager1";
const DEV_NAME: &str = "org.mars.DevFileManager1";
const GVFS_PROBE: Duration = Duration::from_secs(2);

#[derive(Clone, Copy)]
pub(super) struct Owner {
    pub name: &'static str,
    pub owned: bool,
}

fn wanted_name(ctx: &Ctx) -> Option<&'static str> {
    if ctx.opts.profile != Profile::Live && !ctx.opts.allow.contains(ctx.id) {
        return Some(DEV_NAME);
    }
    settings_file::settings_or_default(&settings_file::settings_path())
        .files
        .file_manager
        .then_some(LIVE_NAME)
}

pub(super) async fn served(ctx: &Ctx) -> Option<(zbus::Connection, Owner)> {
    let name = wanted_name(ctx)?;
    serve(ctx, name)
        .await
        .inspect_err(|error| log::warn!("explorer: no session bus: {error}"))
        .ok()
}

async fn serve(ctx: &Ctx, name: &'static str) -> zbus::Result<(zbus::Connection, Owner)> {
    let connection = zbus::connection::Builder::session()?
        .serve_at(
            PATH,
            FileManager1 {
                hub: ctx.hub.clone(),
            },
        )?
        .build()
        .await?;
    let owned = matches!(
        connection
            .request_name_with_flags(
                name,
                RequestNameFlags::AllowReplacement
                    | RequestNameFlags::ReplaceExisting
                    | RequestNameFlags::DoNotQueue,
            )
            .await,
        Ok(RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner)
    );
    if !owned {
        log::info!("explorer: {name} belongs to another file manager: not taking it");
    }
    Ok((connection, Owner { name, owned }))
}

#[derive(Clone, Copy)]
enum Asked {
    Folders,
    Items,
    Properties,
}

struct FileManager1 {
    hub: Hub,
}

impl FileManager1 {
    fn asked(&self, asked: Asked, uris: Vec<String>, startup_id: String) {
        let hub = self.hub.clone();
        tokio::spawn(async move {
            let paths = local_paths(uris).await;
            if paths.is_empty() {
                return;
            }
            let mut request = Request {
                token: Some(startup_id).filter(|token| !token.is_empty()),
                ..Request::default()
            };
            match asked {
                Asked::Folders => request.folders = paths,
                Asked::Items => request.items = paths,
                Asked::Properties => request.properties = paths,
            }
            hub.tell("explorer", "explorer.show", json!(request));
        });
    }
}

#[zbus::interface(name = "org.freedesktop.FileManager1")]
impl FileManager1 {
    fn show_folders(&self, uris: Vec<String>, startup_id: String) {
        self.asked(Asked::Folders, uris, startup_id);
    }

    fn show_items(&self, uris: Vec<String>, startup_id: String) {
        self.asked(Asked::Items, uris, startup_id);
    }

    fn show_item_properties(&self, uris: Vec<String>, startup_id: String) {
        self.asked(Asked::Properties, uris, startup_id);
    }
}

async fn local_paths(uris: Vec<String>) -> Vec<String> {
    let mounts = if uris.iter().any(|uri| is_share(uri)) {
        gvfs_mounts().await
    } else {
        Vec::new()
    };
    uris.into_iter()
        .filter_map(|uri| {
            let found = local_path(&uri, &mounts);
            if found.is_none() {
                log::info!("explorer: {uri:?} has no local folder: dropped");
            }
            found
        })
        .collect()
}

pub(crate) async fn gvfs_mounts() -> Vec<String> {
    let folder = places::gvfs_folder();
    let listed = tokio::task::spawn_blocking(move || mount_names(&folder));
    match tokio::time::timeout(GVFS_PROBE, listed).await {
        Ok(Ok(names)) => names,
        Ok(Err(error)) => {
            log::warn!("explorer: listing network mounts: {error}");
            Vec::new()
        }
        Err(_) => {
            log::warn!("explorer: network mounts took over {GVFS_PROBE:?} to list");
            Vec::new()
        }
    }
}

fn mount_names(folder: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .collect()
}

#[must_use]
pub(crate) fn is_share(uri: &str) -> bool {
    Remote::of(uri).is_some()
}

#[must_use]
pub(crate) fn local_path(uri: &str, mounts: &[String]) -> Option<String> {
    if let Some(remote) = Remote::of(uri) {
        let path = remote.mounted_at(mounts, &places::gvfs_folder())?;
        return path.into_os_string().into_string().ok();
    }
    if !uri.starts_with("file:") {
        return None;
    }
    request::local_path(uri)
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Remote<'a> {
    scheme: &'a str,
    user: Option<&'a str>,
    host: &'a str,
    port: Option<&'a str>,
    path: &'a str,
}

impl<'a> Remote<'a> {
    #[must_use]
    pub(super) fn of(uri: &'a str) -> Option<Remote<'a>> {
        let (scheme, rest) = uri.split_once("://")?;
        if !matches!(scheme, "smb" | "sftp") {
            return None;
        }
        let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        let (user, host_port) = match authority.rsplit_once('@') {
            Some((user, host_port)) => (Some(user.split(';').next_back()?), host_port),
            None => (None, authority),
        };
        let (host, port) = match host_port.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (host_port, None),
        };
        if host.is_empty() {
            return None;
        }
        let path = path.split(['?', '#']).next().unwrap_or_default();
        Some(Remote {
            scheme,
            user,
            host,
            port,
            path,
        })
    }

    #[must_use]
    pub(super) fn mounted_at(&self, mounts: &[String], gvfs: &Path) -> Option<PathBuf> {
        let (mount, inside) = mounts
            .iter()
            .find_map(|mount| self.inside(mount).map(|inside| (mount, inside)))?;
        let mut path = gvfs.join(mount);
        for part in inside.split('/').filter(|part| !part.is_empty()) {
            let decoded = file_uri::percent_decode(part);
            if decoded == b".." || decoded == b"." || decoded.contains(&b'/') {
                return None;
            }
            path.push(OsStr::from_bytes(&decoded));
        }
        Some(path)
    }

    fn inside(&self, mount: &str) -> Option<&'a str> {
        let (kind, settings) = mount.split_once(':')?;
        let setting = |key: &str| {
            settings
                .split(',')
                .find_map(|pair| pair.strip_prefix(key)?.strip_prefix('='))
        };
        let same_host = setting("server")
            .or_else(|| setting("host"))
            .is_some_and(|host| host.eq_ignore_ascii_case(self.host));
        let same = |key: &str, wanted: Option<&str>| {
            wanted.is_none_or(|wanted| setting(key) == Some(wanted))
        };
        match (self.scheme, kind) {
            ("smb", "smb-share") => {
                let path = self.path.trim_start_matches('/');
                let (share, inside) = path.split_at(path.find('/').unwrap_or(path.len()));
                let same_share = setting("share").is_some_and(|wanted| {
                    file_uri::percent_decode_lossy(share).eq_ignore_ascii_case(wanted)
                });
                (same_host && same_share && same("user", self.user)).then_some(inside)
            }
            ("sftp", "sftp") => (same_host && same("user", self.user) && same("port", self.port))
                .then_some(self.path),
            _ => None,
        }
    }
}
