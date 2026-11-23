use std::ffi::{OsStr, OsString};
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

use serde_json::Value;

use super::super::files::commands::absolute;
use super::super::trash::lookup::{self, KnownTrash};
use super::commands;
use super::job::{JobKind, Request};
use super::lane::Lane;
use super::walking::{Folder, Identity};
use crate::args;
use crate::mailbox::CmdError;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct TrashedItem {
    pub trash: PathBuf,
    pub name: OsString,
    pub identity: Identity,
}

impl TrashedItem {
    #[must_use]
    pub(super) fn path(&self) -> PathBuf {
        self.trash.join("files").join(&self.name)
    }
}

#[derive(Debug)]
pub(super) struct Refusal {
    pub code: &'static str,
    pub msg: String,
}

impl Refusal {
    #[must_use]
    pub(super) fn gone() -> Refusal {
        Refusal {
            code: "gone",
            msg: "It isn't in the Trash any more".into(),
        }
    }

    #[must_use]
    pub(super) fn changed() -> Refusal {
        Refusal {
            code: "changed",
            msg: "Another item took its place in the Trash".into(),
        }
    }
}

pub(super) struct Opened {
    pub files: Folder,
    pub info: Folder,
}

impl Opened {
    pub(super) fn of(trash: &KnownTrash) -> Result<Opened, Refusal> {
        let root = Folder::open(&trash.path).map_err(|_| Refusal::gone())?;
        let files = root.child(OsStr::new("files"));
        let info = root.child(OsStr::new("info"));
        match (files, info) {
            (Ok(files), Ok(info)) => Ok(Opened { files, info }),
            _ => Err(Refusal::gone()),
        }
    }

    pub(super) fn holds(&self, item: &TrashedItem) -> Result<(), Refusal> {
        let stat = self
            .files
            .stat_of(&item.name)
            .map_err(|_| Refusal::gone())?;
        if Identity::of(&stat) != item.identity {
            return Err(Refusal::changed());
        }
        Ok(())
    }

    #[must_use]
    pub(super) fn lost(&self, name: &OsStr) -> bool {
        self.files.stat_of(name).is_err()
    }

    pub(super) fn drop_info(&self, name: &OsStr) -> Result<(), rustix::io::Errno> {
        match rustix::fs::unlinkat(
            &self.info,
            KnownTrash::info_name(name),
            rustix::fs::AtFlags::empty(),
        ) {
            Ok(()) | Err(rustix::io::Errno::NOENT) => Ok(()),
            Err(error) => Err(error),
        }
    }
}

pub(super) fn request(kind: JobKind, args: &Value) -> Result<Request, CmdError> {
    let (kind, trashed, sources) = match (kind, args.get("all"), args.get("trash")) {
        (JobKind::Purge, Some(Value::Bool(true)), None) => (JobKind::Empty, Vec::new(), Vec::new()),
        (JobKind::Purge, None, Some(_)) => {
            (JobKind::Empty, Vec::new(), vec![absolute(args, "trash")?])
        }
        (JobKind::Purge | JobKind::Restore, None, None) => {
            let trashed = items(args)?;
            let sources = trashed.iter().map(TrashedItem::path).collect();
            (kind, trashed, sources)
        }
        _ => {
            return Err(CmdError::bad_request(
                "one of items, all: true, or trash".into(),
            ));
        }
    };
    Ok(Request {
        kind,
        sources,
        into: None,
        window: commands::window(args)?,
        on_clash: commands::on_clash(args)?,
        retrying: false,
        trashed,
        permissions: None,
        edits: Vec::new(),
    })
}

fn items(args: &Value) -> Result<Vec<TrashedItem>, CmdError> {
    let wrong = || CmdError::bad_request("items: [{trash, trash_name, device, inode}]".into());
    let listed = args
        .get("items")
        .and_then(Value::as_array)
        .filter(|listed| !listed.is_empty())
        .ok_or_else(wrong)?;
    listed
        .iter()
        .map(|row| {
            let name = args::text(row, "trash_name")?;
            let number = |key: &str| row.get(key).and_then(Value::as_u64).ok_or_else(wrong);
            Ok(TrashedItem {
                trash: absolute(row, "trash")?,
                name: one_name(name).ok_or_else(wrong)?,
                identity: Identity {
                    device: number("device")?,
                    inode: number("inode")?,
                },
            })
        })
        .collect()
}

fn one_name(name: &str) -> Option<OsString> {
    let mut parts = Path::new(name).components();
    match (parts.next(), parts.next()) {
        (Some(Component::Normal(only)), None) if only == name => Some(only.to_os_string()),
        _ => None,
    }
}

fn not_a_trash(trash: &Path) -> CmdError {
    CmdError::bad_request(format!("{} isn't a Trash of yours", trash.display()))
}

pub(super) fn admitted(request: &Request) -> Result<Option<Lane>, CmdError> {
    if request.kind == JobKind::Empty {
        let Some(trash) = request.sources.first() else {
            return Ok(None);
        };
        lookup::known(trash).ok_or_else(|| not_a_trash(trash))?;
        let device = trash
            .symlink_metadata()
            .map_err(|_| not_a_trash(trash))?
            .dev();
        return Ok(Some(Lane {
            source_device: device,
            target_device: device,
            archive: None,
        }));
    }
    let mut checked: Vec<&Path> = Vec::new();
    for item in &request.trashed {
        if !checked.contains(&item.trash.as_path()) {
            lookup::known(&item.trash).ok_or_else(|| not_a_trash(&item.trash))?;
            checked.push(&item.trash);
        }
        let stat = item.path().symlink_metadata().ok().filter(|stat| {
            Identity {
                device: stat.dev(),
                inode: stat.ino(),
            } == item.identity
        });
        if stat.is_none() {
            return Err(CmdError::not_found(format!(
                "{} isn't in the Trash any more",
                item.name.to_string_lossy()
            )));
        }
    }
    Ok(request.trashed.first().map(|first| Lane {
        source_device: first.identity.device,
        target_device: first.identity.device,
        archive: None,
    }))
}
