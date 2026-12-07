use std::collections::HashSet;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use serde_json::{Value, json};

use crate::util::sysfs;
use crate::util::uevent::Uevent;

const USB_DEVICES: &str = "sys/bus/usb/devices";
const KNOWN_READERS: &str = "usr/lib/udev/hwdb.d/60-autosuspend-fingerprint-reader.hwdb";
const MAKER_FILE: &str = "manufacturer";
const VENDOR_FILE: &str = "idVendor";
const PRODUCT_FILE: &str = "idProduct";
const SUPPORTED_HEADING: &str = "# Supported by";
const UNSUPPORTED_HEADING: &str = "# Known unsupported devices";
const MATCH_PREFIX: &str = "usb:v";
const PRODUCT_MARK: char = 'p';
const HEX_DIGITS: usize = 4;
const HEX: u32 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct UsbId {
    vendor: u16,
    product: u16,
}

impl fmt::Display for UsbId {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{:04x}:{:04x}", self.vendor, self.product)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ReaderKind {
    #[default]
    None,
    Supported,
    Unsupported,
}

impl ReaderKind {
    fn as_str(self) -> &'static str {
        match self {
            ReaderKind::None => "none",
            ReaderKind::Supported => "supported",
            ReaderKind::Unsupported => "unsupported",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Listing {
    pub(super) kind: ReaderKind,
    pub(super) usb: Option<UsbId>,
}

impl Listing {
    #[must_use]
    pub(super) fn listed(self) -> bool {
        self.kind != ReaderKind::None
    }

    #[must_use]
    pub(super) fn confirmed(self, by: Option<Confirming>) -> Listing {
        match by {
            Some(Confirming { usb, serves: true }) => Listing {
                kind: ReaderKind::Supported,
                usb: Some(usb),
            },
            Some(Confirming { serves: false, .. }) | None => self,
        }
    }

    #[must_use]
    pub(super) fn to_json(self) -> Value {
        json!({
            "reader": self.kind.as_str(),
            "usb": self.usb.map(|usb| usb.to_string()),
            "listed": self.listed(),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Confirming {
    pub(super) usb: UsbId,
    pub(super) serves: bool,
}

impl Confirming {
    #[must_use]
    pub(super) fn asked(usb: UsbId) -> Confirming {
        Confirming { usb, serves: false }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct KnownReaders {
    modified: Option<SystemTime>,
    supported: HashSet<UsbId>,
    unsupported: HashSet<UsbId>,
}

pub(super) struct Scan {
    pub(super) listing: Listing,
    pub(super) unconfirmed: Option<UsbId>,
    pub(super) known: Arc<KnownReaders>,
}

impl KnownReaders {
    fn parse(hwdb: &str) -> KnownReaders {
        let mut known = KnownReaders::default();
        let mut kind = ReaderKind::None;
        for line in hwdb.lines() {
            if line.starts_with(SUPPORTED_HEADING) {
                kind = ReaderKind::Supported;
            } else if line.starts_with(UNSUPPORTED_HEADING) {
                kind = ReaderKind::Unsupported;
            } else if let Some(usb) = matched_id(line) {
                match kind {
                    ReaderKind::Supported => known.supported.insert(usb),
                    ReaderKind::Unsupported => known.unsupported.insert(usb),
                    ReaderKind::None => false,
                };
            }
        }
        known
    }

    fn kind_of(&self, usb: UsbId) -> ReaderKind {
        if self.supported.contains(&usb) {
            ReaderKind::Supported
        } else if self.unsupported.contains(&usb) {
            ReaderKind::Unsupported
        } else {
            ReaderKind::None
        }
    }
}

fn matched_id(line: &str) -> Option<UsbId> {
    let ids = line.strip_prefix(MATCH_PREFIX)?;
    let (vendor, rest) = ids.split_at_checked(HEX_DIGITS)?;
    let product = rest.strip_prefix(PRODUCT_MARK)?.get(..HEX_DIGITS)?;
    Some(UsbId {
        vendor: u16::from_str_radix(vendor, HEX).ok()?,
        product: u16::from_str_radix(product, HEX).ok()?,
    })
}

fn hex_file(path: &Path) -> Option<u16> {
    u16::from_str_radix(fs::read_to_string(path).ok()?.trim(), HEX).ok()
}

struct Plugged {
    folder: PathBuf,
    usb: UsbId,
}

fn plugged_in(root: &Path) -> Vec<Plugged> {
    let mut folders: Vec<PathBuf> = fs::read_dir(root.join(USB_DEVICES))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    folders.sort();
    folders
        .into_iter()
        .filter_map(|folder| {
            let usb = UsbId {
                vendor: hex_file(&folder.join(VENDOR_FILE))?,
                product: hex_file(&folder.join(PRODUCT_FILE))?,
            };
            Some(Plugged { folder, usb })
        })
        .collect()
}

fn known_readers(root: &Path, kept: Option<Arc<KnownReaders>>) -> Arc<KnownReaders> {
    let hwdb = root.join(KNOWN_READERS);
    let modified = fs::metadata(&hwdb).and_then(|file| file.modified()).ok();
    if let Some(kept) = kept.filter(|kept| kept.modified == modified) {
        return kept;
    }
    let mut known = KnownReaders::parse(&fs::read_to_string(&hwdb).unwrap_or_default());
    known.modified = modified;
    Arc::new(known)
}

#[must_use]
pub(super) fn scan(root: &Path, kept: Option<Arc<KnownReaders>>) -> Scan {
    let known = known_readers(root, kept);
    let plugged = plugged_in(root);
    let listing = [ReaderKind::Supported, ReaderKind::Unsupported]
        .into_iter()
        .find_map(|wanted| {
            let found = plugged
                .iter()
                .find(|plugged| known.kind_of(plugged.usb) == wanted)?;
            Some(Listing {
                kind: wanted,
                usb: Some(found.usb),
            })
        })
        .unwrap_or_default();
    let unconfirmed = match listing.kind {
        ReaderKind::Unsupported => listing.usb,
        ReaderKind::Supported | ReaderKind::None => None,
    };
    Scan {
        listing,
        unconfirmed,
        known,
    }
}

#[must_use]
pub(super) fn maker(root: &Path, usb: UsbId) -> Option<String> {
    let plugged = plugged_in(root)
        .into_iter()
        .find(|plugged| plugged.usb == usb)?;
    sysfs::text(&plugged.folder.join(MAKER_FILE)).filter(|maker| !maker.is_empty())
}

#[must_use]
pub(super) fn is_usb_device_change(uevent: &Uevent) -> bool {
    uevent.field("SUBSYSTEM") == Some("usb")
        && uevent.field("DEVTYPE") == Some("usb_device")
        && matches!(uevent.field("ACTION"), Some("add" | "remove"))
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::process;

    use super::*;

    const HWDB: &str = "# This file is part of systemd.\n\
        usb:v9999p9999*\n\
        \n\
        # Supported by libfprint driver egismoc\n\
        usb:v1C7Ap0582*\n\
        usb:v1c7ap05a1*\n\
         ID_AUTOSUSPEND=1\n\
        \n\
        # Known unsupported devices\n\
        usb:v1C7Ap05A5*\n\
         ID_AUTOSUSPEND=1\n";

    fn id(vendor: u16, product: u16) -> UsbId {
        UsbId { vendor, product }
    }

    fn sysroot(case: &str, devices: &[(&str, &str, &str)]) -> PathBuf {
        let root = env::temp_dir().join(format!("mars-fingerprint-{case}-{}", process::id()));
        fs::remove_dir_all(&root).ok();
        let hwdb = root.join(KNOWN_READERS);
        fs::create_dir_all(hwdb.parent().unwrap()).unwrap();
        fs::write(&hwdb, HWDB).unwrap();
        for (name, vendor, product) in devices {
            let device = root.join(USB_DEVICES).join(name);
            fs::create_dir_all(&device).unwrap();
            fs::write(device.join(VENDOR_FILE), format!("{vendor}\n")).unwrap();
            fs::write(device.join(PRODUCT_FILE), format!("{product}\n")).unwrap();
        }
        root
    }

    #[test]
    fn both_sections_are_read_in_either_hex_case_and_lines_before_them_are_neither() {
        let known = KnownReaders::parse(HWDB);
        assert_eq!(known.kind_of(id(0x1c7a, 0x0582)), ReaderKind::Supported);
        assert_eq!(known.kind_of(id(0x1c7a, 0x05a1)), ReaderKind::Supported);
        assert_eq!(known.kind_of(id(0x1c7a, 0x05a5)), ReaderKind::Unsupported);
        assert_eq!(known.kind_of(id(0x9999, 0x9999)), ReaderKind::None);
    }

    #[test]
    fn a_supported_reader_is_listed_before_an_unsupported_one() {
        let root = sysroot(
            "both",
            &[
                ("1-1", "1c7a", "05a5"),
                ("3-6", "1c7a", "0582"),
                ("2-1", "046d", "c52b"),
            ],
        );
        let listing = scan(&root, None).listing;
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(listing.kind, ReaderKind::Supported);
        assert_eq!(
            listing.to_json(),
            json!({"reader": "supported", "usb": "1c7a:0582", "listed": true})
        );
    }

    #[test]
    fn an_unsupported_reader_is_listed_with_its_usb_id() {
        let root = sysroot("unsupported", &[("3-6", "1c7a", "05a5")]);
        let listing = scan(&root, None).listing;
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(
            listing.to_json(),
            json!({"reader": "unsupported", "usb": "1c7a:05a5", "listed": true})
        );
    }

    #[test]
    fn no_reader_plugged_in_lists_none() {
        let root = sysroot("none", &[("2-1", "046d", "c52b")]);
        let listing = scan(&root, None).listing;
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(
            listing.to_json(),
            json!({"reader": "none", "usb": null, "listed": false})
        );
    }

    #[test]
    fn the_maker_is_the_devices_own_word_else_none() {
        let root = sysroot("maker", &[("3-6", "1c7a", "05a5"), ("2-1", "046d", "c52b")]);
        fs::write(
            root.join(USB_DEVICES).join("3-6").join(MAKER_FILE),
            "LighTuning Technology Inc.\n",
        )
        .unwrap();
        let named = maker(&root, id(0x1c7a, 0x05a5));
        let unnamed = maker(&root, id(0x046d, 0xc52b));
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(named.as_deref(), Some("LighTuning Technology Inc."));
        assert_eq!(unnamed, None);
    }

    #[test]
    fn the_known_readers_are_parsed_again_only_when_the_file_changes() {
        let root = sysroot("kept", &[]);
        let first = scan(&root, None).known;
        let again = scan(&root, Some(Arc::clone(&first))).known;
        let stale = Arc::new(KnownReaders::default());
        let reread = scan(&root, Some(stale)).known;
        fs::remove_dir_all(&root).unwrap();
        assert!(Arc::ptr_eq(&first, &again));
        assert_eq!(reread.kind_of(id(0x1c7a, 0x0582)), ReaderKind::Supported);
    }

    #[test]
    fn only_a_reader_the_list_doesnt_call_supported_waits_for_fprintds_word() {
        let root = sysroot("unsupported-asks", &[("3-6", "1c7a", "05a5")]);
        let unsupported = scan(&root, None);
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(unsupported.unconfirmed, Some(id(0x1c7a, 0x05a5)));

        let root = sysroot("supported-asks", &[("3-6", "1c7a", "0582")]);
        let supported = scan(&root, None);
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(supported.unconfirmed, None);
    }

    #[test]
    fn an_unlisted_device_asks_nobody_even_from_a_reader_maker() {
        let root = sysroot(
            "unlisted",
            &[("1-1", "046d", "c52b"), ("1-2", "1c7a", "0601")],
        );
        let found = scan(&root, None);
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(found.listing, Listing::default());
        assert_eq!(found.unconfirmed, None);
    }

    #[test]
    fn an_unsupported_reader_fprintd_serves_is_listed_supported() {
        let root = sysroot("served", &[("3-6", "1c7a", "05a5")]);
        let found = scan(&root, None);
        fs::remove_dir_all(&root).unwrap();
        let served = found.listing.confirmed(
            found
                .unconfirmed
                .map(|usb| Confirming { usb, serves: true }),
        );
        assert_eq!(
            served.to_json(),
            json!({"reader": "supported", "usb": "1c7a:05a5", "listed": true})
        );
        let not_served = found
            .listing
            .confirmed(found.unconfirmed.map(Confirming::asked));
        assert_eq!(not_served.kind, ReaderKind::Unsupported);
    }

    #[test]
    fn only_a_usb_device_coming_or_going_is_a_change() {
        let plugged = Uevent::parse(b"add@/x\0ACTION=add\0SUBSYSTEM=usb\0DEVTYPE=usb_device\0");
        let interface =
            Uevent::parse(b"add@/x\0ACTION=add\0SUBSYSTEM=usb\0DEVTYPE=usb_interface\0");
        let bound = Uevent::parse(b"bind@/x\0ACTION=bind\0SUBSYSTEM=usb\0DEVTYPE=usb_device\0");
        let unplugged =
            Uevent::parse(b"remove@/x\0ACTION=remove\0SUBSYSTEM=usb\0DEVTYPE=usb_device\0");
        assert!(is_usb_device_change(&plugged));
        assert!(is_usb_device_change(&unplugged));
        assert!(!is_usb_device_change(&interface));
        assert!(!is_usb_device_change(&bound));
    }
}
