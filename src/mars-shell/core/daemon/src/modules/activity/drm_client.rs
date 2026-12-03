use std::collections::BTreeMap;
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::time::Duration;

const DRIVER: &str = "drm-driver";
const CLIENT_ID: &str = "drm-client-id";
const DEVICE: &str = "drm-pdev";
const CYCLES: &str = "drm-cycles-";
const TOTAL_CYCLES: &str = "drm-total-cycles-";
const ENGINE_CAPACITY: &str = "drm-engine-capacity-";
const ENGINE_TIME: &str = "drm-engine-";
const RESIDENT: &str = "drm-resident-";
const SHARED: &str = "drm-shared-";
const HOLDERS_OF_A_SHARED_BUFFER: u64 = 2;
const DRM_DEVICES: &str = "/dev/dri/";
const BYTES_PER_KIB: u64 = 1 << 10;
const BYTES_PER_MIB: u64 = 1 << 20;
const BYTES_PER_GIB: u64 = 1 << 30;
const FULLY_BUSY: f64 = 1.0;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct ClientKey {
    pub device: String,
    pub id: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Engine {
    busy: u64,
    total_cycles: Option<u64>,
    capacity: u64,
}

impl Default for Engine {
    fn default() -> Engine {
        Engine {
            busy: 0,
            total_cycles: None,
            capacity: 1,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DrmClient {
    pub key: ClientKey,
    pub resident_bytes: u64,
    pub shared_bytes: u64,
    engines: BTreeMap<String, Engine>,
}

impl DrmClient {
    #[must_use]
    pub(super) fn parse(fdinfo: &str) -> Option<DrmClient> {
        let fields: Vec<(&str, &str)> = fdinfo
            .lines()
            .filter_map(|line| line.split_once(':'))
            .map(|(key, value)| (key.trim(), value.trim()))
            .collect();
        let field = |name: &str| fields.iter().find(|(key, _)| *key == name).map(|(_, v)| *v);
        field(DRIVER)?;
        let id = field(CLIENT_ID)?.parse().ok()?;
        let mut client = DrmClient {
            key: ClientKey {
                device: field(DEVICE).unwrap_or_default().to_string(),
                id,
            },
            resident_bytes: 0,
            shared_bytes: 0,
            engines: BTreeMap::new(),
        };
        for (key, value) in &fields {
            client.add_field(key, value);
        }
        Some(client)
    }

    fn add_field(&mut self, key: &str, value: &str) {
        let number = || leading_number(value);
        if key.starts_with(RESIDENT) {
            self.resident_bytes += bytes(value);
        } else if key.starts_with(SHARED) {
            self.shared_bytes += bytes(value);
        } else if let Some(engine) = key.strip_prefix(TOTAL_CYCLES) {
            self.engine(engine).total_cycles = Some(number());
        } else if let Some(engine) = key.strip_prefix(CYCLES) {
            self.engine(engine).busy = number();
        } else if let Some(engine) = key.strip_prefix(ENGINE_CAPACITY) {
            self.engine(engine).capacity = number().max(1);
        } else if let Some(engine) = key.strip_prefix(ENGINE_TIME) {
            self.engine(engine).busy = number();
        }
    }

    fn engine(&mut self, name: &str) -> &mut Engine {
        self.engines.entry(name.to_string()).or_default()
    }
}

#[must_use]
pub(super) fn busy_share<'client>(
    now: impl IntoIterator<Item = &'client DrmClient>,
    earlier: &HashMap<ClientKey, DrmClient>,
    elapsed: Duration,
) -> f64 {
    let mut engines_busy: HashMap<(&str, &str), f64> = HashMap::new();
    for client in now {
        let Some(before) = earlier.get(&client.key) else {
            continue;
        };
        for (name, engine) in &client.engines {
            let Some(engine_before) = before.engines.get(name) else {
                continue;
            };
            *engines_busy
                .entry((client.key.device.as_str(), name.as_str()))
                .or_default() += engine_share(engine_before, engine, elapsed);
        }
    }
    engines_busy
        .into_values()
        .map(|busy| busy.min(FULLY_BUSY))
        .fold(0.0, f64::max)
}

#[must_use]
pub(super) fn resident_bytes<'client>(
    clients: impl IntoIterator<Item = &'client DrmClient>,
) -> u64 {
    clients
        .into_iter()
        .map(|client| client.resident_bytes)
        .sum()
}

#[must_use]
pub(super) fn resident_bytes_shared_once<'client>(
    clients: impl IntoIterator<Item = &'client DrmClient>,
) -> u64 {
    let mut resident = 0;
    let mut shared = 0;
    for client in clients {
        resident += client.resident_bytes;
        shared += client.shared_bytes.min(client.resident_bytes);
    }
    let counted_by_the_other_holder = shared / HOLDERS_OF_A_SHARED_BUFFER;
    resident.saturating_sub(counted_by_the_other_holder)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "counter deltas over one second stay far below 2^52"
)]
fn engine_share(before: &Engine, now: &Engine, elapsed: Duration) -> f64 {
    let busy = now.busy.saturating_sub(before.busy) as f64;
    let span = match (before.total_cycles, now.total_cycles) {
        (Some(before), Some(now)) => now.saturating_sub(before) as f64,
        _ => elapsed.as_nanos() as f64,
    };
    if span <= 0.0 {
        return 0.0;
    }
    (busy / span / now.capacity as f64).min(FULLY_BUSY)
}

fn leading_number(value: &str) -> u64 {
    value
        .split_whitespace()
        .next()
        .and_then(|number| number.parse().ok())
        .unwrap_or(0)
}

fn bytes(value: &str) -> u64 {
    let unit = match value.split_whitespace().nth(1) {
        Some("KiB") => BYTES_PER_KIB,
        Some("MiB") => BYTES_PER_MIB,
        Some("GiB") => BYTES_PER_GIB,
        _ => 1,
    };
    leading_number(value) * unit
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Descriptor {
    pub name: OsString,
    pub key: ClientKey,
}

#[must_use]
pub(super) fn open_descriptor_count(proc_root: &Path, pid: u32) -> u64 {
    let descriptors = proc_root.join(pid.to_string()).join("fd");
    fs::metadata(descriptors).map_or(0, |metadata| metadata.len())
}

#[must_use]
pub(super) fn drm_descriptors(proc_root: &Path, pid: u32) -> Vec<Descriptor> {
    let process = proc_root.join(pid.to_string());
    let Ok(descriptors) = fs::read_dir(process.join("fd")) else {
        return Vec::new();
    };
    let mut one_per_client: Vec<Descriptor> = Vec::new();
    for descriptor in descriptors.filter_map(Result::ok) {
        let is_drm =
            fs::read_link(descriptor.path()).is_ok_and(|target| target.starts_with(DRM_DEVICES));
        if !is_drm {
            continue;
        }
        let name = descriptor.file_name();
        let Some(client) = read_client(proc_root, pid, &name) else {
            continue;
        };
        if one_per_client.iter().all(|found| found.key != client.key) {
            one_per_client.push(Descriptor {
                name,
                key: client.key,
            });
        }
    }
    one_per_client
}

#[must_use]
pub(super) fn read_client(proc_root: &Path, pid: u32, descriptor: &OsString) -> Option<DrmClient> {
    let path = proc_root
        .join(pid.to_string())
        .join("fdinfo")
        .join(descriptor);
    DrmClient::parse(&fs::read_to_string(path).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xe(cycles: u64, total: u64, resident_kib: u64) -> String {
        format!(
            "pos:\t0\ndrm-driver:\txe\ndrm-client-id:\t1715\ndrm-pdev:\t0000:00:02.0\n\
             drm-resident-system:\t0\ndrm-resident-gtt:\t{resident_kib} KiB\n\
             drm-cycles-rcs:\t0\ndrm-total-cycles-rcs:\t{total}\n\
             drm-cycles-ccs:\t{cycles}\ndrm-total-cycles-ccs:\t{total}\n"
        )
    }

    fn client_on(device: &str, id: u64, engine: &str, cycles: u64, total: u64) -> DrmClient {
        DrmClient::parse(&format!(
            "drm-driver:\txe\ndrm-client-id:\t{id}\ndrm-pdev:\t{device}\n\
             drm-cycles-{engine}:\t{cycles}\ndrm-total-cycles-{engine}:\t{total}\n"
        ))
        .unwrap()
    }

    fn share_between(before: &[DrmClient], now: &[DrmClient]) -> f64 {
        let earlier: HashMap<ClientKey, DrmClient> = before
            .iter()
            .map(|client| (client.key.clone(), client.clone()))
            .collect();
        busy_share(now, &earlier, Duration::from_secs(1))
    }

    fn close(share: f64, expected: f64) -> bool {
        (share - expected).abs() < 1e-9
    }

    #[test]
    fn xe_share_is_the_busiest_engine_over_its_total_cycles() {
        let before = DrmClient::parse(&xe(1000, 10_000, 3_900_000)).unwrap();
        let now = DrmClient::parse(&xe(1500, 11_000, 3_900_000)).unwrap();
        assert_eq!(now.key.id, 1715);
        assert_eq!(now.resident_bytes, 3_900_000 * 1024);
        assert!(close(share_between(&[before], &[now]), 0.5));
    }

    #[test]
    fn clients_busy_on_different_engines_show_the_busiest_engine_not_the_sum() {
        let gpu = "0000:00:02.0";
        let before = [
            client_on(gpu, 1, "rcs", 0, 0),
            client_on(gpu, 2, "vcs", 0, 0),
        ];
        let now = [
            client_on(gpu, 1, "rcs", 300, 1000),
            client_on(gpu, 2, "vcs", 400, 1000),
        ];
        let share = share_between(&before, &now);
        assert!(close(share, 0.4), "{share}");
    }

    #[test]
    fn clients_on_one_engine_add_up_to_fully_busy() {
        let gpu = "0000:00:02.0";
        let before = [
            client_on(gpu, 1, "rcs", 0, 0),
            client_on(gpu, 2, "rcs", 0, 0),
        ];
        let shared_engine = [
            client_on(gpu, 1, "rcs", 300, 1000),
            client_on(gpu, 2, "rcs", 400, 1000),
        ];
        assert!(close(share_between(&before, &shared_engine), 0.7));
        let overfull = [
            client_on(gpu, 1, "rcs", 700, 1000),
            client_on(gpu, 2, "rcs", 600, 1000),
        ];
        assert!(close(share_between(&before, &overfull), FULLY_BUSY));
    }

    #[test]
    fn two_gpus_show_the_busier_one_not_their_sum() {
        let before = [
            client_on("0000:00:02.0", 1, "rcs", 0, 0),
            client_on("0000:03:00.0", 1, "rcs", 0, 0),
        ];
        let now = [
            client_on("0000:00:02.0", 1, "rcs", 600, 1000),
            client_on("0000:03:00.0", 1, "rcs", 500, 1000),
        ];
        let share = share_between(&before, &now);
        assert!(close(share, 0.6), "{share}");
    }

    #[test]
    fn a_buffer_shared_with_the_compositor_counts_once_in_the_machine_total() {
        let app = DrmClient::parse(
            "drm-driver:\txe\ndrm-client-id:\t1\n\
             drm-resident-system:\t139540 KiB\ndrm-shared-system:\t40 MiB\n\
             drm-resident-gtt:\t41420 KiB\ndrm-shared-gtt:\t40 MiB\n",
        )
        .unwrap();
        let compositor = DrmClient::parse(
            "drm-driver:\txe\ndrm-client-id:\t2\n\
             drm-resident-system:\t80 MiB\ndrm-shared-system:\t80 MiB\n",
        )
        .unwrap();
        let app_bytes = (139_540 + 41_420) << 10;
        assert_eq!(app.resident_bytes, app_bytes);
        assert_eq!(app.shared_bytes, 80 << 20);
        assert_eq!(resident_bytes([&app]), app_bytes);
        assert_eq!(resident_bytes([&app, &compositor]), app_bytes + (80 << 20));
        assert_eq!(resident_bytes_shared_once([&app, &compositor]), app_bytes);
    }

    #[test]
    fn shared_buffers_that_are_not_resident_take_nothing_more_off_than_is_held() {
        let mostly_swapped_out = DrmClient::parse(
            "drm-driver:\txe\ndrm-client-id:\t1\n\
             drm-resident-system:\t10 MiB\ndrm-shared-system:\t80 MiB\n",
        )
        .unwrap();
        assert_eq!(resident_bytes_shared_once([&mostly_swapped_out]), 5 << 20);
    }

    #[test]
    fn i915_share_is_engine_time_over_wall_time_and_capacity() {
        let fdinfo = |ns: u64| {
            format!(
                "drm-driver:\ti915\ndrm-client-id:\t7\ndrm-engine-render:\t{ns} ns\n\
                 drm-engine-capacity-video:\t2\ndrm-engine-video:\t{ns} ns\n\
                 drm-resident-system0:\t2 MiB\n"
            )
        };
        let before = DrmClient::parse(&fdinfo(0)).unwrap();
        let now = DrmClient::parse(&fdinfo(250_000_000)).unwrap();
        assert_eq!(now.resident_bytes, 2 << 20);
        assert!(close(share_between(&[before], &[now]), 0.25));
    }

    #[test]
    fn a_file_without_a_driver_is_no_client() {
        assert_eq!(DrmClient::parse("pos:\t0\nflags:\t02\n"), None);
    }

    #[test]
    fn descriptors_of_one_client_are_kept_once_and_non_drm_links_are_skipped() {
        let root = std::env::temp_dir().join(format!("activity-drm-{}", std::process::id()));
        let process = root.join("42");
        fs::create_dir_all(process.join("fd")).unwrap();
        fs::create_dir_all(process.join("fdinfo")).unwrap();
        for (descriptor, target, client) in [
            ("3", "/dev/dri/renderD128", 7),
            ("4", "/dev/dri/renderD128", 7),
            ("5", "/dev/dri/renderD128", 9),
            ("6", "/tmp/not-a-gpu", 11),
        ] {
            std::os::unix::fs::symlink(target, process.join("fd").join(descriptor)).unwrap();
            let info = format!("drm-driver:\txe\ndrm-client-id:\t{client}\n");
            fs::write(process.join("fdinfo").join(descriptor), info).unwrap();
        }
        let mut ids: Vec<u64> = drm_descriptors(&root, 42)
            .iter()
            .map(|descriptor| descriptor.key.id)
            .collect();
        ids.sort_unstable();
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(ids, [7, 9]);
    }
}
