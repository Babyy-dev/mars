use std::collections::BTreeSet;
use std::ffi::OsString;
use std::future;
use std::io;
use std::mem;

use crate::claim_watch;
use crate::claim_watch::ClaimWatch;
use crate::station_watch;
use crate::station_watch::StationWatch;

#[derive(Debug)]
pub(crate) struct ReleaseBaseline {
    stations: BTreeSet<OsString>,
    ap0_held_by_another: bool,
}

impl ReleaseBaseline {
    pub(crate) fn at_give_up(user: &str, refused_without_a_reason: bool) -> Self {
        Self {
            stations: station_watch::station_interfaces(),
            ap0_held_by_another: refused_without_a_reason || claim_watch::held_by_another(user),
        }
    }
}

#[derive(Default)]
pub(crate) struct HoldRelease {
    stations: Option<StationWatch>,
    stations_unwatchable: bool,
    claim: Option<ClaimWatch>,
}

impl HoldRelease {
    pub(crate) fn opened(kept: Option<Self>, baseline: &ReleaseBaseline) -> Self {
        let mut release = kept.unwrap_or_default();
        if release.stations.is_none() {
            release.stations = match StationWatch::open(baseline.stations.clone()) {
                Ok(watch) => Some(watch),
                Err(error) => {
                    if !mem::replace(&mut release.stations_unwatchable, true) {
                        log::warn!("can't watch for a Wi-Fi interface: {error}");
                    }
                    None
                }
            };
        }
        if release.claim.is_none() {
            release.claim = ClaimWatch::open(baseline.ap0_held_by_another)
                .inspect_err(|error| log::debug!("can't watch who has ap0: {error}"))
                .ok();
        }
        release
    }

    pub(crate) async fn released(&mut self) {
        loop {
            tokio::select! {
                appeared = station_appeared(self.stations.as_mut()) => match appeared {
                    Ok(()) => return,
                    Err(error) => {
                        log::warn!("stopped watching for a Wi-Fi interface: {error}");
                        self.stations = None;
                    }
                },
                freed = ap0_freed(self.claim.as_ref()) => match freed {
                    Ok(()) => return,
                    Err(error) => {
                        log::debug!("stopped watching who has ap0: {error}");
                        self.claim = None;
                    }
                },
            }
        }
    }
}

async fn station_appeared(stations: Option<&mut StationWatch>) -> io::Result<()> {
    match stations {
        Some(stations) => stations.appeared().await,
        None => future::pending().await,
    }
}

async fn ap0_freed(claim: Option<&ClaimWatch>) -> io::Result<()> {
    match claim {
        Some(claim) => claim.freed().await,
        None => future::pending().await,
    }
}
