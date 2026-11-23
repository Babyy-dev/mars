use std::collections::HashMap;
use std::collections::VecDeque;

const SPAN_SECONDS: f64 = 10.0;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Meters {
    pub(super) package: bool,
    pub(super) battery: bool,
}

pub(super) struct FitCheck {
    pub(super) predicted_watts: f64,
    pub(super) measured_watts: f64,
}

pub(super) struct TickEnergy {
    pub(super) seconds: f64,
    pub(super) meters: Meters,
    pub(super) package_joules: Option<f64>,
    pub(super) battery_joules: Option<f64>,
    pub(super) charge_joules: Option<f64>,
    pub(super) idle_joules: Option<f64>,
    pub(super) fit_check: Option<FitCheck>,
    pub(super) row_joules: HashMap<String, f64>,
}

#[derive(Default)]
pub(super) struct Window {
    ticks: VecDeque<TickEnergy>,
}

impl Window {
    pub(super) fn push(&mut self, tick: TickEnergy) {
        if self
            .ticks
            .back()
            .is_some_and(|last| last.meters != tick.meters)
        {
            self.ticks.clear();
        }
        self.ticks.push_back(tick);
        while self.seconds() - self.ticks.front().map_or(0.0, |oldest| oldest.seconds)
            >= SPAN_SECONDS
        {
            self.ticks.pop_front();
        }
    }

    pub(super) fn clear(&mut self) {
        self.ticks.clear();
    }

    fn seconds(&self) -> f64 {
        self.ticks.iter().map(|tick| tick.seconds).sum()
    }

    pub(super) fn average_watts(&self, joules: impl Fn(&TickEnergy) -> Option<f64>) -> Option<f64> {
        let total: Option<f64> = self.ticks.iter().map(joules).sum();
        let seconds = self.seconds();
        total
            .filter(|_| seconds > 0.0)
            .map(|joules| joules / seconds)
    }

    pub(super) fn row_watts(&self, id: &str) -> f64 {
        self.average_watts(|tick| Some(tick.row_joules.get(id).copied().unwrap_or(0.0)))
            .unwrap_or(0.0)
    }

    pub(super) fn fit_error_watts(&self) -> Option<f64> {
        let checks: Vec<&FitCheck> = self
            .ticks
            .iter()
            .filter_map(|t| t.fit_check.as_ref())
            .collect();
        if checks.is_empty() {
            return None;
        }
        let count = checks.len() as f64;
        let predicted: f64 = checks
            .iter()
            .map(|check| check.predicted_watts)
            .sum::<f64>()
            / count;
        let measured: f64 = checks.iter().map(|check| check.measured_watts).sum::<f64>() / count;
        Some((predicted - measured).abs())
    }
}
