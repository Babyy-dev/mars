use std::ffi::c_long;
use std::fs;
use std::io;
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};

use rustix::fs::{Mode, OFlags};
use rustix::io::Errno;
use tokio::io::unix::AsyncFd;

use crate::util::readable_fd;

const INPUT_CLASS: &str = "sys/class/input";
const INPUT_NODES: &str = "dev/input";
const EVENT_NODE_PREFIX: &str = "event";
const SWITCHES_FILE: &str = "device/capabilities/sw";
const SW_LID_BIT: u64 = 1;
const EV_SW: u16 = 0x05;
const SW_LID: u16 = 0x00;
const TIME_BYTES: usize = 2 * size_of::<c_long>();
const RECORD_BYTES: usize = TIME_BYTES + 8;
const RECORDS_PER_READ: usize = 64;

pub(super) struct LidSwitch {
    events: AsyncFd<OwnedFd>,
}

impl LidSwitch {
    #[must_use]
    pub(super) fn open(root: &Path) -> Option<LidSwitch> {
        let node = lid_switch_node(root)?;
        let opened = rustix::fs::open(
            &node,
            OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(io::Error::from)
        .and_then(readable_fd);
        match opened {
            Ok(events) => Some(LidSwitch { events }),
            Err(error) => {
                log::info!(
                    "fingerprint: not following the lid at {}: {error}",
                    node.display()
                );
                None
            }
        }
    }

    pub(super) async fn shut_changed(&self) -> io::Result<bool> {
        let mut bytes = [0u8; RECORD_BYTES * RECORDS_PER_READ];
        loop {
            let mut guard = self.events.readable().await?;
            match rustix::io::read(guard.get_inner(), &mut bytes[..]) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(read) => {
                    if let Some(shut) = last_lid_state(&bytes[..read]) {
                        return Ok(shut);
                    }
                }
                Err(Errno::AGAIN) => guard.clear_ready(),
                Err(Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
        }
    }
}

fn lid_switch_node(root: &Path) -> Option<PathBuf> {
    let mut nodes: Vec<String> = fs::read_dir(root.join(INPUT_CLASS))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.starts_with(EVENT_NODE_PREFIX))
        .collect();
    nodes.sort();
    let node = nodes.into_iter().find(|name| {
        fs::read_to_string(root.join(INPUT_CLASS).join(name).join(SWITCHES_FILE))
            .is_ok_and(|switches| reports_the_lid(&switches))
    })?;
    Some(root.join(INPUT_NODES).join(node))
}

fn reports_the_lid(switches: &str) -> bool {
    switches
        .split_whitespace()
        .next_back()
        .and_then(|lowest| u64::from_str_radix(lowest, 16).ok())
        .is_some_and(|bits| bits & SW_LID_BIT != 0)
}

fn last_lid_state(records: &[u8]) -> Option<bool> {
    records.chunks_exact(RECORD_BYTES).rev().find_map(|record| {
        let field = &record[TIME_BYTES..];
        let kind = u16::from_ne_bytes([field[0], field[1]]);
        let code = u16::from_ne_bytes([field[2], field[3]]);
        let value = i32::from_ne_bytes([field[4], field[5], field[6], field[7]]);
        (kind == EV_SW && code == SW_LID).then_some(value != 0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(kind: u16, code: u16, value: i32) -> Vec<u8> {
        let mut bytes = vec![0u8; TIME_BYTES];
        bytes.extend_from_slice(&kind.to_ne_bytes());
        bytes.extend_from_slice(&code.to_ne_bytes());
        bytes.extend_from_slice(&value.to_ne_bytes());
        bytes
    }

    #[test]
    fn the_last_lid_record_of_a_read_wins_and_others_are_skipped() {
        let mut read = record(EV_SW, SW_LID, 1);
        read.extend(record(0, 0, 0));
        read.extend(record(EV_SW, SW_LID, 0));
        read.extend(record(EV_SW, 0x05, 1));
        assert_eq!(last_lid_state(&read), Some(false));
        assert_eq!(last_lid_state(&record(EV_SW, SW_LID, 1)), Some(true));
        assert_eq!(last_lid_state(&record(0x01, SW_LID, 1)), None);
    }

    #[test]
    fn the_lid_bit_is_the_lowest_of_the_last_word() {
        assert!(reports_the_lid("1\n"));
        assert!(reports_the_lid("10 0 1\n"));
        assert!(!reports_the_lid("1 0\n"));
        assert!(!reports_the_lid("\n"));
    }
}
