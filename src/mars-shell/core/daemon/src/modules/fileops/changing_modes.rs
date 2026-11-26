use std::ops::ControlFlow;
use std::os::fd::AsFd;
use std::path::Path;

use rustix::fs::StatVfsMountFlags;

use super::super::props::ownership::Ownership;
use super::super::props::permissions::{self, Handle};
use super::super::props::request::Request as PermissionsRequest;
use super::job::{Halt, ItemError, ProblemCode, Request};
use super::removing::name_text;
use super::undo::Undoable;
use super::walking::Identity;
use super::work::Work;
use crate::mailbox::CmdError;
use crate::util::tree_walk::{
    Descend, Entry, Mounts, TreeVisitor, is_folder, is_link, walk_inside,
};

const MOST_UNDOABLE: usize = 100_000;

fn asked(request: &Request) -> Result<&PermissionsRequest, CmdError> {
    request.permissions.as_ref().ok_or_else(|| {
        CmdError::bad_request("recursive: a level for owner, group and other".into())
    })
}

pub(super) fn admitted(request: &Request) -> Result<(), CmdError> {
    let roots = permissions::roots(asked(request)?, &Ownership::of_this_user())?;
    for handle in &roots.handles {
        let read_only = rustix::fs::statvfs(&handle.path)
            .is_ok_and(|facts| facts.f_flag.contains(StatVfsMountFlags::RDONLY));
        if read_only {
            return Err(CmdError::new(
                "read_only",
                format!("{} can't be changed", handle.path.display()),
            ));
        }
    }
    Ok(())
}

fn refusal_code(refused: &CmdError) -> ProblemCode {
    match refused.code {
        "denied" => ProblemCode::Denied,
        "not_found" => ProblemCode::Gone,
        _ => ProblemCode::Failed,
    }
}

pub(super) fn change_all(work: &Work) -> Result<(), Halt> {
    let Ok(request) = asked(&work.request) else {
        return Ok(());
    };
    let ownership = Ownership::of_this_user();
    let roots = match permissions::roots(request, &ownership) {
        Ok(roots) => roots,
        Err(refused) => {
            let first = work
                .request
                .sources
                .first()
                .map_or(Path::new("/"), |path| path);
            work.problem(first, refusal_code(&refused), refused.msg);
            return Ok(());
        }
    };
    let mut changer = ModeChanger {
        work,
        request,
        ownership,
        opened: Vec::new(),
        undoable: Some(Vec::new()),
    };
    let changed = roots.handles.iter().try_for_each(|root| changer.root(root));
    changer.keep_undoable();
    changed
}

struct ModeChanger<'work> {
    work: &'work Work,
    request: &'work PermissionsRequest,
    ownership: Ownership,
    opened: Vec<Handle>,
    undoable: Option<Vec<Undoable>>,
}

impl ModeChanger<'_> {
    fn root(&mut self, root: &Handle) -> Result<(), Halt> {
        self.work.checkpoint()?;
        self.work.progress.set_current(name_text(&root.path));
        if is_folder(&root.stat) {
            let walked = match root.opened_folder() {
                Ok(folder) => walk_inside(folder.as_fd(), &root.path, Mounts::StayOnDevice, self),
                Err(error) => {
                    self.work.noted(&root.path, Err(ItemError::from(error)))?;
                    ControlFlow::Continue(())
                }
            };
            if let ControlFlow::Break(halt) = walked {
                return Err(halt);
            }
        }
        self.change(root)
    }

    fn change(&mut self, handle: &Handle) -> Result<(), Halt> {
        self.work.progress.add_item();
        match permissions::changed(handle, self.request) {
            Ok(Some(before)) => {
                match handle.print() {
                    Ok(print) => self.keep(Undoable::Mode {
                        path: handle.path.clone(),
                        print,
                        before,
                    }),
                    Err(error) => self.work.problem(
                        &handle.path,
                        ProblemCode::Failed,
                        format!("It was changed, but the change can't be undone: {error}"),
                    ),
                }
                Ok(())
            }
            Ok(None) => Ok(()),
            Err(error) => self.work.noted(&handle.path, Err(ItemError::from(error))),
        }
    }

    fn keep(&mut self, item: Undoable) {
        let Some(undoable) = self.undoable.as_mut() else {
            return;
        };
        if undoable.len() < MOST_UNDOABLE {
            undoable.push(item);
        } else {
            self.undoable = None;
        }
    }

    fn keep_undoable(&mut self) {
        for item in self.undoable.take().unwrap_or_default().into_iter().rev() {
            self.work.undoable(item);
        }
    }

    fn handle_of(&self, entry: &Entry<'_>) -> Option<Handle> {
        let path = entry.path();
        match Handle::beside(entry.folder, entry.name, path.clone()) {
            Ok(handle) if Identity::of(&handle.stat) == Identity::of(entry.stat) => Some(handle),
            Ok(_) => {
                self.work.problem(
                    &path,
                    ProblemCode::Changed,
                    "It was replaced while being changed".into(),
                );
                None
            }
            Err(error) => {
                self.work
                    .problem(&path, ProblemCode::Failed, error.to_string());
                None
            }
        }
    }

    fn passed(&self) -> ControlFlow<Halt, Descend> {
        self.work.progress.add_item();
        ControlFlow::Continue(Descend::Past)
    }
}

impl TreeVisitor for ModeChanger<'_> {
    type Stop = Halt;

    fn entered(&mut self, entry: &Entry<'_>) -> ControlFlow<Halt, Descend> {
        if let Err(halt) = self.work.checkpoint() {
            return ControlFlow::Break(halt);
        }
        if is_link(entry.stat) || entry.on_other_device {
            return self.passed();
        }
        if !self.ownership.owns(entry.stat.st_uid) {
            self.work.problem(
                &entry.path(),
                ProblemCode::Denied,
                "It isn't yours, so it was left as it is".into(),
            );
            return self.passed();
        }
        let Some(handle) = self.handle_of(entry) else {
            return self.passed();
        };
        if entry.is_folder() {
            self.opened.push(handle);
            return ControlFlow::Continue(Descend::Into);
        }
        match self.change(&handle) {
            Ok(()) => ControlFlow::Continue(Descend::Past),
            Err(halt) => ControlFlow::Break(halt),
        }
    }

    fn unreadable(&mut self, path: &Path) {
        self.work
            .problem(path, ProblemCode::Failed, "It couldn't be read".into());
    }

    fn left(&mut self, _folder: &Entry<'_>) -> ControlFlow<Halt> {
        let Some(handle) = self.opened.pop() else {
            return ControlFlow::Continue(());
        };
        match self.change(&handle) {
            Ok(()) => ControlFlow::Continue(()),
            Err(halt) => ControlFlow::Break(halt),
        }
    }
}
