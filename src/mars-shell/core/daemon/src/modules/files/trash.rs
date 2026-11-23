use std::fs;
use std::io;
use std::io::Write as _;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use jiff::Zoned;

use super::moving::{self, MoveError};
use crate::util::http::{self, Quoting};
use crate::util::xdg;

pub(crate) const MOUNT_TABLE: &str = "/proc/self/mountinfo";
pub(crate) const GVFS_FILE_SYSTEM: &str = "fuse.gvfsd-fuse";
const STICKY: u32 = 0o1000;
const PRIVATE: u32 = 0o700;
const LONGEST_NAME_BYTES: usize = 255;
pub(crate) const INFO_SUFFIX: &str = ".trashinfo";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Mount {
    pub top: PathBuf,
    pub file_system: String,
    pub read_only: bool,
}

#[must_use]
pub(crate) fn mounts(table: &str) -> Vec<Mount> {
    table
        .lines()
        .filter_map(|line| {
            let (before, after) = line.split_once(" - ")?;
            let fields: Vec<&str> = before.split(' ').collect();
            let top = unescape_octal(fields.get(4)?);
            let read_only = fields.get(5)?.split(',').any(|option| option == "ro");
            let file_system = after.split(' ').next()?.to_string();
            Some(Mount {
                top: PathBuf::from(top),
                file_system,
                read_only,
            })
        })
        .collect()
}

fn unescape_octal(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('\\') {
        out.push_str(&rest[..at]);
        let code = rest
            .get(at + 1..at + 4)
            .and_then(|digits| u8::from_str_radix(digits, 8).ok());
        if let Some(code) = code {
            out.push(char::from(code));
            rest = &rest[at + 4..];
        } else {
            out.push('\\');
            rest = &rest[at + 1..];
        }
    }
    out.push_str(rest);
    out
}

#[must_use]
pub(crate) fn mount_of<'table>(mounts: &'table [Mount], path: &Path) -> Option<&'table Mount> {
    mounts
        .iter()
        .filter(|mount| path.starts_with(&mount.top))
        .max_by_key(|mount| mount.top.as_os_str().len())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TrashPlace {
    Home,
    Drive { top: PathBuf },
    None { why: &'static str },
}

impl TrashPlace {
    #[must_use]
    pub(super) fn as_str(&self) -> &'static str {
        match self {
            TrashPlace::Home => "home",
            TrashPlace::Drive { .. } => "drive",
            TrashPlace::None { .. } => "none",
        }
    }
}

pub(crate) fn home_trash() -> PathBuf {
    xdg::data().join("Trash")
}

fn device_of_nearest(path: &Path) -> Option<u64> {
    path.ancestors()
        .find_map(|ancestor| ancestor.symlink_metadata().ok())
        .map(|metadata| metadata.dev())
}

#[must_use]
pub(crate) fn place_for(path: &Path, mounts: &[Mount]) -> TrashPlace {
    let device = device_of_nearest(path);
    if device.is_some() && device == device_of_nearest(&home_trash()) {
        return TrashPlace::Home;
    }
    let Some(mount) = mount_of(mounts, path) else {
        return TrashPlace::None {
            why: "it is on no mounted drive",
        };
    };
    if mount.file_system == GVFS_FILE_SYSTEM {
        return TrashPlace::None {
            why: "network places and phones have no Trash here",
        };
    }
    if mount.read_only {
        return TrashPlace::None {
            why: "its drive is read-only",
        };
    }
    TrashPlace::Drive {
        top: mount.top.clone(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Identity {
    device: u64,
    inode: u64,
}

impl Identity {
    fn of(path: &Path) -> io::Result<Identity> {
        let metadata = path.symlink_metadata()?;
        Ok(Identity {
            device: metadata.dev(),
            inode: metadata.ino(),
        })
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct Trashed {
    pub trash: PathBuf,
    pub name: String,
    pub original: PathBuf,
    identity: Identity,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Parents {
    Make,
    MustExist,
}

fn private_dir(path: &Path, parents: Parents) -> io::Result<()> {
    let made = fs::DirBuilder::new()
        .recursive(parents == Parents::Make)
        .mode(PRIVATE)
        .create(path);
    if let Err(error) = made
        && error.kind() != io::ErrorKind::AlreadyExists
    {
        return Err(error);
    }
    own_dir(path)
}

fn own_dir(path: &Path) -> io::Result<()> {
    let metadata = path.symlink_metadata()?;
    let ours = metadata.uid() == rustix::process::getuid().as_raw();
    if metadata.file_type().is_dir() && ours {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "{} is not a folder of this user's own",
            path.display()
        )))
    }
}

struct DriveTrashes {
    in_shared: Option<PathBuf>,
    own: PathBuf,
}

impl DriveTrashes {
    fn of(top: &Path) -> DriveTrashes {
        let uid = rustix::process::getuid().as_raw();
        let shared = top.join(".Trash");
        let usable_shared = shared
            .symlink_metadata()
            .is_ok_and(|metadata| metadata.file_type().is_dir() && metadata.mode() & STICKY != 0);
        DriveTrashes {
            in_shared: usable_shared.then(|| shared.join(uid.to_string())),
            own: own_drive_trash(top),
        }
    }

    fn chosen(self, usable: impl Fn(&Path) -> io::Result<()>) -> io::Result<PathBuf> {
        if let Some(in_shared) = self.in_shared
            && usable(&in_shared).is_ok()
        {
            return Ok(in_shared);
        }
        usable(&self.own)?;
        Ok(self.own)
    }
}

fn drive_trash(top: &Path) -> io::Result<PathBuf> {
    DriveTrashes::of(top).chosen(|path| private_dir(path, Parents::MustExist))
}

#[must_use]
pub(crate) fn own_drive_trash(top: &Path) -> PathBuf {
    let uid = rustix::process::getuid().as_raw();
    top.join(format!(".Trash-{uid}"))
}

pub(super) fn trash_folder(place: &TrashPlace) -> io::Result<PathBuf> {
    let trash = match place {
        TrashPlace::Home => {
            let trash = home_trash();
            private_dir(&trash, Parents::Make)?;
            trash
        }
        TrashPlace::Drive { top } => drive_trash(top)?,
        TrashPlace::None { why } => return Err(io::Error::other(*why)),
    };
    private_dir(&trash.join("files"), Parents::MustExist)?;
    private_dir(&trash.join("info"), Parents::MustExist)?;
    Ok(trash)
}

#[must_use]
pub(crate) fn trash_folder_if_present(place: &TrashPlace) -> Option<PathBuf> {
    let trash = match place {
        TrashPlace::Home => {
            let trash = home_trash();
            own_dir(&trash).ok()?;
            trash
        }
        TrashPlace::Drive { top } => DriveTrashes::of(top).chosen(own_dir).ok()?,
        TrashPlace::None { .. } => return None,
    };
    own_dir(&trash.join("files")).ok()?;
    own_dir(&trash.join("info")).ok()?;
    Some(trash)
}

pub(crate) fn usable_place(path: &Path, mounts: &[Mount]) -> io::Result<TrashPlace> {
    let place = place_for(path, mounts);
    match &place {
        TrashPlace::None { why } => Err(io::Error::other(*why)),
        _ if holds_its_trash(path, &place) => Err(io::Error::other("the Trash is inside it")),
        TrashPlace::Home | TrashPlace::Drive { .. } => trash_folder(&place).map(|_| place),
    }
}

#[must_use]
pub(super) fn holds_its_trash(path: &Path, place: &TrashPlace) -> bool {
    match place {
        TrashPlace::Home => home_trash().starts_with(path),
        TrashPlace::Drive { top } => top.starts_with(path),
        TrashPlace::None { .. } => false,
    }
}

fn info_text(original: &Path, place: &TrashPlace) -> String {
    let recorded = match place {
        TrashPlace::Drive { top } => original.strip_prefix(top).unwrap_or(original),
        TrashPlace::Home | TrashPlace::None { .. } => original,
    };
    let deleted = Zoned::now().strftime("%Y-%m-%dT%H:%M:%S");
    format!(
        "[Trash Info]\nPath={}\nDeletionDate={deleted}\n",
        http::quote_bytes(recorded.as_os_str().as_bytes(), Quoting::Path)
    )
}

fn reserved_info(info: &Path, name: &str, number: u32) -> io::Result<Option<(String, fs::File)>> {
    let candidate = trash_name(name, number);
    let opened = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(info.join(format!("{candidate}{INFO_SUFFIX}")));
    match opened {
        Ok(file) => Ok(Some((candidate, file))),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(None),
        Err(error) => Err(error),
    }
}

fn trash_name(name: &str, number: u32) -> String {
    let suffix = if number == 1 {
        String::new()
    } else {
        format!(".{number}")
    };
    let room = LONGEST_NAME_BYTES - INFO_SUFFIX.len() - suffix.len();
    let mut end = name.len().min(room);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{suffix}", &name[..end])
}

pub(crate) fn trashed(original: &Path, place: &TrashPlace) -> io::Result<Trashed> {
    trashed_as(original, original, place)
}

pub(crate) fn trashed_as(
    current: &Path,
    original: &Path,
    place: &TrashPlace,
) -> io::Result<Trashed> {
    let trash = trash_folder(place)?;
    let info = trash.join("info");
    let name = original
        .file_name()
        .ok_or_else(|| io::Error::other("it has no name"))?
        .to_string_lossy()
        .into_owned();
    let mut number = 1;
    loop {
        let Some((candidate, mut file)) = reserved_info(&info, &name, number)? else {
            number += 1;
            continue;
        };
        let info_file = info.join(format!("{candidate}{INFO_SUFFIX}"));
        let inside = trash.join("files").join(&candidate);
        let written = file.write_all(info_text(original, place).as_bytes());
        let moved = written
            .map_err(MoveError::Failed)
            .and_then(|()| moving::moved_without_replacing(current, &inside));
        match moved {
            Ok(()) => {
                return Ok(Trashed {
                    identity: Identity::of(&inside)?,
                    trash,
                    name: candidate,
                    original: original.to_path_buf(),
                });
            }
            Err(error) => {
                fs::remove_file(&info_file)?;
                match error {
                    MoveError::Taken => number += 1,
                    MoveError::Failed(error) => return Err(error),
                    MoveError::NoReplaceUnsupported => return Err(io::Error::other(error)),
                }
            }
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum RestoreError {
    #[error("it is no longer in the Trash")]
    Gone,
    #[error("{0}")]
    Move(#[from] MoveError),
}

pub(crate) fn restored(trashed: &Trashed) -> Result<(), RestoreError> {
    let inside = trashed.trash.join("files").join(&trashed.name);
    if Identity::of(&inside).ok() != Some(trashed.identity) {
        return Err(RestoreError::Gone);
    }
    moving::moved_without_replacing(&inside, &trashed.original)?;
    let info = trashed
        .trash
        .join("info")
        .join(format!("{}{INFO_SUFFIX}", trashed.name));
    fs::remove_file(info).map_err(|error| RestoreError::Move(MoveError::Failed(error)))
}

#[must_use]
pub(crate) fn mount_table() -> Vec<Mount> {
    mounts(&fs::read_to_string(MOUNT_TABLE).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "\
22 1 259:2 / / rw,relatime shared:1 - ext4 /dev/nvme0n1p2 rw
40 22 259:3 / /home rw,relatime shared:2 - ext4 /dev/nvme0n1p3 rw
41 22 8:1 / /run/media/me/My\\040Stick rw,nosuid - vfat /dev/sda1 rw
42 22 8:2 / /run/media/me/CD ro,nosuid - iso9660 /dev/sr0 ro
43 22 0:50 / /run/user/1000/gvfs rw,nosuid - fuse.gvfsd-fuse gvfsd-fuse rw
";

    #[test]
    fn the_longest_mount_point_holding_the_file_is_its_top() {
        let mounts = mounts(TABLE);
        let top = |path: &str| mount_of(&mounts, Path::new(path)).unwrap().top.clone();
        assert_eq!(top("/home/me/a.txt"), PathBuf::from("/home"));
        assert_eq!(
            top("/run/media/me/My Stick/a"),
            PathBuf::from("/run/media/me/My Stick")
        );
        assert_eq!(top("/run/media/me/My"), PathBuf::from("/"));
    }

    #[test]
    fn long_names_are_shortened_on_a_character_boundary_to_leave_room_for_the_info_suffix() {
        let name = format!("{}é.pdf", "a".repeat(244));
        let first = trash_name(&name, 1);
        assert_eq!(first.len() + INFO_SUFFIX.len(), LONGEST_NAME_BYTES - 1);
        assert!(name.starts_with(&first));
        let numbered = trash_name(&name, 12);
        assert!(numbered.ends_with(".12"));
        assert!(numbered.len() + INFO_SUFFIX.len() <= LONGEST_NAME_BYTES);
        assert_eq!(trash_name("short.txt", 2), "short.txt.2");
    }

    #[test]
    fn the_info_file_keeps_the_raw_bytes_of_the_path() {
        let path = Path::new(std::ffi::OsStr::from_bytes(b"/d/l\xe9n;.txt"));
        let info = info_text(
            path,
            &TrashPlace::Drive {
                top: PathBuf::from("/d"),
            },
        );
        assert!(info.contains("\nPath=l%E9n%3B.txt\n"), "{info}");
    }

    #[test]
    fn a_trash_folder_must_be_a_real_folder_of_our_own() {
        let root = std::env::temp_dir().join(format!("mars-trash-dirs-{}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        fs::create_dir_all(root.join("elsewhere")).unwrap();
        private_dir(&root.join("made"), Parents::MustExist).unwrap();
        std::os::unix::fs::symlink(root.join("elsewhere"), root.join("linked")).unwrap();
        assert!(private_dir(&root.join("linked"), Parents::MustExist).is_err());
        assert!(private_dir(&root.join("no/parent"), Parents::MustExist).is_err());
        fs::create_dir(root.join("top")).unwrap();
        let uid = rustix::process::getuid().as_raw();
        std::os::unix::fs::symlink(
            root.join("elsewhere"),
            root.join(format!("top/.Trash-{uid}")),
        )
        .unwrap();
        assert!(drive_trash(&root.join("top")).is_err());
        fs::remove_file(root.join(format!("top/.Trash-{uid}"))).unwrap();
        fs::create_dir(root.join("top/.Trash")).unwrap();
        assert_eq!(
            drive_trash(&root.join("top")).unwrap(),
            root.join(format!("top/.Trash-{uid}"))
        );
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn read_only_and_network_mounts_have_no_trash() {
        let mounts = mounts(TABLE);
        let place = |path: &str| place_for(Path::new(path), &mounts);
        assert_eq!(place("/run/media/me/CD/x").as_str(), "none");
        assert_eq!(
            place("/run/user/1000/gvfs/smb-share:server=a,share=b/x").as_str(),
            "none"
        );
        assert_eq!(
            place("/run/media/me/My Stick/x"),
            TrashPlace::Drive {
                top: PathBuf::from("/run/media/me/My Stick")
            }
        );
    }
}
