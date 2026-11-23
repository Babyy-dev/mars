use std::os::fd::{BorrowedFd, OwnedFd};

use rustix::io::Errno;

use super::walking::{Folder, Identity};

const SYNCED_ONE_BY_ONE: usize = 64;

#[derive(Debug, Default)]
pub(super) struct Durable {
    files: usize,
    folders: Vec<(Identity, OwnedFd)>,
    whole_device: bool,
}

impl Durable {
    pub(super) fn file_written(&mut self, file: BorrowedFd<'_>) -> Result<(), Errno> {
        self.files += 1;
        if self.files > SYNCED_ONE_BY_ONE {
            self.sync_whole_device();
        }
        if self.whole_device {
            return Ok(());
        }
        rustix::fs::fsync(file)
    }

    pub(super) fn folder_changed(&mut self, folder: &Folder) -> Result<(), Errno> {
        if self.whole_device {
            return Ok(());
        }
        let identity = Identity::of(&folder.stat()?);
        if self.folders.iter().any(|(known, _)| *known == identity) {
            return Ok(());
        }
        if self.folders.len() == SYNCED_ONE_BY_ONE {
            self.sync_whole_device();
            return Ok(());
        }
        let held = rustix::io::fcntl_dupfd_cloexec(folder, 0)?;
        self.folders.push((identity, held));
        Ok(())
    }

    pub(super) fn finish(self, into: &Folder) -> Result<(), Errno> {
        if self.whole_device {
            return rustix::fs::syncfs(into);
        }
        for (_, folder) in &self.folders {
            rustix::fs::fsync(folder)?;
        }
        Ok(())
    }

    fn sync_whole_device(&mut self) {
        self.whole_device = true;
        self.folders.clear();
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::fd::AsFd;

    use super::*;

    #[test]
    fn small_items_sync_each_file_and_folder_and_big_ones_the_whole_device() {
        let root =
            std::env::temp_dir().join(format!("mars-fileops-{}-durable", std::process::id()));
        fs::create_dir_all(root.join("inner")).unwrap();
        let file = fs::File::create(root.join("inner/a")).unwrap();
        let folder = Folder::open(&root).unwrap();
        let inner = Folder::open(&root.join("inner")).unwrap();

        let mut small = Durable::default();
        small.file_written(file.as_fd()).unwrap();
        small.folder_changed(&inner).unwrap();
        small.folder_changed(&folder).unwrap();
        small.folder_changed(&folder).unwrap();
        assert_eq!(small.folders.len(), 2);
        assert!(!small.whole_device);
        small.finish(&folder).unwrap();

        let mut big = Durable::default();
        big.folder_changed(&folder).unwrap();
        for _ in 0..=SYNCED_ONE_BY_ONE {
            big.file_written(file.as_fd()).unwrap();
        }
        assert!(big.whole_device);
        assert!(big.folders.is_empty());
        big.folder_changed(&inner).unwrap();
        assert!(big.folders.is_empty());
        big.finish(&folder).unwrap();
        fs::remove_dir_all(&root).unwrap();
    }
}
