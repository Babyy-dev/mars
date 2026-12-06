use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::Path;

use crate::group_unit::GROUP_INTERFACE;
use crate::network_events::NetworkEvents;

const NETWORK_INTERFACES: &str = "/sys/class/net";
const WIRELESS_PHY_LINK: &str = "phy80211";
const LINK_TYPE: &str = "type";
const ETHERNET_LINK_TYPE: &str = "1";

pub(crate) struct StationWatch {
    events: NetworkEvents,
    known: BTreeSet<OsString>,
}

impl StationWatch {
    pub(crate) fn open(known_at_give_up: BTreeSet<OsString>) -> io::Result<Self> {
        Ok(Self {
            events: NetworkEvents::of_links()?,
            known: known_at_give_up,
        })
    }

    pub(crate) async fn appeared(&mut self) -> io::Result<()> {
        loop {
            let present = station_interfaces();
            if present.difference(&self.known).next().is_some() {
                return Ok(());
            }
            self.known = present;
            self.events.changed().await?;
        }
    }
}

pub(crate) fn station_interfaces() -> BTreeSet<OsString> {
    let Ok(entries) = fs::read_dir(NETWORK_INTERFACES) else {
        return BTreeSet::new();
    };
    entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name() != GROUP_INTERFACE && is_wireless_station(&entry.path()))
        .map(|entry| entry.file_name())
        .collect()
}

fn is_wireless_station(interface: &Path) -> bool {
    let wireless = interface.join(WIRELESS_PHY_LINK).exists();
    let link_type = fs::read_to_string(interface.join(LINK_TYPE)).unwrap_or_default();
    wireless && link_type.trim() == ETHERNET_LINK_TYPE
}
