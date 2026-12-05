use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::Path;
use std::process::Child;
use std::process::Command;
use std::process::Stdio;
use std::thread;
use std::time::Duration;
use std::time::Instant;

use super::*;
use crate::util::package_energy::PackageReading;

const TICK: Duration = Duration::from_secs(1);
const IDLE_TICKS: usize = 12;
const LOAD_TICKS: usize = 22;
const SETTLE_TICKS: usize = 3;
const FULL_WINDOW_TICKS: usize = 11;
const BUSY_CORE: [&str; 3] = ["sh", "-c", "while :; do :; done"];
const GPU_BLUR: [&str; 17] = [
    "ffmpeg",
    "-nostdin",
    "-loglevel",
    "error",
    "-init_hw_device",
    "vulkan=vk:0",
    "-filter_hw_device",
    "vk",
    "-f",
    "lavfi",
    "-i",
    "color=gray:size=1920x1080:rate=30",
    "-vf",
    "format=yuv420p,hwupload,avgblur_vulkan=sizeX=32:sizeY=32,\
     avgblur_vulkan=sizeX=32:sizeY=32,hwdownload,format=yuv420p",
    "-f",
    "null",
    "-",
];

struct Observed {
    phase: &'static str,
    package_watts: f64,
    load_cores: f64,
    load_gpus: f64,
    load_row_watts: f64,
}

struct LoadProcess {
    child: Child,
    cpu_seconds: f64,
    gpu_cycles: BTreeMap<String, (u64, u64)>,
}

impl LoadProcess {
    fn start(command: &[&str]) -> LoadProcess {
        let child = Command::new(command[0])
            .args(&command[1..])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        LoadProcess {
            child,
            cpu_seconds: 0.0,
            gpu_cycles: BTreeMap::new(),
        }
    }

    fn stop(mut self) {
        self.child.kill().unwrap();
        self.child.wait().unwrap();
    }

    fn cpu_seconds_since_last(&mut self) -> f64 {
        let stat = fs::read_to_string(format!("/proc/{}/stat", self.child.id())).unwrap();
        let fields: Vec<&str> = stat
            .rsplit_once(')')
            .unwrap()
            .1
            .split_whitespace()
            .collect();
        let ticks: u64 = fields[11].parse::<u64>().unwrap() + fields[12].parse::<u64>().unwrap();
        let seconds = ticks as f64 / rustix::param::clock_ticks_per_second() as f64;
        let spent = seconds - self.cpu_seconds;
        self.cpu_seconds = seconds;
        spent
    }

    fn gpu_busy_share_since_last(&mut self) -> f64 {
        let now = engine_cycles(self.child.id());
        let share = now
            .iter()
            .filter_map(|(engine, (busy, total))| {
                let (busy_before, total_before) = self.gpu_cycles.get(engine)?;
                let span = total.checked_sub(*total_before).filter(|span| *span > 0)?;
                Some(busy.saturating_sub(*busy_before) as f64 / span as f64)
            })
            .fold(0.0, f64::max);
        self.gpu_cycles = now;
        share
    }
}

fn engine_cycles(pid: u32) -> BTreeMap<String, (u64, u64)> {
    let mut engines: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    let Ok(entries) = fs::read_dir(format!("/proc/{pid}/fdinfo")) else {
        return engines;
    };
    for entry in entries.filter_map(Result::ok) {
        let text = fs::read_to_string(entry.path()).unwrap_or_default();
        if !text.contains("drm-driver") {
            continue;
        }
        for line in text.lines() {
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            let value: u64 = value.trim().parse().unwrap_or(0);
            if let Some(engine) = key.strip_prefix("drm-total-cycles-") {
                engines.entry(engine.to_owned()).or_default().1 = value;
            } else if let Some(engine) = key.strip_prefix("drm-cycles-") {
                engines.entry(engine.to_owned()).or_default().0 += value;
            }
        }
    }
    engines
}

fn package_reading() -> PackageReading {
    read_once(Path::new("/")).expect("mars-energy.socket answers on this machine")
}

struct Run {
    energy: Energy,
    machine: MachineCpu,
    machine_busy: f64,
    package: PackageReading,
    last: Instant,
    observed: Vec<Observed>,
}

impl Run {
    fn phase(&mut self, phase: &'static str, ticks: usize, mut load: Option<&mut LoadProcess>) {
        for _ in 0..ticks {
            thread::sleep(TICK.saturating_sub(self.last.elapsed()));
            let elapsed = self.last.elapsed();
            self.last = Instant::now();
            let package = package_reading();
            let package_watts = package
                .watts_since(&self.package)
                .expect("two readings apart in time");
            self.package = package;
            let machine_busy = self.machine.busy_seconds().unwrap();
            let machine_cpu = machine_busy - self.machine_busy;
            self.machine_busy = machine_busy;
            let (load_cpu, load_share) = load.as_mut().map_or((0.0, 0.0), |load| {
                (
                    load.cpu_seconds_since_last(),
                    load.gpu_busy_share_since_last(),
                )
            });
            let load_gpu = load_share * elapsed.as_secs_f64();
            let rows = [
                RowUsage {
                    id: "load",
                    cpu_seconds: load_cpu,
                    gpu_busy_seconds: load_gpu,
                },
                RowUsage {
                    id: "other",
                    cpu_seconds: (machine_cpu - load_cpu).max(0.0),
                    gpu_busy_seconds: 0.0,
                },
            ];
            let result = self.energy.tick(elapsed, &rows);
            self.observed.push(Observed {
                phase,
                package_watts,
                load_cores: load_cpu / elapsed.as_secs_f64(),
                load_gpus: load_share,
                load_row_watts: result.rows["load"].watts.unwrap_or(0.0),
            });
        }
    }

    fn phase_ticks(&self, phase_index: usize) -> &[Observed] {
        let phases = [IDLE_TICKS, LOAD_TICKS, IDLE_TICKS, LOAD_TICKS, IDLE_TICKS];
        let start: usize = phases[..phase_index].iter().sum();
        &self.observed[start..start + phases[phase_index]]
    }

    fn mean(&self, phase_index: usize, from_tick: usize, value: fn(&Observed) -> f64) -> f64 {
        let ticks = &self.phase_ticks(phase_index)[from_tick..];
        ticks.iter().map(value).sum::<f64>() / ticks.len() as f64
    }

    fn report_load(&self, phase_index: usize) {
        let idle = f64::midpoint(
            self.mean(phase_index - 1, SETTLE_TICKS, |o| o.package_watts),
            self.mean(phase_index + 1, SETTLE_TICKS, |o| o.package_watts),
        );
        let loaded = self.mean(phase_index, SETTLE_TICKS, |o| o.package_watts);
        let claimed = self.mean(phase_index, FULL_WINDOW_TICKS, |o| o.load_row_watts);
        let cores = self.mean(phase_index, SETTLE_TICKS, |o| o.load_cores);
        let gpus = self.mean(phase_index, SETTLE_TICKS, |o| o.load_gpus);
        let measured = loaded - idle;
        let phase = self.phase_ticks(phase_index)[0].phase;
        println!(
            "{phase}: busy cores {cores:.2}, gpu {gpus:.2}; package idle {idle:.2} W, \
             loaded {loaded:.2} W, change {measured:.2} W; row claims {claimed:.2} W \
             ({:+.0}%)",
            100.0 * (claimed - measured) / measured
        );
    }
}

#[test]
#[ignore = "runs real loads for 80 s on this machine and needs mars-energy.socket"]
fn known_loads_match_the_package_meter() {
    let state = env::temp_dir().join("mars-energy-accuracy");
    fs::create_dir_all(&state).unwrap();
    let energy = Energy::open_under(Path::new("/"), &state);
    let machine = MachineCpu::new(Path::new("/"));
    let machine_busy = machine.busy_seconds().unwrap();
    let mut run = Run {
        energy,
        machine,
        machine_busy,
        package: package_reading(),
        last: Instant::now(),
        observed: Vec::new(),
    };
    run.phase("idle", IDLE_TICKS, None);
    let mut core = LoadProcess::start(&BUSY_CORE);
    run.phase("one busy core", LOAD_TICKS, Some(&mut core));
    core.stop();
    run.phase("idle", IDLE_TICKS, None);
    let mut gpu = LoadProcess::start(&GPU_BLUR);
    run.phase("gpu blur", LOAD_TICKS, Some(&mut gpu));
    gpu.stop();
    run.phase("idle", IDLE_TICKS, None);
    let rates = run.energy.models.package.rates();
    println!(
        "idle floor {:.2} W; a = {:.2} W per busy core, b = {:.2} W per busy GPU; fit error {:?}",
        run.energy.models.package.idle_watts().unwrap(),
        rates.per_busy_core,
        rates.per_busy_gpu,
        run.energy.window.fit_error_watts(),
    );
    run.report_load(1);
    run.report_load(3);
    run.energy.close();
}
