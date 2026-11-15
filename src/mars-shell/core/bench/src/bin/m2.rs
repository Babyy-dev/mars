#![expect(clippy::print_stdout, reason = "a measurement: it prints its results")]

use std::env;
use std::future;
use std::path::Path;
use std::time::Instant;

use mars_core_bench::{Run, report, run_of};
use mars_core_proto::Role;
use mars_core_proto::client::Client;
use serde_json::json;
use tokio::runtime::Runtime;
use zbus::{Connection, Proxy};

const RUNS: usize = 5;
const PER_RUN: usize = 10_000;
const WARM_UP_CALLS: usize = 200;
const OBJECT_PATH: &str = "/org/mars/Bench";
const INTERFACE: &str = "org.mars.Bench1";

struct Bench;

#[zbus::interface(name = "org.mars.Bench1")]
impl Bench {
    #[expect(
        clippy::unused_self,
        reason = "zbus serves methods of an object, so Ping takes &self"
    )]
    fn ping(&self) {}
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let label = env::var("M2_LABEL").unwrap_or_default();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["core", socket] => {
            let runs = core_round_trips(Path::new(socket))?;
            println!("{}", report(&format!("core.ping round trip{label}"), &runs));
        }
        ["zbus-server"] => runtime()?.block_on(serve_ping())?,
        ["zbus", destination] => {
            let runs = runtime()?.block_on(zbus_round_trips(destination))?;
            let case = format!("zbus Ping round trip via dbus-broker{label}");
            println!("{}", report(&case, &runs));
        }
        _ => anyhow::bail!("usage: m2 core SOCKET | m2 zbus-server | m2 zbus UNIQUE_NAME"),
    }
    Ok(())
}

fn runtime() -> anyhow::Result<Runtime> {
    Ok(tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?)
}

fn core_round_trips(socket: &Path) -> anyhow::Result<Vec<Run>> {
    let mut client = Client::connect(socket, Role::Ctl)?;
    for _ in 0..WARM_UP_CALLS {
        client.call("core.ping", json!({}))??;
    }
    let mut runs = Vec::new();
    for _ in 0..RUNS {
        let mut samples = Vec::with_capacity(PER_RUN);
        for _ in 0..PER_RUN {
            let started = Instant::now();
            client.call("core.ping", json!({}))??;
            samples.push(started.elapsed());
        }
        runs.push(run_of(samples));
    }
    Ok(runs)
}

async fn serve_ping() -> anyhow::Result<()> {
    let connection = zbus::connection::Builder::session()?
        .serve_at(OBJECT_PATH, Bench)?
        .build()
        .await?;
    println!(
        "{}",
        connection
            .unique_name()
            .expect("a bus connection has a unique name")
    );
    future::pending::<()>().await;
    Ok(())
}

async fn zbus_round_trips(destination: &str) -> anyhow::Result<Vec<Run>> {
    let connection = Connection::session().await?;
    let proxy = Proxy::new(&connection, destination.to_string(), OBJECT_PATH, INTERFACE).await?;
    for _ in 0..WARM_UP_CALLS {
        proxy.call_method("Ping", &()).await?;
    }
    let mut runs = Vec::new();
    for _ in 0..RUNS {
        let mut samples = Vec::with_capacity(PER_RUN);
        for _ in 0..PER_RUN {
            let started = Instant::now();
            proxy.call_method("Ping", &()).await?;
            samples.push(started.elapsed());
        }
        runs.push(run_of(samples));
    }
    Ok(runs)
}
