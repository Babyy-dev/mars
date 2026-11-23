use std::collections::BTreeMap;
use std::collections::HashMap;
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;
use std::time::Instant;

use super::cgroup;
use super::drm_client::ClientKey;
use super::drm_client::Descriptor;
use super::drm_client::DrmClient;
use super::drm_client::drm_descriptors;
use super::drm_client::read_client;
use super::layout::Places;
use super::layout::Window;
use super::process::ProcessReading;
use super::process::process_name;
use super::row::Row;
use super::row::RowKind;
use super::smoothing::Smoothed;

const HEAVY_PROCESS_SHARE: f64 = 0.01;
const HEAVY_PROCESS_BYTES: u64 = 100 << 20;
const PROCESS_ID: &str = "process/";
const FULLY_BUSY: f64 = 1.0;
const RESCAN_DESCRIPTORS: Duration = Duration::from_mins(1);
const RESCANS_PER_TICK: usize = 8;
const NEW_SCANS_PER_TICK: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Levels {
    Read,
    Keep,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Usage {
    pub cpu_share: f64,
    pub memory_bytes: u64,
    pub gpu_share: f64,
    pub gpu_memory_bytes: u64,
    pub cpu_seconds: f64,
    pub gpu_busy_seconds: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum ChildKind {
    Account,
    Window { address: String },
    Process,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct ChildSample {
    pub id: String,
    pub kind: ChildKind,
    pub name: String,
    pub usage: Usage,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct RowSample {
    pub usage: Usage,
    pub children: Vec<ChildSample>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Sample {
    pub rows: Vec<RowSample>,
    pub gpu_share: f64,
    pub gpu_memory_bytes: u64,
    pub elapsed: Duration,
}

#[derive(Clone, Copy, Debug, Default)]
struct GpuUse {
    share: f64,
    memory_bytes: u64,
}

struct Measured {
    cpu_time: Duration,
    memory_bytes: u64,
    gpu: GpuUse,
}

pub(super) struct Sampler {
    places: Places,
    threads: u32,
    last_tick: Option<Instant>,
    cpu_times: HashMap<String, Duration>,
    smoothed: HashMap<String, Smoothed>,
    clients: HashMap<ClientKey, DrmClient>,
    clients_read: Option<Instant>,
    machine_gpu: GpuUse,
    gpu: HashMap<String, GpuUse>,
    drm_descriptors: HashMap<u32, ScannedDescriptors>,
    memory_bytes: HashMap<String, u64>,
    heavy_processes: HashMap<String, Vec<ChildSample>>,
    process_marks: HashMap<u32, ProcessMark>,
}

struct ScannedDescriptors {
    descriptors: Vec<Descriptor>,
    scanned: Instant,
}

struct ProcessMark {
    cpu_time: Duration,
    clients: HashMap<ClientKey, DrmClient>,
    at: Instant,
}

struct Tick {
    now: Instant,
    elapsed: Duration,
    levels: Levels,
    gpu_span: Duration,
    rescans_left: usize,
    new_scans_left: usize,
    pid_clients: HashMap<u32, Vec<DrmClient>>,
    seen_clients: HashMap<ClientKey, DrmClient>,
    read_clients: HashMap<ClientKey, DrmClient>,
    cpu_times: HashMap<String, Duration>,
}

impl Sampler {
    #[must_use]
    pub(super) fn new(places: Places, threads: u32) -> Sampler {
        Sampler {
            places,
            threads: threads.max(1),
            last_tick: None,
            cpu_times: HashMap::new(),
            smoothed: HashMap::new(),
            clients: HashMap::new(),
            clients_read: None,
            machine_gpu: GpuUse::default(),
            gpu: HashMap::new(),
            drm_descriptors: HashMap::new(),
            memory_bytes: HashMap::new(),
            heavy_processes: HashMap::new(),
            process_marks: HashMap::new(),
        }
    }

    pub(super) fn sample(&mut self, rows: &[Row], windows: &[Window], levels: Levels) -> Sample {
        let now = Instant::now();
        let mut tick = Tick {
            now,
            elapsed: self.last_tick.map_or(Duration::ZERO, |last| now - last),
            levels,
            gpu_span: self.clients_read.map_or(Duration::ZERO, |read| now - read),
            rescans_left: RESCANS_PER_TICK,
            new_scans_left: new_scans_allowed(self.clients_read.is_none()),
            pid_clients: HashMap::new(),
            seen_clients: HashMap::new(),
            read_clients: HashMap::new(),
            cpu_times: HashMap::new(),
        };
        if levels == Levels::Read {
            self.memory_bytes.clear();
            self.gpu.clear();
            self.heavy_processes.clear();
        }
        let samples = rows
            .iter()
            .map(|row| self.row_sample(&mut tick, row, windows))
            .collect();
        if levels == Levels::Read {
            self.machine_gpu = GpuUse {
                share: busy_share(tick.seen_clients.values(), &self.clients, tick.gpu_span),
                memory_bytes: resident_bytes(tick.seen_clients.values()),
            };
            self.clients_read = Some(now);
            self.clients = tick.seen_clients;
            self.drm_descriptors
                .retain(|pid, _| tick.pid_clients.contains_key(pid));
            self.process_marks
                .retain(|pid, _| tick.pid_clients.contains_key(pid));
        }
        self.last_tick = Some(now);
        self.smoothed
            .retain(|id, _| tick.cpu_times.contains_key(id));
        self.cpu_times = tick.cpu_times;
        Sample {
            rows: samples,
            gpu_share: self.machine_gpu.share,
            gpu_memory_bytes: self.machine_gpu.memory_bytes,
            elapsed: tick.elapsed,
        }
    }

    fn row_sample(&mut self, tick: &mut Tick, row: &Row, windows: &[Window]) -> RowSample {
        let measured = self.measure_cgroups(tick, &row.id, &row.cgroups, &row.pids);
        let usage = self.usage(tick, &row.id, &measured);
        let mut children: Vec<ChildSample> = row
            .accounts
            .iter()
            .map(|account| {
                let cgroup = account.cgroup.as_slice();
                let measured = self.measure_cgroups(tick, &account.id, cgroup, &account.pids);
                ChildSample {
                    id: account.id.clone(),
                    kind: ChildKind::Account,
                    name: account.name.clone(),
                    usage: self.usage(tick, &account.id, &measured),
                }
            })
            .collect();
        if row.kind == RowKind::App {
            children.extend(window_children(windows, &row.pids));
            if tick.levels == Levels::Read {
                let heavy = self.heavy_processes(tick, &row.pids, windows);
                self.heavy_processes.insert(row.id.clone(), heavy);
            }
            children.extend(
                self.heavy_processes
                    .get(&row.id)
                    .into_iter()
                    .flatten()
                    .cloned(),
            );
        }
        RowSample { usage, children }
    }

    fn measure_cgroups(
        &mut self,
        tick: &mut Tick,
        id: &str,
        cgroups: &[PathBuf],
        pids: &[u32],
    ) -> Measured {
        let cpu_time = cgroups
            .iter()
            .filter_map(|cgroup| cgroup::cpu_time(cgroup))
            .sum();
        let memory_bytes = match tick.levels {
            Levels::Read => {
                let bytes = cgroups
                    .iter()
                    .map(|cgroup| cgroup::private_memory_bytes(cgroup))
                    .sum();
                self.memory_bytes.insert(id.to_string(), bytes);
                bytes
            }
            Levels::Keep => self.memory_bytes.get(id).copied().unwrap_or(0),
        };
        let gpu = match tick.levels {
            Levels::Read => {
                let clients = self.clients_of_pids(tick, pids);
                let gpu = GpuUse {
                    share: busy_share(clients.values(), &self.clients, tick.gpu_span),
                    memory_bytes: resident_bytes(clients.values()),
                };
                self.gpu.insert(id.to_string(), gpu);
                gpu
            }
            Levels::Keep => self.gpu.get(id).copied().unwrap_or_default(),
        };
        Measured {
            cpu_time,
            memory_bytes,
            gpu,
        }
    }

    fn clients_of_pids(&mut self, tick: &mut Tick, pids: &[u32]) -> BTreeMap<ClientKey, DrmClient> {
        let mut clients = BTreeMap::new();
        for pid in pids {
            if !tick.pid_clients.contains_key(pid) {
                let read = self.read_clients(tick, *pid);
                tick.pid_clients.insert(*pid, read);
            }
            let of_pid = &tick.pid_clients[pid];
            for client in of_pid {
                clients
                    .entry(client.key.clone())
                    .or_insert_with(|| client.clone());
            }
        }
        for (key, client) in &clients {
            tick.seen_clients
                .entry(key.clone())
                .or_insert_with(|| client.clone());
        }
        clients
    }

    fn read_clients(&mut self, tick: &mut Tick, pid: u32) -> Vec<DrmClient> {
        let proc_root = &self.places.proc;
        let known = self.drm_descriptors.get(&pid);
        let stale = known.is_some_and(|scanned| {
            tick.now.saturating_duration_since(scanned.scanned) >= RESCAN_DESCRIPTORS
        });
        let scan_now = if known.is_none() {
            tick.new_scans_left > 0
        } else {
            stale && tick.rescans_left > 0
        };
        if scan_now {
            if known.is_none() {
                tick.new_scans_left -= 1;
            } else {
                tick.rescans_left -= 1;
            }
            let scanned = ScannedDescriptors {
                descriptors: drm_descriptors(proc_root, pid),
                scanned: tick.now,
            };
            self.drm_descriptors.insert(pid, scanned);
        }
        let Some(scanned) = self.drm_descriptors.get(&pid) else {
            return Vec::new();
        };
        let mut clients = Vec::new();
        for descriptor in &scanned.descriptors {
            if let Some(client) = tick.read_clients.get(&descriptor.key) {
                clients.push(client.clone());
            } else if let Some(client) = read_client(proc_root, pid, &descriptor.name) {
                tick.read_clients
                    .insert(descriptor.key.clone(), client.clone());
                clients.push(client);
            }
        }
        clients
    }

    fn usage(&mut self, tick: &mut Tick, id: &str, measured: &Measured) -> Usage {
        let cpu_spent = self.cpu_times.get(id).map_or(Duration::ZERO, |before| {
            measured.cpu_time.saturating_sub(*before)
        });
        tick.cpu_times.insert(id.to_string(), measured.cpu_time);
        let elapsed_seconds = tick.elapsed.as_secs_f64();
        let cpu_share = if elapsed_seconds > 0.0 {
            cpu_spent.as_secs_f64() / (elapsed_seconds * f64::from(self.threads))
        } else {
            0.0
        };
        let gpu_share = measured.gpu.share;
        let cpu_shown = self
            .smoothed
            .entry(id.to_string())
            .or_default()
            .add(cpu_share, elapsed_seconds);
        Usage {
            cpu_share: cpu_shown,
            memory_bytes: measured.memory_bytes,
            gpu_share,
            gpu_memory_bytes: measured.gpu.memory_bytes,
            cpu_seconds: cpu_spent.as_secs_f64(),
            gpu_busy_seconds: gpu_share * elapsed_seconds,
        }
    }

    fn heavy_processes(
        &mut self,
        tick: &Tick,
        pids: &[u32],
        windows: &[Window],
    ) -> Vec<ChildSample> {
        let window_pids: HashSet<u32> = windows.iter().map(|window| window.pid).collect();
        let mut heavy = Vec::new();
        for pid in pids.iter().filter(|pid| !window_pids.contains(pid)) {
            let Some(reading) = ProcessReading::of(&self.places.proc, *pid) else {
                continue;
            };
            let mark = ProcessMark {
                cpu_time: reading.cpu_time,
                clients: tick.pid_clients[pid]
                    .iter()
                    .map(|client| (client.key.clone(), client.clone()))
                    .collect(),
                at: tick.now,
            };
            let usage = process_usage(
                &mark,
                self.process_marks.get(pid),
                reading.memory_bytes,
                self.threads,
                tick.elapsed,
            );
            self.process_marks.insert(*pid, mark);
            if usage.cpu_share >= HEAVY_PROCESS_SHARE || usage.memory_bytes >= HEAVY_PROCESS_BYTES {
                heavy.push(ChildSample {
                    id: format!("{PROCESS_ID}{pid}"),
                    kind: ChildKind::Process,
                    name: process_name(&self.places.proc, *pid),
                    usage,
                });
            }
        }
        heavy
    }
}

fn process_usage(
    now: &ProcessMark,
    earlier: Option<&ProcessMark>,
    memory_bytes: u64,
    threads: u32,
    tick: Duration,
) -> Usage {
    let gpu_memory_bytes = resident_bytes(now.clients.values());
    let unknown_rates = Usage {
        memory_bytes,
        gpu_memory_bytes,
        ..Usage::default()
    };
    let Some(earlier) = earlier else {
        return unknown_rates;
    };
    let span = now.at.saturating_duration_since(earlier.at);
    if span.is_zero() {
        return unknown_rates;
    }
    let threads = f64::from(threads);
    let cpu_spent = now.cpu_time.saturating_sub(earlier.cpu_time);
    let cpu_share = cpu_spent.as_secs_f64() / (span.as_secs_f64() * threads);
    let gpu_share = busy_share(now.clients.values(), &earlier.clients, span);
    let tick_seconds = tick.as_secs_f64();
    Usage {
        cpu_share,
        memory_bytes,
        gpu_share,
        gpu_memory_bytes,
        cpu_seconds: cpu_share * threads * tick_seconds,
        gpu_busy_seconds: gpu_share * tick_seconds,
    }
}

fn new_scans_allowed(first_read: bool) -> usize {
    if first_read {
        usize::MAX
    } else {
        NEW_SCANS_PER_TICK
    }
}

fn resident_bytes<'client>(clients: impl IntoIterator<Item = &'client DrmClient>) -> u64 {
    clients
        .into_iter()
        .map(|client| client.resident_bytes)
        .sum()
}

fn busy_share<'client>(
    now: impl IntoIterator<Item = &'client DrmClient>,
    earlier: &HashMap<ClientKey, DrmClient>,
    elapsed: Duration,
) -> f64 {
    let busy: f64 = now
        .into_iter()
        .filter_map(|client| Some(client.busy_share_since(earlier.get(&client.key)?, elapsed)))
        .fold(0.0, |total, share| total + share);
    busy.min(FULLY_BUSY)
}

fn window_children(windows: &[Window], pids: &[u32]) -> Vec<ChildSample> {
    windows
        .iter()
        .filter(|window| pids.contains(&window.pid))
        .map(|window| ChildSample {
            id: window.address.clone(),
            kind: ChildKind::Window {
                address: window.address.clone(),
            },
            name: window.title.clone(),
            usage: Usage::default(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_read_scans_every_new_process_and_later_ones_are_capped() {
        assert_eq!(new_scans_allowed(true), usize::MAX);
        assert_eq!(new_scans_allowed(false), NEW_SCANS_PER_TICK);
    }
}
