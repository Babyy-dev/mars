use std::fs;
use std::fs::File;
use std::io;
use std::io::Read;
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::path::{Path, PathBuf};

use rustix::event::{self, PollFd, PollFlags};
use rustix::fs::inotify::{self, CreateFlags, WatchFlags};
use rustix::io::Errno;
use thiserror::Error;

use super::desc::{self, DamagedDesc, Span, TextPool};

pub(super) const LOCAL_FOLDER: &str = "local";
pub(crate) const PACMAN_LOCK_FILE: &str = "db.lck";
const DESC_FILE: &str = "desc";
const DEPENDENCY_REASON: u64 = 1;
const EVENT_BUFFER_BYTES: usize = 4096;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum InstallReason {
    Explicit,
    Dependency,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct LocalPackage<'db> {
    pub(crate) name: &'db str,
    pub(crate) version: &'db str,
    pub(crate) installed_size: u64,
    pub(crate) reason: InstallReason,
}

struct LocalRecord {
    name: Span,
    version: Span,
    installed_size: u64,
    reason: InstallReason,
}

#[derive(Debug, Error)]
pub(crate) enum LocalDbError {
    #[error("reading {}: {source}", path.display())]
    Read { path: PathBuf, source: io::Error },
    #[error("{}: {source}", path.display())]
    Damaged { path: PathBuf, source: DamagedDesc },
}

#[derive(Default)]
pub(crate) struct LocalDb {
    text: TextPool,
    records: Vec<LocalRecord>,
}

impl LocalDb {
    pub(crate) fn read(folder: &Path) -> Result<LocalDb, LocalDbError> {
        let read_failed = |source| LocalDbError::Read {
            path: folder.to_owned(),
            source,
        };
        let mut db = LocalDb::default();
        let mut desc_path = folder.to_path_buf();
        let mut desc_bytes = Vec::new();
        for entry in fs::read_dir(folder).map_err(read_failed)? {
            let entry = entry.map_err(read_failed)?;
            if !entry.file_type().map_err(read_failed)?.is_dir() {
                continue;
            }
            desc_path.push(entry.file_name());
            desc_path.push(DESC_FILE);
            let added = db.add_package(&desc_path, &mut desc_bytes);
            desc_path.pop();
            desc_path.pop();
            added?;
        }
        let text = &db.text;
        db.records
            .sort_unstable_by(|left, right| text.text(left.name).cmp(text.text(right.name)));
        db.text.shrink_to_fit();
        Ok(db)
    }

    fn add_package(
        &mut self,
        desc_path: &Path,
        desc_bytes: &mut Vec<u8>,
    ) -> Result<(), LocalDbError> {
        desc_bytes.clear();
        let read = File::open(desc_path).and_then(|mut file| file.read_to_end(desc_bytes));
        match read {
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(source) => {
                return Err(LocalDbError::Read {
                    path: desc_path.to_owned(),
                    source,
                });
            }
        }
        let desc = String::from_utf8_lossy(desc_bytes);
        let record =
            local_record(&desc, &mut self.text).map_err(|source| LocalDbError::Damaged {
                path: desc_path.to_owned(),
                source,
            })?;
        self.records.push(record);
        Ok(())
    }

    #[must_use]
    pub(crate) fn package(&self, name: &str) -> Option<LocalPackage<'_>> {
        let index = self
            .records
            .binary_search_by(|record| self.text.text(record.name).cmp(name))
            .ok()?;
        Some(self.view(&self.records[index]))
    }

    pub(crate) fn packages(&self) -> impl Iterator<Item = LocalPackage<'_>> {
        self.records.iter().map(|record| self.view(record))
    }

    fn view(&self, record: &LocalRecord) -> LocalPackage<'_> {
        LocalPackage {
            name: self.text.text(record.name),
            version: self.text.text(record.version),
            installed_size: record.installed_size,
            reason: record.reason,
        }
    }
}

fn local_record(desc: &str, text: &mut TextPool) -> Result<LocalRecord, DamagedDesc> {
    let mut name = None;
    let mut version = None;
    let mut installed_size = 0;
    let mut reason = InstallReason::Explicit;
    for section in desc::sections(desc) {
        match section.key {
            "NAME" => name = Some(text.keep(section.value)),
            "VERSION" => version = Some(text.keep(section.value)),
            "SIZE" => installed_size = section.number()?,
            "REASON" if section.number()? == DEPENDENCY_REASON => {
                reason = InstallReason::Dependency;
            }
            _ => {}
        }
    }
    Ok(LocalRecord {
        name: name.ok_or_else(|| desc::missing("NAME"))?,
        version: version.ok_or_else(|| desc::missing("VERSION"))?,
        installed_size,
        reason,
    })
}

pub(crate) struct TransactionWatch {
    inotify: OwnedFd,
}

impl TransactionWatch {
    pub(crate) fn start(db_folder: &Path) -> io::Result<TransactionWatch> {
        let inotify = inotify::init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK)?;
        inotify::add_watch(&inotify, db_folder, WatchFlags::DELETE)?;
        Ok(TransactionWatch { inotify })
    }

    pub(crate) fn wait_for_transaction_end(&self) -> io::Result<()> {
        let mut events = [MaybeUninit::<u8>::uninit(); EVENT_BUFFER_BYTES];
        loop {
            match event::poll(&mut [PollFd::new(&self.inotify, PollFlags::IN)], None) {
                Ok(_) | Err(Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
            if self.lock_was_removed(&mut events)? {
                return Ok(());
            }
        }
    }

    fn lock_was_removed(&self, events: &mut [MaybeUninit<u8>]) -> io::Result<bool> {
        let mut reader = inotify::Reader::new(&self.inotify, events);
        let mut removed = false;
        loop {
            match reader.next() {
                Ok(event) => {
                    removed |= event
                        .file_name()
                        .is_some_and(|name| name.to_bytes() == PACMAN_LOCK_FILE.as_bytes());
                }
                Err(Errno::AGAIN) => return Ok(removed),
                Err(error) => return Err(error.into()),
            }
        }
    }
}

impl AsFd for TransactionWatch {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.inotify.as_fd()
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::env;
    use std::process;

    use super::*;

    pub(crate) const FIREFOX_DESC: &str = "%NAME%\nfirefox\n\n%VERSION%\n145.0-1\n\n\
        %BUILDDATE%\n1794117838\n\n%PACKAGER%\nAlice <alice@example.org>\n\n\
        %SIZE%\n250000000\n\n%PROVIDES%\nwebbrowser\n\n";
    pub(crate) const FOREIGN_DESC: &str = "%NAME%\nlocalsend-bin\n\n%VERSION%\n1.17.0-1\n\n\
        %BUILDDATE%\n1794117000\n\n%PACKAGER%\nUnknown Packager\n\n%REASON%\n1\n\n";

    pub(crate) fn local_db_folder(test: &str, descs: &[(&str, &str)]) -> PathBuf {
        let folder = env::temp_dir().join(format!("mars-store-local-{}-{test}", process::id()));
        if folder.exists() {
            fs::remove_dir_all(&folder).unwrap();
        }
        for (entry, desc) in descs {
            fs::create_dir_all(folder.join(entry)).unwrap();
            fs::write(folder.join(entry).join(DESC_FILE), desc).unwrap();
        }
        fs::write(folder.join("ALPM_DB_VERSION"), "9\n").unwrap();
        folder
    }

    #[test]
    fn reads_packages_by_name_and_skips_half_written_entries() {
        let folder = local_db_folder(
            "read",
            &[
                ("localsend-bin-1.17.0-1", FOREIGN_DESC),
                ("firefox-145.0-1", FIREFOX_DESC),
            ],
        );
        fs::create_dir_all(folder.join("half-written-1.0-1")).unwrap();
        let db = LocalDb::read(&folder).unwrap();
        fs::remove_dir_all(&folder).unwrap();

        let names: Vec<&str> = db.packages().map(|package| package.name).collect();
        assert_eq!(names, ["firefox", "localsend-bin"]);
        let firefox = db.package("firefox").unwrap();
        assert_eq!(firefox.version, "145.0-1");
        assert_eq!(firefox.installed_size, 250_000_000);
        assert_eq!(firefox.reason, InstallReason::Explicit);
        let foreign = db.package("localsend-bin").unwrap();
        assert_eq!(foreign.reason, InstallReason::Dependency);
        assert_eq!(foreign.installed_size, 0);
        assert!(db.package("chromium").is_none());
    }

    #[test]
    fn a_desc_without_a_version_is_reported_with_its_path() {
        let folder = local_db_folder("damaged", &[("broken-1-1", "%NAME%\nbroken\n\n")]);
        let error = LocalDb::read(&folder).err().unwrap();
        fs::remove_dir_all(&folder).unwrap();
        let message = error.to_string();
        assert!(message.contains("broken-1-1/desc"), "{message}");
        assert!(message.contains("%VERSION%"), "{message}");
    }
}
