use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use mars_core_proto::patch;
use rustix::time::ClockId;
use serde_json::Value;
use tokio::time;

use super::actions::current_windows;
use super::drm_client::Descriptor;
use super::drm_client::drm_descriptors;
use super::drm_client::read_client;
use super::layout::Places;
use super::layout::Window;
use super::pending::InFlight;
use super::process::ProcessReading;
use super::row::Row;
use super::row::RowKind;
use super::topic::RowsShown;
use super::topic::activity_json;
use super::watching::Measured;
use super::watching::Sampling;
use super::watching::measure;

const TICKS: u32 = 30;
const TICK: Duration = Duration::from_secs(1);
const BUDGET: Duration = Duration::from_millis(10);

fn thread_cpu_time() -> Duration {
    let now = rustix::time::clock_gettime(ClockId::ThreadCPUTime);
    Duration::new(
        u64::try_from(now.tv_sec).expect("CPU time is never negative"),
        u32::try_from(now.tv_nsec).expect("nanoseconds stay under a second"),
    )
}

#[derive(Default)]
struct Phases(BTreeMap<&'static str, Duration>);

impl Phases {
    fn time<T>(&mut self, phase: &'static str, work: impl FnOnce() -> T) -> T {
        let before = thread_cpu_time();
        let result = work();
        self.add(phase, thread_cpu_time().saturating_sub(before));
        result
    }

    fn add(&mut self, phase: &'static str, spent: Duration) {
        *self.0.entry(phase).or_default() += spent;
    }
}

fn tick_on_page(
    sampling: Sampling,
    windows: &[Window],
    shown: &mut Value,
    phases: &mut Phases,
) -> Sampling {
    let Measured {
        sampling,
        sample,
        energy,
        summary,
    } = phases.time("measure (blocking part)", || measure(sampling, windows));
    let in_flight = InFlight::default();
    let rows_shown = RowsShown {
        rows: &sampling.rows,
        samples: &sample.rows,
        energies: &energy.rows,
        in_flight: &in_flight,
    };
    let mut now_shown = phases.time("json", || {
        activity_json(&summary, &energy.summary, &rows_shown)
    });
    phases.time("hub diff", || {
        patch::normalize(&mut now_shown);
        patch::diff(shown, &now_shown).map(|change| change.to_string())
    });
    *shown = now_shown;
    sampling
}

fn cgroup_files_alone(cgroups: &[PathBuf], phases: &mut Phases) {
    for (file, phase) in [
        ("cpu.stat", "(alone) cpu.stat"),
        ("memory.stat", "(alone) memory.stat"),
    ] {
        let read = phases.time(phase, || {
            cgroups
                .iter()
                .filter_map(|dir| fs::read_to_string(dir.join(file)).ok())
                .count()
        });
        assert!(read > 0, "no {file} readable");
    }
}

fn parts_alone(rows: &[Row], places: &Places, phases: &mut Phases) -> String {
    let cgroups: Vec<PathBuf> = rows.iter().flat_map(|row| row.cgroups.clone()).collect();
    cgroup_files_alone(&cgroups, phases);
    let app_pids: Vec<u32> = rows
        .iter()
        .filter(|row| row.kind == RowKind::App)
        .flat_map(|row| row.pids.clone())
        .collect();
    phases.time("(alone) app process stats", || {
        app_pids
            .iter()
            .filter_map(|pid| ProcessReading::of(&places.proc, *pid))
            .count()
    });
    let pids: Vec<u32> = rows.iter().flat_map(|row| row.pids.clone()).collect();
    let descriptors: Vec<(u32, Vec<Descriptor>)> = phases.time("(alone) fd link scan", || {
        pids.iter()
            .map(|pid| (*pid, drm_descriptors(&places.proc, *pid)))
            .filter(|(_, found)| !found.is_empty())
            .collect()
    });
    phases.time("(alone) drm fdinfo", || {
        descriptors
            .iter()
            .flat_map(|(pid, found)| found.iter().map(|descriptor| (*pid, &descriptor.name)))
            .filter_map(|(pid, name)| read_client(&places.proc, pid, name))
            .count()
    });
    format!(
        "cgroups {}, app pids {}, pids {}, drm pids {}, drm descriptors {}",
        cgroups.len(),
        app_pids.len(),
        pids.len(),
        descriptors.len(),
        descriptors
            .iter()
            .map(|(_, found)| found.len())
            .sum::<usize>()
    )
}

fn print_phases(phases: &Phases) {
    for (phase, spent) in &phases.0 {
        println!(
            "{phase:28} {:>8.3} ms",
            spent.as_secs_f64() * 1e3 / f64::from(TICKS)
        );
    }
}

#[tokio::test(flavor = "current_thread")]
#[ignore = "reads this machine's /proc and /sys for a minute; run by hand to see a tick's cost"]
async fn a_tick_costs_under_ten_milliseconds_of_cpu() {
    let places = Places::of_this_user();
    let mut sampling = Sampling::open(Value::Null);
    let mut shown = Value::Null;
    let mut phases = Phases::default();
    let mut whole = Duration::ZERO;
    let mut slowest = Duration::ZERO;
    for _ in 0..TICKS {
        time::sleep(TICK).await;
        let start = thread_cpu_time();
        let windows = current_windows().await;
        phases.add("windows", thread_cpu_time().saturating_sub(start));
        sampling = tick_on_page(sampling, &windows, &mut shown, &mut phases);
        let spent = thread_cpu_time().saturating_sub(start);
        whole += spent;
        slowest = slowest.max(spent);
    }
    let mut alone = Phases::default();
    let mut counts = String::new();
    for _ in 0..TICKS {
        time::sleep(TICK).await;
        counts = parts_alone(&sampling.rows, &places, &mut alone);
    }
    print_phases(&phases);
    print_phases(&alone);
    let per_tick = whole / TICKS;
    println!("{counts}\ntick mean {per_tick:?}, slowest {slowest:?}");
    assert!(per_tick < BUDGET, "a tick took {per_tick:?} of CPU");
}
