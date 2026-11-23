use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::os::fd::AsFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rustix::fs::{Mode, OFlags, RenameFlags};
use serde_json::{Value, json};
use tokio::runtime::Handle;

use super::super::files::archive::index::{Index, NodeKind};
use super::super::files::archive::rebuild::{self, Changes, Plan, Print, Tool};
use super::super::files::archive::unlocked::Identity;
use super::super::files::trash;
use super::archive_edits::{Edit, joined, parent_of};
use super::clash_list::{Answers, Clash, Reason, Side};
use super::job::{ClashAnswer, Halt, ItemError, Phase};
use super::metadata;
use super::mounts::MountKind;
use super::placing;
use super::plan;
use super::progress::Totals;
use super::removing;
use super::tree_copy::{Building, Copier, Landing};
use super::undo::{Fingerprint, Undoable};
use super::walking::{self, Folder};
use super::work::Work;
use crate::util::helper::{Call, Failure, Helper, Reply, wire_path};

const LINGERS_AFTER_A_CALL: Duration = Duration::from_secs(1);
const LOOK_AT_CANCEL_EVERY: Duration = Duration::from_millis(250);
const PRIVATE_FOLDER: u32 = 0o700;
const STAGED: &str = ".mars-staged";
const CHECKED: &str = ".mars-checked";
const SEVEN_ZIP_FORMAT: &str = "7-Zip";

struct Staged {
    inner: String,
    source: Option<PathBuf>,
}

struct Editing<'work> {
    work: &'work Work,
    runtime: Handle,
    archive: PathBuf,
    folder: Folder,
    name: OsString,
    print: Print,
    copier: Copier<'work>,
    index: Index,
    password: Option<String>,
    header_encrypted: bool,
    work_folder: Option<Folder>,
    staged: String,
}

pub(super) fn edit_all(work: &Work) -> Result<(), Halt> {
    work.enter(Phase::Scanning);
    let Some(archive) = work.request.into.clone() else {
        return Ok(());
    };
    let Some(runtime) = work.runtime.clone() else {
        work.problem(&archive, "failed", "No helper can run here".into());
        return Ok(());
    };
    let (folder, name) = match Folder::holding(&archive) {
        Ok(found) => found,
        Err(error) => return work.noted(&archive, Err(ItemError::from(error))),
    };
    let print = match folder.stat_of(&name) {
        Ok(stat) => Print::of(&stat),
        Err(error) => return work.noted(&archive, Err(ItemError::from(error))),
    };
    let password = Identity::of_file(&archive)
        .ok()
        .and_then(|identity| work.unlocked.password_of(identity));
    let mut editing = Editing {
        work,
        runtime,
        copier: Copier::new(work, MountKind::of(&archive)),
        archive,
        folder,
        name,
        print,
        index: Index::new(""),
        password,
        header_encrypted: false,
        work_folder: None,
        staged: STAGED.to_string(),
    };
    let outcome = editing.run();
    let cleaned = editing.copier.placer.clean_up();
    outcome.and_then(|()| work.noted(&editing.archive, cleaned))
}

impl Editing<'_> {
    fn run(&mut self) -> Result<(), Halt> {
        if !self.listed()? {
            return Ok(());
        }
        let Some(tool) = Tool::for_format(&self.index.format) else {
            self.refuse("read_only", "Archives of this kind open read-only");
            return Ok(());
        };
        let adding = plan::scanned(self.work, None)?.totals().bytes;
        let expected = self.print.size + adding;
        if !self.has_room(expected + adding) {
            return Err(Halt::NoSpace);
        }
        self.work.progress.set_totals(Totals {
            items: self.work.request.edits.len() as u64,
            bytes: adding + expected,
        });
        if let Err(error) = self.made_work_folder() {
            return self.work.noted(&self.archive, Err(error));
        }
        self.work.enter(Phase::Running);
        let mut changes = Changes::default();
        let staged = self.staged_all()?;
        changes.adds = self.answered(tool, staged, &mut changes.removes)?;
        self.edits_by_name(&mut changes);
        if changes.is_empty() || !self.unlocked(tool, &changes)? {
            return Ok(());
        }
        let plan = Plan {
            tool,
            print: self.print,
            output: self.name.to_string_lossy().into_owned(),
            staged: self.staged.clone(),
            changes,
            password: self.password.clone(),
            header_encrypted: self.header_encrypted,
            expected,
        };
        if self.rebuilt(&plan, adding)? {
            self.swapped_in()?;
            self.moved_sources_away();
        }
        Ok(())
    }

    fn refuse(&self, code: &'static str, msg: &str) {
        self.work.problem(&self.archive, code, msg.to_string());
    }

    fn has_room(&self, needed: u64) -> bool {
        let Ok(facts) = rustix::fs::fstatvfs(&self.folder) else {
            return true;
        };
        let free = facts.f_bavail.saturating_mul(facts.f_frsize);
        if free >= needed {
            return true;
        }
        self.refuse(
            "no_space",
            &format!("Rewriting it needs {needed} bytes free; the disk has {free}"),
        );
        false
    }

    fn made_work_folder(&mut self) -> Result<(), ItemError> {
        let temp = self.copier.placer.temp_name(&self.name);
        self.work.journal_temp_folder(&self.folder.path);
        rustix::fs::mkdirat(&self.folder, &temp, Mode::from_raw_mode(PRIVATE_FOLDER))?;
        self.copier.placer.track(&self.folder, &temp);
        let work_folder = self.folder.child(&temp)?;
        let mut number = 1;
        while self.index.node(&self.staged).is_some() {
            number += 1;
            self.staged = format!("{STAGED}-{number}");
        }
        rustix::fs::mkdirat(
            &work_folder,
            self.staged.as_str(),
            Mode::from_raw_mode(PRIVATE_FOLDER),
        )?;
        self.work_folder = Some(work_folder);
        Ok(())
    }

    fn work_folder(&self) -> Result<&Folder, ItemError> {
        self.work_folder
            .as_ref()
            .ok_or(ItemError::Halt(Halt::Canceled))
    }

    fn staged_folder(&self, inner: &str) -> Result<Folder, ItemError> {
        let mut folder = self.work_folder()?.child(OsStr::new(&self.staged))?;
        for part in inner.split('/').filter(|part| !part.is_empty()) {
            match rustix::fs::mkdirat(&folder, part, Mode::from_raw_mode(PRIVATE_FOLDER)) {
                Ok(()) | Err(rustix::io::Errno::EXIST) => {}
                Err(error) => return Err(error.into()),
            }
            folder = folder.child(OsStr::new(part))?;
        }
        Ok(folder)
    }

    fn staged_all(&mut self) -> Result<Vec<Staged>, Halt> {
        let mut staged = Vec::new();
        for edit in self.work.request.edits.clone() {
            self.work.checkpoint()?;
            match edit {
                Edit::Add { sources, into, .. } => {
                    for source in sources {
                        if let Some(top) = self.staged_copy(&source, &into)? {
                            staged.push(top);
                        }
                    }
                }
                Edit::NewFolder(inner) => {
                    let parent = parent_of(&inner).to_string();
                    let made = self.staged_folder(&parent).and_then(|folder| {
                        let name = self.free_name(&folder, &parent, naming_of(&inner))?;
                        rustix::fs::mkdirat(&folder, &name, Mode::from_raw_mode(0o755))?;
                        Ok(joined(&parent, &name.to_string_lossy()))
                    });
                    match made {
                        Ok(inner) => staged.push(Staged {
                            inner,
                            source: None,
                        }),
                        Err(error) => self.work.noted(&self.archive, Err(error))?,
                    }
                }
                Edit::Remove(_) | Edit::Rename { .. } => {}
            }
            self.work.progress.add_item();
        }
        Ok(staged)
    }

    fn staged_copy(&mut self, source: &Path, into: &str) -> Result<Option<Staged>, Halt> {
        if !into.is_empty()
            && !self
                .index
                .node(into)
                .is_some_and(|node| node.kind == NodeKind::Folder)
        {
            self.work.problem(
                source,
                "gone",
                format!("{into} isn't a folder in the archive"),
            );
            return Ok(None);
        }
        let (parent, name) = match Folder::holding(source) {
            Ok(found) => found,
            Err(error) => return self.work.noted(source, Err(error.into())).map(|()| None),
        };
        let target = match self.staged_folder(into) {
            Ok(target) => target,
            Err(error) => return self.work.noted(source, Err(error)).map(|()| None),
        };
        let landing = Landing::new(&target, Building::Shared, Some(ClashAnswer::KeepBoth));
        self.copier.copy_item(&parent, &name, landing)?;
        let landed = std::mem::take(&mut self.copier.landed);
        Ok(landed
            .into_iter()
            .find(|landed| landed.folder == target.path)
            .and_then(|landed| {
                let name = landed.now_at.file_name()?.to_str()?.to_string();
                Some(Staged {
                    inner: joined(into, &name),
                    source: Some(source.to_path_buf()),
                })
            }))
    }

    fn free_name(
        &self,
        staged: &Folder,
        parent: &str,
        wanted: &OsStr,
    ) -> Result<OsString, ItemError> {
        let mut number = 1;
        loop {
            let name = if number == 1 {
                wanted.to_os_string()
            } else {
                placing::numbered(wanted, number)
            };
            let inner = joined(parent, &name.to_string_lossy());
            if self.index.node(&inner).is_none() && staged.stat_of(&name).is_err() {
                return Ok(name);
            }
            number += 1;
        }
    }

    fn answered(
        &self,
        tool: Tool,
        staged: Vec<Staged>,
        removes: &mut Vec<String>,
    ) -> Result<Vec<String>, Halt> {
        let mut clashes = Vec::new();
        for top in &staged {
            if let Some(source) = &top.source {
                self.clashes_of(&top.inner, source, &mut clashes);
            }
        }
        let shown: Vec<Clash> = clashes.iter().map(|(clash, _)| clash.clone()).collect();
        let answers = match self.work.request.on_clash {
            None if !shown.is_empty() => self.work.answer_to(&shown)?,
            answer => Answers::all(answer),
        };
        let mut tops: Vec<String> = staged.into_iter().map(|top| top.inner).collect();
        for (clash, inner) in clashes {
            let Reason::Exists(target) = &clash.reason else {
                continue;
            };
            let answer = answers
                .for_existing(&target.path)
                .unwrap_or(ClashAnswer::KeepBoth);
            let tar_removes = (tool == Tool::Tar).then_some(&mut *removes);
            let outcome = self.settled(&clash, &inner, answer, tar_removes);
            match outcome {
                Ok(Settled::Kept) => {}
                Ok(Settled::Dropped) => tops.retain(|top| *top != inner),
                Ok(Settled::Renamed(renamed)) => {
                    for top in &mut tops {
                        if *top == inner {
                            top.clone_from(&renamed);
                        }
                    }
                }
                Err(error) => self.work.noted(&clash.source.path, Err(error))?,
            }
        }
        Ok(tops)
    }

    fn clashes_of(&self, inner: &str, source: &Path, found: &mut Vec<(Clash, String)>) {
        let Some(existing) = self.index.node(inner) else {
            return;
        };
        let Ok(staged) = self.staged_folder(parent_of(inner)) else {
            return;
        };
        let name = OsStr::new(inner.rsplit('/').next().unwrap_or(inner));
        let Ok(stat) = staged.stat_of(name) else {
            return;
        };
        if existing.kind == NodeKind::Folder && walking::is_folder(&stat) {
            let Ok(children) = staged.child(name).and_then(|folder| folder.names()) else {
                return;
            };
            for child in children {
                let child = child.to_string_lossy();
                self.clashes_of(&joined(inner, &child), &source.join(&*child), found);
            }
            return;
        }
        let target = Side {
            path: self.archive.join(inner),
            kind: match existing.kind {
                NodeKind::Folder => "folder",
                NodeKind::File => "file",
                NodeKind::Link => "link",
                NodeKind::Other => "special",
            },
            size: existing.size.unwrap_or(0),
            modified: i64::try_from(existing.modified_ms / 1000).unwrap_or(0),
        };
        let clash = Clash {
            name: inner.to_string(),
            source: Side::of(source.to_path_buf(), &stat),
            reason: Reason::Exists(target),
        };
        found.push((clash, inner.to_string()));
    }

    fn settled(
        &self,
        clash: &Clash,
        inner: &str,
        answer: ClashAnswer,
        tar_removes: Option<&mut Vec<String>>,
    ) -> Result<Settled, ItemError> {
        let parent = parent_of(inner);
        let staged = self.staged_folder(parent)?;
        let name = OsStr::new(inner.rsplit('/').next().unwrap_or(inner));
        match answer {
            ClashAnswer::Skip => {
                removing::remove_tree(&staged, name, None)?;
                Ok(Settled::Dropped)
            }
            ClashAnswer::Replace if clash.replaceable() => {
                if let Some(removes) = tar_removes {
                    removes.push(inner.to_string());
                }
                Ok(Settled::Kept)
            }
            ClashAnswer::Replace | ClashAnswer::KeepBoth => {
                let free = self.free_name(&staged, parent, name)?;
                rustix::fs::renameat_with(&staged, name, &staged, &free, RenameFlags::NOREPLACE)?;
                Ok(Settled::Renamed(joined(parent, &free.to_string_lossy())))
            }
        }
    }

    fn edits_by_name(&self, changes: &mut Changes) {
        for edit in &self.work.request.edits {
            match edit {
                Edit::Remove(names) => {
                    for name in names {
                        if self.index.node(name).is_some() {
                            changes.removes.push(name.clone());
                        } else {
                            self.gone(name);
                        }
                    }
                }
                Edit::Rename { from, to } => {
                    if self.index.node(from).is_none() {
                        self.gone(from);
                    } else if self.index.node(to).is_some() {
                        self.work.problem(
                            &self.archive.join(to),
                            "exists",
                            format!("{} is already there", naming_of(to).to_string_lossy()),
                        );
                    } else {
                        changes.renames.push((from.clone(), to.clone()));
                    }
                }
                Edit::Add { .. } | Edit::NewFolder(_) => {}
            }
        }
    }

    fn gone(&self, inner: &str) {
        self.work.problem(
            &self.archive.join(inner),
            "gone",
            "It isn't in the archive any more".into(),
        );
    }

    fn call(&self, op: &str, args: Value) -> Option<Call> {
        let called = self.runtime.block_on(async {
            Helper::spawn(LINGERS_AFTER_A_CALL).and_then(|helper| helper.call(op, args))
        });
        match called {
            Ok(call) => Some(call),
            Err(error) => {
                self.refuse("failed", &error.to_string());
                None
            }
        }
    }

    fn followed(
        &self,
        mut call: Call,
        mut noted: impl FnMut(Value),
    ) -> Result<Result<Value, Failure>, Halt> {
        loop {
            if let Err(halt) = self.work.checkpoint() {
                call.helper().kill();
                return Err(halt);
            }
            let reply = self
                .runtime
                .block_on(async { tokio::time::timeout(LOOK_AT_CANCEL_EVERY, call.next()).await });
            match reply {
                Err(_) => {}
                Ok(Reply::Note(note)) => noted(note),
                Ok(Reply::Done(done)) => return Ok(Ok(done)),
                Ok(Reply::Failed(failure)) => return Ok(Err(failure)),
                Ok(Reply::Gone) => {
                    return Ok(Err(Failure {
                        code: "failed".into(),
                        msg: "The archive tool stopped".into(),
                    }));
                }
            }
        }
    }

    fn listed(&mut self) -> Result<bool, Halt> {
        loop {
            let args = json!({"archive": wire_path(&self.archive), "password": self.password});
            let Some(call) = self.call("archives.list", args) else {
                return Ok(false);
            };
            let mut index = Index::new("");
            let outcome = self.followed(call, |note| {
                if index.format.is_empty() {
                    index.format = note["format"].as_str().unwrap_or_default().to_string();
                }
                if let Some(entries) = note["entries"].as_array() {
                    index.add_all(entries);
                }
            })?;
            match outcome {
                Ok(_) => {
                    self.index = index;
                    if self.header_encrypted {
                        self.work.password_taken();
                    }
                    return Ok(true);
                }
                Err(failure) if failure.code == "encrypted" => {
                    self.header_encrypted = true;
                    if !self.asked()? {
                        return Ok(false);
                    }
                }
                Err(failure) => {
                    self.refuse("unreadable", &failure.msg);
                    return Ok(false);
                }
            }
        }
    }

    fn asked(&mut self) -> Result<bool, Halt> {
        self.password = self.work.password(&self.archive)?;
        if self.password.is_none() {
            self.refuse("encrypted", "It needs its password");
        }
        Ok(self.password.is_some())
    }

    fn unlocked(&mut self, tool: Tool, changes: &Changes) -> Result<bool, Halt> {
        let repacks = self.index.format.contains(SEVEN_ZIP_FORMAT) || !changes.adds.is_empty();
        if tool != Tool::SevenZip || !self.index.encrypted || !repacks || self.header_encrypted {
            return Ok(true);
        }
        let Some(entry) = self.index.smallest_encrypted() else {
            return Ok(true);
        };
        loop {
            if self.password.is_none() && !self.asked()? {
                return Ok(false);
            }
            let checked = self
                .work_folder
                .as_ref()
                .map(|folder| folder.path.join(CHECKED));
            let Some(checked) = checked else {
                return Ok(false);
            };
            if std::fs::create_dir(&checked).is_err() && !checked.is_dir() {
                return Ok(false);
            }
            let args = json!({
                "archive": wire_path(&self.archive),
                "into": wire_path(&checked),
                "picks": [entry],
                "strip": parent_of(&entry),
                "limit": u64::MAX,
                "password": self.password,
            });
            let Some(call) = self.call("archives.extract", args) else {
                return Ok(false);
            };
            match self.followed(call, |_| {})? {
                Ok(_) => {
                    self.work.password_taken();
                    return Ok(true);
                }
                Err(failure) if failure.code == "encrypted" => self.password = None,
                Err(failure) => {
                    self.refuse("unreadable", &failure.msg);
                    return Ok(false);
                }
            }
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "a fraction of the expected size, between 0 and 1"
    )]
    fn rebuilt(&self, plan: &Plan, adding: u64) -> Result<bool, Halt> {
        let Some(work_folder) = self.work_folder.as_ref() else {
            return Ok(false);
        };
        let args = rebuild::wire_args(&self.archive, &work_folder.path, plan);
        let Some(call) = self.call("archives.rebuild", args) else {
            return Ok(false);
        };
        let expected = plan.expected as f64;
        let progress = &self.work.progress;
        let outcome = self.followed(call, |note| {
            let fraction = note["fraction"].as_f64().unwrap_or(0.0).clamp(0.0, 1.0);
            let bytes = adding + (fraction * expected) as u64;
            progress.settle(Totals { items: 0, bytes });
        })?;
        match outcome {
            Ok(_) => Ok(true),
            Err(failure) if failure.code == "no_space" => Err(Halt::NoSpace),
            Err(failure) => {
                let code = match failure.code.as_str() {
                    "changed" => "changed",
                    "encrypted" => "encrypted",
                    "missing" => "missing",
                    _ => "failed",
                };
                self.refuse(code, &failure.msg);
                Ok(false)
            }
        }
    }

    fn swapped_in(&self) -> Result<(), Halt> {
        let outcome = self.exchanged();
        self.work.noted(&self.archive, outcome)
    }

    fn exchanged(&self) -> Result<(), ItemError> {
        let work_folder = self.work_folder()?;
        let output = self.name.as_os_str();
        let built = File::options()
            .read(true)
            .custom_flags(OFlags::NOFOLLOW.bits().cast_signed())
            .open(work_folder.path_of(output))?;
        let old = File::options()
            .read(true)
            .custom_flags(OFlags::NOFOLLOW.bits().cast_signed())
            .open(&self.archive)?;
        let old_stat = rustix::fs::fstat(&old)?;
        metadata::copy_metadata(old.as_fd(), &old_stat, built.as_fd())?;
        built.sync_all()?;
        drop((built, old));
        rustix::fs::renameat_with(
            work_folder,
            output,
            &self.folder,
            &self.name,
            RenameFlags::EXCHANGE,
        )?;
        let swapped_out = work_folder.stat_of(output).map(|stat| Print::of(&stat));
        if swapped_out.ok() != Some(self.print) {
            rustix::fs::renameat_with(
                work_folder,
                output,
                &self.folder,
                &self.name,
                RenameFlags::EXCHANGE,
            )?;
            self.refuse(
                "changed",
                "It changed while it was being rewritten, so it was left as it was",
            );
            return Ok(());
        }
        rustix::fs::fsync(&self.folder)?;
        if let (Some(password), Ok(identity)) = (&self.password, Identity::of_file(&self.archive)) {
            self.work.unlocked.keep(identity, password);
        }
        let print = Fingerprint::read(&self.archive)?;
        self.work.undoable(Undoable::Placed {
            now_at: self.archive.clone(),
            came_from: self.archive.clone(),
            print,
        });
        if let Some(trashed) = placing::put_away_replaced(work_folder, output, &self.archive)? {
            self.work.undoable(Undoable::Trashed(trashed));
        }
        Ok(())
    }

    fn moved_sources_away(&self) {
        let mounts = trash::mount_table();
        for edit in &self.work.request.edits {
            let Edit::Add {
                sources,
                moving: true,
                ..
            } = edit
            else {
                continue;
            };
            for source in sources {
                let trashed = trash::usable_place(source, &mounts)
                    .and_then(|place| trash::trashed(source, &place));
                match trashed {
                    Ok(trashed) => self.work.undoable(Undoable::Trashed(trashed)),
                    Err(error) => self.work.problem(
                        source,
                        "left_in_both",
                        format!("It went into the archive but stays here too: {error}"),
                    ),
                }
            }
        }
    }
}

enum Settled {
    Kept,
    Dropped,
    Renamed(String),
}

fn naming_of(inner: &str) -> &OsStr {
    OsStr::new(inner.rsplit('/').next().unwrap_or(inner))
}
