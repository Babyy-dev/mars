#![expect(clippy::print_stdout, reason = "a measurement: it prints its results")]

use std::env;
use std::path::Path;
use std::time::{Duration, Instant};

use mars_core_bench::{report, run_of};
use mars_core_proto::Role;
use mars_core_proto::client::Client;

const RUNS: usize = 5;
const CONNECTIONS_PER_RUN: usize = 200;
const DRAIN_WAIT: Duration = Duration::from_millis(1);

const BAR_TOPICS: [&str; 7] = [
    "theme",
    "hypr.workspaces",
    "hypr.monitors",
    "hypr.active",
    "claude.summary",
    "claude.sessions",
    "core.info",
];

fn main() -> anyhow::Result<()> {
    let socket = env::args().nth(1).expect("usage: m6 SOCKET");
    let socket = Path::new(&socket);
    let mut runs = Vec::new();
    let mut snapshot_bytes = 0;
    for _ in 0..RUNS {
        let mut samples = Vec::with_capacity(CONNECTIONS_PER_RUN);
        for _ in 0..CONNECTIONS_PER_RUN {
            let started = Instant::now();
            let mut client = Client::connect(socket, Role::Ctl)?;
            client.sub(&BAR_TOPICS)??;
            samples.push(started.elapsed());
            snapshot_bytes = 0;
            while let Ok(Some(msg)) = client.recv_timeout(DRAIN_WAIT) {
                snapshot_bytes += serde_json::to_vec(&msg)?.len();
            }
        }
        runs.push(run_of(samples));
    }
    let case = format!(
        "hello to all bar snapshots ({} topics, ~{snapshot_bytes} B)",
        BAR_TOPICS.len()
    );
    println!("{}", report(&case, &runs));
    Ok(())
}
