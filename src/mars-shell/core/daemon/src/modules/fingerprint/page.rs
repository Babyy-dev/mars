use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tokio::task;

use super::admin_prompts::{self, AdminPrompts};
use super::choices;
use super::enrol::Enrol;
use super::enrol_statuses::ScanType;
use super::fprintd::{self, Presence};
use super::prints::{MOST, Prints, Slot};
use super::reader::{self, Listing};
use crate::modules::theme::trial::SettingsFiles;
use crate::util::accounts;
use crate::util::objmgr;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ReaderState {
    Ready,
    NoDriver,
    #[default]
    None,
    NotInstalled,
}

impl ReaderState {
    fn as_str(self) -> &'static str {
        match self {
            ReaderState::Ready => "ready",
            ReaderState::NoDriver => "no-driver",
            ReaderState::None => "none",
            ReaderState::NotInstalled => "not-installed",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct PageFacts {
    pub(super) reader: ReaderState,
    pub(super) maker: Option<String>,
    pub(super) scan: Option<ScanType>,
    pub(super) touches: Option<u32>,
    pub(super) owner: String,
    pub(super) prints: Prints,
    pub(super) prints_listed: bool,
    pub(super) unlock: bool,
    pub(super) admin: AdminPrompts,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Changing {
    pub(super) unlock: bool,
    pub(super) admin_prompts: bool,
}

impl Changing {
    #[must_use]
    pub(super) fn any(self) -> bool {
        self.unlock || self.admin_prompts
    }

    fn names(self) -> Vec<&'static str> {
        [
            (self.unlock, "unlock"),
            (self.admin_prompts, "admin_prompts"),
        ]
        .into_iter()
        .filter_map(|(changing, name)| changing.then_some(name))
        .collect()
    }
}

pub(super) struct PageView<'view> {
    pub(super) listing: Listing,
    pub(super) facts: Option<&'view PageFacts>,
    pub(super) enrol: Option<&'view Enrol>,
    pub(super) changing: Changing,
    pub(super) removing: &'view [Slot],
}

impl PageView<'_> {
    #[must_use]
    pub(super) fn to_json(&self) -> Value {
        let unread = PageFacts::default();
        let facts = self.facts.unwrap_or(&unread);
        let reader = if self.listing.listed() {
            facts.reader
        } else {
            ReaderState::None
        };
        let removing: Vec<&str> = self.removing.iter().map(|slot| slot.name()).collect();
        json!({
            "read": self.facts.is_some(),
            "reader": reader.as_str(),
            "usb": self.listing.usb.map(|usb| usb.to_string()),
            "maker": facts.maker,
            "scan": facts.scan.map(ScanType::as_str),
            "touches": facts.touches,
            "owner": facts.owner,
            "prints": facts.prints.to_json(),
            "most": MOST,
            "suggestions": facts.prints.suggestions(),
            "unlock": facts.unlock,
            "admin_prompts": facts.admin.on,
            "admin_prompts_unavailable": facts.admin.unavailable,
            "changing": self.changing.names(),
            "removing": removing,
            "enrol": self.enrol.map_or(Value::Null, |enrol| enrol.to_json(&facts.prints)),
        })
    }
}

struct LocalFacts {
    maker: Option<String>,
    owner: String,
    unlock: bool,
    names: BTreeMap<String, String>,
    admin: AdminPrompts,
}

impl LocalFacts {
    fn read(root: &Path, files: &SettingsFiles, listing: Listing) -> LocalFacts {
        let choices = choices::read(files);
        LocalFacts {
            maker: listing.usb.and_then(|usb| reader::maker(root, usb)),
            owner: accounts::shown_name(root, rustix::process::getuid().as_raw())
                .unwrap_or_default(),
            unlock: choices.unlock,
            names: choices.names,
            admin: admin_prompts::read(root),
        }
    }
}

struct DeviceFacts {
    reader: ReaderState,
    scan: Option<ScanType>,
    touches: Option<u32>,
    enrolled: Option<Vec<String>>,
}

impl DeviceFacts {
    fn of(reader: ReaderState) -> DeviceFacts {
        DeviceFacts {
            reader,
            scan: None,
            touches: None,
            enrolled: None,
        }
    }
}

pub(super) async fn read(root: PathBuf, files: SettingsFiles, listing: Listing) -> PageFacts {
    let local = task::spawn_blocking(move || LocalFacts::read(&root, &files, listing))
        .await
        .expect("reading the fingerprint page's files doesn't panic");
    let device = if listing.listed() {
        device_facts().await
    } else {
        DeviceFacts::of(ReaderState::None)
    };
    PageFacts {
        reader: device.reader,
        maker: local.maker,
        scan: device.scan,
        touches: device.touches,
        owner: local.owner,
        prints: Prints::new(device.enrolled.as_deref().unwrap_or_default(), local.names),
        prints_listed: device.enrolled.is_some(),
        unlock: local.unlock,
        admin: local.admin,
    }
}

async fn device_facts() -> DeviceFacts {
    let connection = match objmgr::system_bus().await {
        Ok(connection) => connection,
        Err(error) => {
            log::warn!("fingerprint: no system bus for fprintd ({error})");
            return DeviceFacts::of(ReaderState::NotInstalled);
        }
    };
    let device = match fprintd::device(&connection).await {
        Ok(Presence::Ready(device)) => device,
        Ok(Presence::NoDriver) => return DeviceFacts::of(ReaderState::NoDriver),
        Ok(Presence::NotInstalled) => return DeviceFacts::of(ReaderState::NotInstalled),
        Err(error) => {
            log::warn!("fingerprint: fprintd named no reader: {error}");
            return DeviceFacts::of(ReaderState::NoDriver);
        }
    };
    let enrolled = device
        .enrolled()
        .await
        .inspect_err(|error| log::warn!("fingerprint: fprintd listed no fingerprints: {error}"))
        .ok();
    DeviceFacts {
        reader: ReaderState::Ready,
        scan: device
            .scan_type()
            .await
            .ok()
            .map(|scan_type| ScanType::from_fprintd(&scan_type)),
        touches: device.enroll_touches().await,
        enrolled,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unread_page_shows_no_rows_and_no_reader() {
        let view = PageView {
            listing: Listing::default(),
            facts: None,
            enrol: None,
            changing: Changing::default(),
            removing: &[],
        };
        let shown = view.to_json();
        assert_eq!(shown["read"], false);
        assert_eq!(shown["reader"], "none");
        assert_eq!(shown["prints"], json!([]));
        assert_eq!(shown["most"], 10);
        assert_eq!(shown["enrol"], Value::Null);
        assert_eq!(shown["changing"], json!([]));
        let both = Changing {
            unlock: true,
            admin_prompts: true,
        };
        assert_eq!(both.names(), ["unlock", "admin_prompts"]);
        assert_eq!(shown["suggestions"].as_array().unwrap().len(), 10);
    }
}
