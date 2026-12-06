use std::fs;
use std::io;
use std::path::Path;

use rustix::fs::inotify;

use crate::path_watch::PathWatch;

const AP_CLAIM: &str = "/run/mars-ap";
const GROUP_KIND: &str = "link";

pub(crate) struct ClaimWatch {
    claim: PathWatch,
    held_by_another_at_give_up: bool,
}

impl ClaimWatch {
    pub(crate) fn open(held_by_another_at_give_up: bool) -> io::Result<Self> {
        Ok(Self {
            claim: PathWatch::on(Path::new(AP_CLAIM), inotify::WatchFlags::MODIFY)?,
            held_by_another_at_give_up,
        })
    }

    pub(crate) async fn freed(&self) -> io::Result<()> {
        if self.held_by_another_at_give_up && claim()?.is_empty() {
            return Ok(());
        }
        loop {
            self.claim.changed().await?;
            if claim()?.is_empty() {
                return Ok(());
            }
        }
    }
}

pub(crate) fn held_by_another(user: &str) -> bool {
    let Ok(holder) = claim() else {
        return false;
    };
    !holder.is_empty() && holder != format!("{GROUP_KIND} {user}")
}

fn claim() -> io::Result<String> {
    match fs::read_to_string(AP_CLAIM) {
        Ok(holder) => Ok(holder.trim().to_owned()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(error),
    }
}
