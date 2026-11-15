#![expect(clippy::print_stdout, reason = "a measurement: it prints its results")]

use std::env;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use mars_core_bench::{report, run_of};
use mars_core_proto::Role;
use mars_core_proto::client::Client;
use mars_core_proto::mirror::Mirror;
use serde_json::{Value, json};

const RUNS: usize = 5;

struct Typist {
    client: Client,
    mirror: Mirror,
    generation: i64,
}

impl Typist {
    fn query_to_results(&mut self, text: &str) -> anyhow::Result<Duration> {
        self.generation += 1;
        let started = Instant::now();
        self.client.fire(
            "launcher.query",
            json!({"gen": self.generation, "text": text}),
        )?;
        while self.shown_generation() != Some(self.generation) {
            let msg = self.client.recv()?;
            self.mirror
                .apply(&msg)
                .map_err(|gap| anyhow::anyhow!("{gap:?}"))?;
        }
        Ok(started.elapsed())
    }

    fn shown_generation(&self) -> Option<i64> {
        self.mirror
            .get("launcher.results")
            .and_then(|results| results.get("gen"))
            .and_then(Value::as_i64)
    }
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let [socket, sequences_file] = args.as_slice() else {
        anyhow::bail!("usage: launcher SOCKET SEQUENCES.json")
    };
    let sequences: Vec<String> = serde_json::from_slice(&fs::read(sequences_file)?)?;
    let mut client = Client::connect(Path::new(socket), Role::Ctl)?;
    client.sub(&["launcher.results"])??;
    let mut typist = Typist {
        client,
        mirror: Mirror::new(),
        generation: 0,
    };
    let mut runs = Vec::new();
    let mut keystrokes = 0;
    for _ in 0..RUNS {
        let mut samples = Vec::new();
        for word in &sequences {
            let typed: Vec<(usize, char)> = word.char_indices().collect();
            for (start, letter) in typed {
                let text = &word[..start + letter.len_utf8()];
                samples.push(typist.query_to_results(text)?);
            }
        }
        keystrokes = samples.len();
        runs.push(run_of(samples));
    }
    let case = format!(
        "core: query to results at the client, {} sequences, {keystrokes} keystrokes",
        sequences.len()
    );
    println!("{}", report(&case, &runs));
    Ok(())
}
