use std::collections::VecDeque;

use serde::Deserialize;
use serde::Serialize;

const FLOOR_SAMPLES_KEPT: usize = 1800;
const FLOOR_PERCENTILE: usize = 5;
const QUIET_BELOW_BUSY_CORES: f64 = 0.5;
const QUIET_BELOW_BUSY_GPUS: f64 = 0.1;
const QUIET_SAMPLES_NEEDED: usize = 10;
const PERCENT: usize = 100;
const FORGET_PER_SAMPLE: f64 = 0.998;
const PRIOR_WEIGHT_SAMPLES: f64 = 5.0;
const PRIOR_WATTS_PER_BUSY_CORE: f64 = 4.0;
const PRIOR_WATTS_PER_BUSY_GPU: f64 = 8.0;
const FIT_SAMPLES_NEEDED: f64 = 10.0;

#[derive(Serialize, Deserialize, Default)]
pub(super) struct Models {
    pub(super) package: Model,
    pub(super) battery: Model,
}

#[derive(Serialize, Deserialize, Default)]
pub(super) struct Model {
    floor_samples: VecDeque<FloorSample>,
    #[serde(default)]
    fit: FitSums,
}

#[derive(Serialize, Deserialize, Clone, Copy)]
struct FloorSample {
    watts: f64,
    quiet: bool,
}

#[derive(Serialize, Deserialize, Default)]
struct FitSums {
    count: f64,
    cores: f64,
    gpus: f64,
    watts: f64,
    cores_cores: f64,
    cores_gpus: f64,
    gpus_gpus: f64,
    cores_watts: f64,
    gpus_watts: f64,
}

pub(super) struct Sample {
    pub(super) watts: f64,
    pub(super) busy_cores: f64,
    pub(super) busy_gpus: f64,
}

#[derive(Clone, Copy)]
pub(super) struct Rates {
    pub(super) per_busy_core: f64,
    pub(super) per_busy_gpu: f64,
}

impl Rates {
    #[must_use]
    pub(super) fn active_watts(self, busy_cores: f64, busy_gpus: f64) -> f64 {
        self.per_busy_core * busy_cores + self.per_busy_gpu * busy_gpus
    }
}

impl Model {
    #[must_use]
    pub(super) fn idle_watts(&self) -> Option<f64> {
        let mut quiet: Vec<f64> = self
            .floor_samples
            .iter()
            .filter(|s| s.quiet)
            .map(|s| s.watts)
            .collect();
        if quiet.len() < QUIET_SAMPLES_NEEDED {
            return None;
        }
        quiet.sort_by(f64::total_cmp);
        let index = (quiet.len() - 1) * FLOOR_PERCENTILE / PERCENT;
        quiet.get(index).copied()
    }

    #[must_use]
    pub(super) fn floor_watts(&self, watts: f64, busy_cores: f64, busy_gpus: f64) -> f64 {
        self.idle_watts()
            .or_else(|| self.fitted().map(|(floor, _)| floor))
            .unwrap_or_else(|| (watts - self.rates().active_watts(busy_cores, busy_gpus)).max(0.0))
    }

    #[must_use]
    pub(super) fn rates(&self) -> Rates {
        if let Some(floor) = self.idle_watts() {
            return self.rates_above(floor);
        }
        self.fitted().map_or(
            Rates {
                per_busy_core: PRIOR_WATTS_PER_BUSY_CORE,
                per_busy_gpu: PRIOR_WATTS_PER_BUSY_GPU,
            },
            |(_, rates)| rates,
        )
    }

    fn rates_above(&self, floor: f64) -> Rates {
        let sums = &self.fit;
        let cores_cores = sums.cores_cores + PRIOR_WEIGHT_SAMPLES;
        let gpus_gpus = sums.gpus_gpus + PRIOR_WEIGHT_SAMPLES;
        let cores_watts = sums.cores_watts - floor * sums.cores
            + PRIOR_WEIGHT_SAMPLES * PRIOR_WATTS_PER_BUSY_CORE;
        let gpus_watts =
            sums.gpus_watts - floor * sums.gpus + PRIOR_WEIGHT_SAMPLES * PRIOR_WATTS_PER_BUSY_GPU;
        let determinant = cores_cores * gpus_gpus - sums.cores_gpus * sums.cores_gpus;
        Rates {
            per_busy_core: ((gpus_gpus * cores_watts - sums.cores_gpus * gpus_watts) / determinant)
                .max(0.0),
            per_busy_gpu: ((cores_cores * gpus_watts - sums.cores_gpus * cores_watts)
                / determinant)
                .max(0.0),
        }
    }

    fn fitted(&self) -> Option<(f64, Rates)> {
        let sums = &self.fit;
        if sums.count < FIT_SAMPLES_NEEDED {
            return None;
        }
        let mean = |total: f64| total / sums.count;
        let (cores, gpus, watts) = (mean(sums.cores), mean(sums.gpus), mean(sums.watts));
        let cores_cores = sums.cores_cores - sums.count * cores * cores + PRIOR_WEIGHT_SAMPLES;
        let cores_gpus = sums.cores_gpus - sums.count * cores * gpus;
        let gpus_gpus = sums.gpus_gpus - sums.count * gpus * gpus + PRIOR_WEIGHT_SAMPLES;
        let cores_watts = sums.cores_watts - sums.count * cores * watts
            + PRIOR_WEIGHT_SAMPLES * PRIOR_WATTS_PER_BUSY_CORE;
        let gpus_watts = sums.gpus_watts - sums.count * gpus * watts
            + PRIOR_WEIGHT_SAMPLES * PRIOR_WATTS_PER_BUSY_GPU;
        let determinant = cores_cores * gpus_gpus - cores_gpus * cores_gpus;
        let rates = Rates {
            per_busy_core: ((gpus_gpus * cores_watts - cores_gpus * gpus_watts) / determinant)
                .max(0.0),
            per_busy_gpu: ((cores_cores * gpus_watts - cores_gpus * cores_watts) / determinant)
                .max(0.0),
        };
        let lowest = self
            .floor_samples
            .iter()
            .map(|sample| sample.watts)
            .fold(f64::INFINITY, f64::min);
        let floor = (watts - rates.active_watts(cores, gpus)).clamp(0.0, lowest.max(0.0));
        Some((floor, rates))
    }

    pub(super) fn learn(&mut self, sample: &Sample) {
        if self.floor_samples.len() == FLOOR_SAMPLES_KEPT {
            self.floor_samples.pop_front();
        }
        self.floor_samples.push_back(FloorSample {
            watts: sample.watts,
            quiet: sample.busy_cores < QUIET_BELOW_BUSY_CORES
                && sample.busy_gpus < QUIET_BELOW_BUSY_GPUS,
        });
        let fit = &mut self.fit;
        let (cores, gpus, watts) = (sample.busy_cores, sample.busy_gpus, sample.watts);
        let forget = |sum: &mut f64, add: f64| *sum = FORGET_PER_SAMPLE * *sum + add;
        forget(&mut fit.count, 1.0);
        forget(&mut fit.cores, cores);
        forget(&mut fit.gpus, gpus);
        forget(&mut fit.watts, watts);
        forget(&mut fit.cores_cores, cores * cores);
        forget(&mut fit.cores_gpus, cores * gpus);
        forget(&mut fit.gpus_gpus, gpus * gpus);
        forget(&mut fit.cores_watts, cores * watts);
        forget(&mut fit.gpus_watts, gpus * watts);
    }
}
