use std::sync::Arc;
use std::time::Duration;

use tokio::task::JoinSet;

use super::{Serving, within_limit};
use crate::modules::files::Done;
use crate::modules::files::filter::FilterName;
use crate::modules::files::mime::MimeDb;
use crate::modules::files::places;
use crate::modules::files::recent::{self, DeviceFinds, Found};
use crate::util::jobs::{StopFlag, StopOnDrop};

const SCAN_LIMIT: Duration = Duration::from_secs(3);

pub(super) struct Recents {
    filter: FilterName,
    local: Vec<Found>,
    devices: Vec<Found>,
    partial: bool,
    _scans: StopOnDrop,
}

impl Serving {
    pub(super) async fn local_recents_found(&mut self, topic: &str, found: Option<Vec<Found>>) {
        if let Some(recents) = self.recents.get_mut(topic) {
            recents.partial |= found.is_none();
            recents.local = found.unwrap_or_default();
        }
        self.publish_recents(topic).await;
    }

    pub(super) async fn device_recents_found(&mut self, topic: &str, found: DeviceFinds) {
        if let Some(recents) = self.recents.get_mut(topic) {
            recents.partial |= found.partial;
            recents.devices = found.found;
        }
        self.publish_recents(topic).await;
    }

    async fn publish_recents(&mut self, topic: &str) {
        let mime = self.mime().await;
        let Some(recents) = self.recents.get(topic) else {
            return;
        };
        let filter = self.picks.row_filter(&recents.filter);
        let rows = recent::rows(
            &recents.local,
            &recents.devices,
            recents.partial,
            &filter,
            &mime,
        );
        self.ctx.list(topic, rows);
    }

    pub(super) fn open_recents(&mut self, topic: &str, filter: FilterName, mime: &Arc<MimeDb>) {
        let mut scans = StopOnDrop::default();
        let stop = scans.flag();
        let local_mime = Arc::clone(mime);
        let local_topic = topic.to_string();
        let local_stop = stop.clone();
        scans.owns(self.jobs.spawn(async move {
            let found = bounded(&local_stop, move |stop| {
                recent::newest_local(&local_mime, stop)
            })
            .await;
            Done::LocalRecents {
                topic: local_topic,
                found,
            }
        }));
        let device_mime = Arc::clone(mime);
        let device_topic = topic.to_string();
        scans.owns(self.jobs.spawn(async move {
            let found = on_devices(device_mime, stop).await;
            Done::DeviceRecents {
                topic: device_topic,
                found,
            }
        }));
        self.recents.insert(
            topic.to_string(),
            Recents {
                filter,
                local: Vec::new(),
                devices: Vec::new(),
                partial: false,
                _scans: scans,
            },
        );
    }
}

async fn bounded<T: Send + 'static>(
    stop: &StopFlag,
    scan: impl FnOnce(&StopFlag) -> T + Send + 'static,
) -> Option<T> {
    let scan_stop = stop.clone();
    let scanning = tokio::task::spawn_blocking(move || scan(&scan_stop));
    let found = tokio::time::timeout(SCAN_LIMIT, scanning)
        .await
        .ok()
        .and_then(Result::ok);
    if found.is_none() {
        stop.set();
    }
    found
}

async fn on_devices(mime: Arc<MimeDb>, stop: StopFlag) -> DeviceFinds {
    let Some(devices) = within_limit(places::devices).await else {
        return DeviceFinds {
            found: Vec::new(),
            partial: true,
        };
    };
    let mut scans = JoinSet::new();
    for device in devices {
        let mime = Arc::clone(&mime);
        let stop = stop.clone();
        scans.spawn(async move {
            bounded(&stop, move |stop| {
                recent::newest_on_device(&device.path, &mime, stop)
            })
            .await
        });
    }
    let mut finds = DeviceFinds {
        found: Vec::new(),
        partial: false,
    };
    while let Some(scanned) = scans.join_next().await {
        match scanned.ok().flatten() {
            Some(found) => finds.found.extend(found),
            None => finds.partial = true,
        }
    }
    finds
}
