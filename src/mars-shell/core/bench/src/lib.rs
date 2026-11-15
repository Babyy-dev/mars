use std::time::Duration;

#[derive(Debug, Clone)]
pub struct Run {
    pub median_us: f64,
    pub p95_us: f64,
    pub p99_us: f64,
    pub max_us: f64,
}

#[must_use]
pub fn run_of(mut samples: Vec<Duration>) -> Run {
    samples.sort();
    let microseconds = |sample: Duration| sample.as_secs_f64() * 1e6;
    let last = samples.len() - 1;
    let percentile =
        |percent: usize| microseconds(samples[(samples.len() * percent / 100).min(last)]);
    Run {
        median_us: percentile(50),
        p95_us: percentile(95),
        p99_us: percentile(99),
        max_us: microseconds(samples[last]),
    }
}

#[must_use]
pub fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

#[must_use]
pub fn report(case: &str, runs: &[Run]) -> String {
    let med = median(runs.iter().map(|run| run.median_us).collect());
    let p95 = median(runs.iter().map(|run| run.p95_us).collect());
    let p99 = median(runs.iter().map(|run| run.p99_us).collect());
    let worst_p95 = runs.iter().map(|run| run.p95_us).fold(0.0, f64::max);
    let worst_p99 = runs.iter().map(|run| run.p99_us).fold(0.0, f64::max);
    let max = runs.iter().map(|run| run.max_us).fold(0.0, f64::max);
    serde_json::json!({
        "case": case,
        "median_us": round(med), "p95_us": round(p95), "p99_us": round(p99),
        "worst_run_p95_us": round(worst_p95), "worst_run_p99_us": round(worst_p99), "max_us": round(max),
        "runs": runs.iter().map(|run| [round(run.median_us), round(run.p95_us), round(run.p99_us), round(run.max_us)]).collect::<Vec<_>>(),
    })
    .to_string()
}

fn round(microseconds: f64) -> f64 {
    (microseconds * 10.0).round() / 10.0
}
