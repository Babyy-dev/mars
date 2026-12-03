use std::collections::HashMap;
use std::future;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;
use std::time::Instant;

use serde_json::Value;
use tokio::task;
use tokio::time;
use tokio::time::Interval;
use tokio::time::MissedTickBehavior;

use super::actions::current_windows;
use super::catalog::catalog_path;
use super::catalog::read_catalog;
use super::cpu_clock::CpuClock;
use super::detail::feature_details;
use super::energy::Energy;
use super::energy::EnergyTick;
use super::energy::RowUsage;
use super::history::Contender;
use super::history::GaugeLevels;
use super::history::History;
use super::layout;
use super::layout::Lookup;
use super::layout::Places;
use super::layout::Window;
use super::memory_info::MemoryBytes;
use super::off_list::OffList;
use super::pending::InFlight;
use super::pending::Pending;
use super::row::Row;
use super::sampler::Levels;
use super::sampler::Sample;
use super::sampler::Sampler;
use super::smoothing::Smoothed;
use super::summary;
use super::summary::CpuTimes;
use super::summary::Live;
use super::summary::Specs;
use super::throughput::Throughput;
use super::topic::RowsShown;
use super::topic::activity_json;
use crate::hub::Hub;
use crate::mailbox::CmdError;
use crate::modules::hypr;
use crate::modules::theme::settings_file::settings_path;
use crate::util::cpu_sensor;
use crate::util::desktop;
use crate::util::xdg;

const TICK: Duration = Duration::from_secs(1);
const LAY_OUT_EVERY: Duration = Duration::from_secs(3);
const ENERGY_FOLDER: &str = "mars";
const SYSTEM_ROOT: &str = "/";
const FULL_SHARE: f64 = 100.0;

pub(super) struct Watching {
    hub: Hub,
    sampling: Option<Sampling>,
    in_flight: InFlight,
    ticks: Interval,
}

pub(super) struct Sampling {
    sampler: Sampler,
    energy: Energy,
    specs: Specs,
    cpu_times: Option<CpuTimes>,
    cpu_shown: Smoothed,
    cpu_temperature: Option<PathBuf>,
    cpu_clock: CpuClock,
    throughput: Throughput,
    history: History,
    pub rows: Vec<Row>,
    laid_out: Option<Instant>,
}

pub(super) struct Measured {
    pub sampling: Sampling,
    pub sample: Sample,
    pub energy: EnergyTick,
    pub summary: Value,
}

impl Sampling {
    pub(super) fn open(screen: Value) -> Sampling {
        let specs = Specs::read(screen);
        let threads = u32::try_from(specs.threads).unwrap_or(u32::MAX);
        let root = Path::new(SYSTEM_ROOT);
        Sampling {
            sampler: Sampler::new(Places::of_this_user(), threads),
            energy: Energy::open(&xdg::state().join(ENERGY_FOLDER)),
            specs,
            cpu_times: None,
            cpu_shown: Smoothed::default(),
            cpu_temperature: cpu_sensor::cpu_input(root),
            cpu_clock: CpuClock::open(root),
            throughput: Throughput::open(root),
            history: History::default(),
            rows: Vec::new(),
            laid_out: None,
        }
    }

    fn summary_now(&mut self, cpu_percent: f64, sample: &Sample) -> Value {
        let memory = MemoryBytes::read();
        let gauges = GaugeLevels {
            cpu: cpu_percent / FULL_SHARE,
            memory: memory.used_share(),
            gpu: sample.gpu_share,
        };
        self.record_moment(gauges, sample);
        let live = Live {
            cpu_percent,
            celsius: self
                .cpu_temperature
                .as_deref()
                .and_then(cpu_sensor::celsius_at),
            ghz: self.cpu_clock.ghz(),
            memory,
            rates: self.throughput.rates(sample.elapsed),
            history: &self.history,
        };
        summary::summary_json(&self.specs, &live, sample)
    }

    fn record_moment(&mut self, gauges: GaugeLevels, sample: &Sample) {
        let contenders: Vec<Contender<'_>> = self
            .rows
            .iter()
            .zip(&sample.rows)
            .map(|(row, measured)| Contender {
                id: &row.id,
                name: &row.name,
                usage: measured.usage,
            })
            .collect();
        self.history.record(gauges, &contenders, sample.elapsed);
    }

    pub(super) fn show_details(&mut self, mut details: HashMap<&'static str, String>) {
        for row in &mut self.rows {
            row.detail = details.remove(row.id.as_str());
        }
    }
}

impl Watching {
    pub(super) async fn open(hub: Hub) -> Watching {
        let monitors = hypr::query("monitors").await.unwrap_or(Value::Null);
        let screen = summary::screen_json(&monitors);
        let sampling = task::spawn_blocking(move || Sampling::open(screen))
            .await
            .expect("reading the machine's specs never panics");
        let mut ticks = time::interval(TICK);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        Watching {
            hub,
            sampling: Some(sampling),
            in_flight: InFlight::default(),
            ticks,
        }
    }

    pub(super) fn close(mut open: Watching) {
        open.sampling
            .as_mut()
            .expect("the sampling is put back after every tick")
            .energy
            .close();
    }

    pub(super) fn begin(&mut self, id: String, pending: Pending) {
        self.in_flight.begin(id, pending);
    }

    pub(super) fn lay_out_again(&mut self) {
        if let Some(sampling) = self.sampling.as_mut() {
            sampling.laid_out = None;
        }
    }

    pub(super) async fn tick(&mut self) -> anyhow::Result<Value> {
        let windows = current_windows().await;
        let sampling = self
            .sampling
            .take()
            .expect("the sampling is put back after every tick");
        let Measured {
            mut sampling,
            sample,
            energy,
            summary,
        } = task::spawn_blocking(move || measure(sampling, &windows)).await?;
        sampling.show_details(feature_details(&self.hub));
        self.in_flight.settle(&sampling.rows);
        let rows_shown = RowsShown {
            rows: &sampling.rows,
            samples: &sample.rows,
            energies: &energy.rows,
            in_flight: &self.in_flight,
        };
        let shown = activity_json(&summary, &energy.summary, &rows_shown);
        self.sampling = Some(sampling);
        Ok(shown)
    }
}

pub(super) fn measure(mut sampling: Sampling, windows: &[Window]) -> Measured {
    let due = sampling
        .laid_out
        .is_none_or(|laid_out| laid_out.elapsed() >= LAY_OUT_EVERY);
    let levels = if due {
        sampling.rows = rows_now(windows);
        sampling.laid_out = Some(Instant::now());
        Levels::Read
    } else {
        Levels::Keep
    };
    let sample = sampling.sampler.sample(&sampling.rows, windows, levels);
    let cpu_times = CpuTimes::read();
    let percent = match (sampling.cpu_times, cpu_times) {
        (Some(before), Some(now)) => sampling
            .cpu_shown
            .add(now.percent_since(before), sample.elapsed.as_secs_f64()),
        _ => 0.0,
    };
    sampling.cpu_times = cpu_times;
    let usages: Vec<RowUsage<'_>> = sampling
        .rows
        .iter()
        .zip(&sample.rows)
        .map(|(row, measured)| RowUsage {
            id: &row.id,
            cpu_seconds: measured.usage.cpu_seconds,
            gpu_busy_seconds: measured.usage.gpu_busy_seconds,
        })
        .collect();
    let energy = sampling.energy.tick(sample.elapsed, &usages);
    let summary = sampling.summary_now(percent, &sample);
    Measured {
        sampling,
        sample,
        energy,
        summary,
    }
}

fn rows_now(windows: &[Window]) -> Vec<Row> {
    let features = read_catalog(&catalog_path()).unwrap_or_else(|error| {
        log::warn!("{error}");
        Vec::new()
    });
    let off = OffList::read(&settings_path());
    let apps = desktop::installed_apps();
    let app_named = |identifier: &str| apps.app_for(identifier);
    let desktops = desktop::current_desktops();
    let lookup = Lookup {
        features: &features,
        off: &off,
        desktops: &desktops,
        app_named: &app_named,
        windows,
    };
    layout::rows(&Places::of_this_user(), &lookup)
}

pub(super) async fn current_rows() -> Result<Vec<Row>, CmdError> {
    let windows = current_windows().await;
    task::spawn_blocking(move || rows_now(&windows))
        .await
        .map_err(|error| CmdError::new("failed", error.to_string()))
}

pub(super) async fn next_tick(watching: Option<&mut Watching>) {
    match watching {
        Some(open) => {
            open.ticks.tick().await;
        }
        None => future::pending().await,
    }
}
