use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use serde_json::{Value, json};

use super::bookmarks;
use crate::util::wire_path::wire_path;
use crate::util::xdg;

const USER_DIRS_IN_ORDER: &[(&str, &str)] = &[
    ("DESKTOP", "desktop"),
    ("DOCUMENTS", "documents"),
    ("DOWNLOAD", "downloads"),
];
const MOST_RECENT_FOLDERS: usize = 5;
pub(super) const RECENT_ID: &str = "recent";
const PINNED: &str = "pinned";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    Open,
    Save,
    Folder,
}

impl FromStr for Mode {
    type Err = ();

    fn from_str(text: &str) -> Result<Mode, ()> {
        match text {
            "open" => Ok(Mode::Open),
            "save" => Ok(Mode::Save),
            "folder" => Ok(Mode::Folder),
            _ => Err(()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DeviceKind {
    Drive,
    Network,
    Phone,
}

impl DeviceKind {
    fn glyph(self) -> &'static str {
        match self {
            DeviceKind::Drive => "drive",
            DeviceKind::Network => "network",
            DeviceKind::Phone => "phone",
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Device {
    pub name: String,
    pub path: PathBuf,
    pub kind: DeviceKind,
}

#[must_use]
pub(crate) fn drives_folder() -> Option<PathBuf> {
    let user = env::var("USER").ok().filter(|user| !user.is_empty())?;
    Some(PathBuf::from("/run/media").join(user))
}

#[must_use]
pub(crate) fn gvfs_folder() -> PathBuf {
    xdg::runtime().join("gvfs")
}

#[must_use]
pub(super) fn watched_folders() -> Vec<PathBuf> {
    let mut folders = vec![bookmarks::folder(), gvfs_folder()];
    folders.extend(drives_folder());
    folders
}

#[must_use]
pub(super) fn devices() -> Vec<Device> {
    let mut devices: Vec<Device> = drives_folder()
        .iter()
        .flat_map(|folder| folder_names(folder))
        .map(|(name, path)| Device {
            name,
            path,
            kind: DeviceKind::Drive,
        })
        .collect();
    devices.extend(
        folder_names(&gvfs_folder())
            .into_iter()
            .map(|(name, path)| gvfs_device(&name, path)),
    );
    devices
}

fn folder_names(folder: &Path) -> Vec<(String, PathBuf)> {
    let Ok(found) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut names: Vec<(String, PathBuf)> = found
        .flatten()
        .filter(|found| found.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|found| Some((found.file_name().into_string().ok()?, found.path())))
        .collect();
    names.sort();
    names
}

pub(crate) fn gvfs_device(mount: &str, path: PathBuf) -> Device {
    let (scheme, settings) = mount.split_once(':').unwrap_or((mount, ""));
    let setting = |key: &str| {
        settings
            .split(',')
            .find_map(|pair| pair.strip_prefix(key)?.strip_prefix('='))
    };
    let kind = match scheme {
        "mtp" | "gphoto2" | "afc" => DeviceKind::Phone,
        _ => DeviceKind::Network,
    };
    let name = match (scheme, setting("server"), setting("share"), setting("host")) {
        ("smb-share", Some(server), Some(share), _) => format!("{share} on {server}"),
        (_, _, _, Some(host)) if kind == DeviceKind::Phone => host.replace('_', " "),
        (_, Some(server), _, _) | (_, _, _, Some(server)) => server.to_string(),
        _ => mount.to_string(),
    };
    Device { name, path, kind }
}

fn place(id: &str, name: &str, path: Option<&Path>, glyph: &str, removable: bool) -> Value {
    json!({
        "id": id,
        "name": name,
        "path": path.map(wire_path),
        "glyph": glyph,
        "removable": removable,
        "home": false,
    })
}

fn folder_place(path: &Path, name: &str, glyph: &str, removable: bool) -> Value {
    place(&wire_path(path), name, Some(path), glyph, removable)
}

#[must_use]
pub(super) fn folder_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(|| path.to_string_lossy(), |name| name.to_string_lossy())
        .into_owned()
}

fn user_places(mode: Mode) -> Vec<Value> {
    let home = xdg::home();
    let mut places = Vec::new();
    if mode == Mode::Open {
        places.push(place(RECENT_ID, "Recents", None, "recent", false));
    }
    let mut home_place = folder_place(&home, "Home", "home", false);
    home_place["home"] = json!(true);
    places.push(home_place);
    let user_dirs = xdg::user_dirs();
    for (key, glyph) in USER_DIRS_IN_ORDER {
        let Some(dir) = user_dirs.iter().find(|dir| dir.key == *key) else {
            continue;
        };
        if dir.path != home && dir.path.is_dir() {
            places.push(folder_place(
                &dir.path,
                &folder_name(&dir.path),
                glyph,
                false,
            ));
        }
    }
    places
}

fn recent_places(mode: Mode, folders: &[PathBuf]) -> Vec<Value> {
    if mode == Mode::Open {
        return Vec::new();
    }
    folders
        .iter()
        .filter(|path| path.is_dir())
        .take(MOST_RECENT_FOLDERS)
        .map(|path| folder_place(path, &folder_name(path), "folder", false))
        .collect()
}

fn pinned_places() -> Vec<Value> {
    bookmarks::read()
        .into_iter()
        .filter(|bookmark| bookmark.path.is_dir())
        .map(|bookmark| {
            let name = bookmark
                .label
                .unwrap_or_else(|| folder_name(&bookmark.path));
            folder_place(&bookmark.path, &name, "folder", false)
        })
        .collect()
}

#[must_use]
pub(crate) fn place_holding(path: &Path) -> Option<PathBuf> {
    let mut places = vec![xdg::home()];
    places.extend(xdg::user_dirs().into_iter().map(|dir| dir.path));
    places.extend(bookmarks::read().into_iter().map(|bookmark| bookmark.path));
    places.extend(devices().into_iter().map(|device| device.path));
    places
        .into_iter()
        .filter(|place| path.starts_with(place))
        .max_by_key(|place| place.components().count())
}

#[must_use]
pub(super) fn sidebar(mode: Mode, recent_folders: &[PathBuf]) -> Value {
    let devices: Vec<Value> = devices()
        .iter()
        .map(|device| folder_place(&device.path, &device.name, device.kind.glyph(), true))
        .collect();
    let sections: Vec<Value> = [
        ("recent", "Recent", recent_places(mode, recent_folders)),
        ("places", "Places", user_places(mode)),
        ("pinned", "Pinned", pinned_places()),
        ("devices", "Devices", devices),
    ]
    .into_iter()
    .filter(|(kind, _, places)| *kind == PINNED || !places.is_empty())
    .map(|(kind, title, places)| json!({"kind": kind, "title": title, "places": places}))
    .collect();
    json!({"sections": sections})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gvfs_folders_are_named_for_people() {
        let named = |mount: &str| gvfs_device(mount, PathBuf::new()).name;
        assert_eq!(named("smb-share:server=nas,share=photos"), "photos on nas");
        assert_eq!(named("mtp:host=Google_Pixel_8"), "Google Pixel 8");
        assert_eq!(named("sftp:host=box,user=me"), "box");
    }
}
