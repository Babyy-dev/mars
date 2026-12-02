use std::fs;
use std::io;
use std::path::Path;
use std::time::Duration;

use serde::Serialize;

use crate::depth_map::DepthMap;
use crate::flat_check::Flatness;
use crate::peak_memory;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Verdict {
    Ready,
    Flat,
}

#[derive(Serialize)]
pub(crate) struct Facts<'model> {
    model: &'model str,
    width: usize,
    height: usize,
    r2: f64,
    top: f64,
    spread: f32,
    verdict: Verdict,
    seconds: f64,
    peak_resident_mib: Option<u64>,
}

impl<'model> Facts<'model> {
    #[must_use]
    pub(crate) fn of(
        model: &'model str,
        map: &DepthMap,
        flatness: Flatness,
        spread: f32,
        took: Duration,
    ) -> Facts<'model> {
        let verdict = if flatness.is_flat() {
            Verdict::Flat
        } else {
            Verdict::Ready
        };
        Facts {
            model,
            width: map.width,
            height: map.height,
            r2: flatness.r2,
            top: flatness.top,
            spread,
            verdict,
            seconds: took.as_secs_f64(),
            peak_resident_mib: peak_memory::peak_resident_mib(),
        }
    }

    pub(crate) fn save(&self, path: &Path) -> io::Result<()> {
        let text = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        fs::write(path, text)
    }
}
