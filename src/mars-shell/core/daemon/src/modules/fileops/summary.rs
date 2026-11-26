use std::path::{Path, PathBuf};

use crate::util::wire_path::wire_path;
use serde_json::{Value, json};

#[derive(Clone, Debug)]
pub(super) struct Active {
    pub into: PathBuf,
    pub place: Option<PathBuf>,
    pub bytes_done: u64,
    pub bytes_total: Option<u64>,
    pub fraction: Option<f64>,
    pub rate: Option<f64>,
    pub asking: bool,
}

#[derive(Default)]
struct Sum {
    done: u64,
    total: u64,
    unknown: bool,
    fractions: Vec<f64>,
}

impl Sum {
    fn add(&mut self, active: &Active) {
        match active.bytes_total {
            Some(total) if total > 0 => {
                self.done += active.bytes_done.min(total);
                self.total += total;
            }
            _ => self.unknown |= active.fraction.is_none(),
        }
        self.fractions.extend(active.fraction);
    }

    fn fraction(&self) -> Option<f64> {
        if self.total > 0 {
            return Some(self.done as f64 / self.total as f64);
        }
        if self.fractions.is_empty() {
            return None;
        }
        Some(self.fractions.iter().sum::<f64>() / self.fractions.len() as f64)
    }
}

#[must_use]
pub(super) fn summary(active: &[Active], troubled: usize) -> Value {
    let mut all = Sum::default();
    for job in active {
        all.add(job);
    }
    let rate: f64 = active.iter().filter_map(|job| job.rate).sum();
    let eta = (!all.unknown && all.total > 0 && rate > 1.0)
        .then(|| ((all.total - all.done) as f64 / rate).round());
    json!({
        "active": active.len(),
        "asking": active.iter().any(|job| job.asking),
        "troubled": troubled,
        "fraction": all.fraction(),
        "rate": (rate > 0.0).then_some(rate.round()),
        "eta": eta,
        "destinations": destinations(active),
    })
}

fn destinations(active: &[Active]) -> Vec<Value> {
    let mut seen: Vec<&Path> = Vec::new();
    let mut shown = Vec::new();
    for job in active {
        if seen.contains(&job.into.as_path()) {
            continue;
        }
        seen.push(&job.into);
        let mut sum = Sum::default();
        let going_there = active.iter().filter(|other| other.into == job.into);
        for other in going_there.clone() {
            sum.add(other);
        }
        shown.push(json!({
            "into": wire_path(&job.into),
            "place": job.place.as_deref().map(wire_path),
            "fraction": sum.fraction(),
            "asking": going_there.into_iter().any(|other| other.asking),
        }));
    }
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    fn active(into: &str, done: u64, total: Option<u64>, rate: Option<f64>) -> Active {
        Active {
            into: PathBuf::from(into),
            place: Some(PathBuf::from("/home/me")),
            bytes_done: done,
            bytes_total: total,
            fraction: total.map(|total| done as f64 / total as f64),
            rate,
            asking: false,
        }
    }

    #[test]
    fn nothing_running_is_an_empty_summary() {
        let empty = summary(&[], 0);
        assert_eq!(empty["active"], 0);
        assert_eq!(empty["fraction"], Value::Null);
        assert_eq!(empty["eta"], Value::Null);
        assert_eq!(empty["destinations"], json!([]));
    }

    #[test]
    fn the_overall_fraction_weighs_jobs_by_bytes_and_destinations_merge() {
        let mut asking = active("/stick", 0, Some(100), None);
        asking.asking = true;
        let jobs = [
            active("/home/me/a", 300, Some(400), Some(100.0)),
            active("/stick", 50, Some(100), Some(50.0)),
            asking,
        ];
        let summed = summary(&jobs, 0);
        assert_eq!(summed["active"], 3);
        assert_eq!(summed["asking"], true);
        assert!((summed["fraction"].as_f64().unwrap() - 350.0 / 600.0).abs() < 1e-9);
        assert_eq!(summed["rate"], 150.0);
        assert_eq!(summed["eta"], (250.0_f64 / 150.0).round());
        let places = summed["destinations"].as_array().unwrap();
        assert_eq!(places.len(), 2);
        assert_eq!(places[1]["into"], "/stick");
        assert!((places[1]["fraction"].as_f64().unwrap() - 0.25).abs() < 1e-9);
        assert_eq!(places[1]["asking"], true);
    }

    #[test]
    fn a_job_still_scanning_hides_the_eta_but_not_the_others_fraction() {
        let jobs = [
            active("/a", 50, Some(100), Some(10.0)),
            active("/b", 0, None, None),
        ];
        let summed = summary(&jobs, 0);
        assert_eq!(summed["eta"], Value::Null);
        assert!((summed["fraction"].as_f64().unwrap() - 0.5).abs() < 1e-9);
    }
}
