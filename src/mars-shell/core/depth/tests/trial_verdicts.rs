#![expect(
    clippy::unwrap_used,
    reason = "a test stops at the first value it didn't expect, at the line that met it"
)]

use std::env;
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{self, Command};

use serde::Deserialize;
use sha2::{Digest, Sha256};

const VERDICTS: &str = include_str!("trial_verdicts.json");
const PICTURES_VARIABLE: &str = "MARS_DEPTH_TRIAL_PICTURES";
const MODEL_VARIABLE: &str = "MARS_DEPTH_MODEL";
const MEASURE_TOLERANCE: f64 = 1e-3;

#[derive(Deserialize)]
struct Expected {
    file: String,
    url: String,
    sha256: String,
    verdict: String,
    r2: f64,
    top: f64,
}

#[derive(Deserialize)]
struct Got {
    verdict: String,
    r2: f64,
    top: f64,
}

fn path_from(variable: &str) -> PathBuf {
    PathBuf::from(
        env::var_os(variable)
            .unwrap_or_else(|| panic!("set {variable}: see core/depth/CONTEXT.md")),
    )
}

fn sha256_of(path: &Path) -> String {
    Sha256::digest(fs::read(path).unwrap())
        .iter()
        .fold(String::new(), |mut hex, byte| {
            write!(hex, "{byte:02x}").unwrap();
            hex
        })
}

fn depth_facts(picture: &Path, model: &Path, scratch: &Path) -> Got {
    let map = scratch.join("map.png");
    let facts = scratch.join("facts.json");
    let run = Command::new(env!("CARGO_BIN_EXE_mars-depth"))
        .arg(picture)
        .arg(&map)
        .arg(&facts)
        .arg("--model")
        .arg(model)
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}: {}",
        picture.display(),
        String::from_utf8_lossy(&run.stderr)
    );
    serde_json::from_slice(&fs::read(&facts).unwrap()).unwrap()
}

#[test]
#[ignore = "needs the model, onnxruntime and the trial's pictures: core/depth/CONTEXT.md"]
fn the_trial_set_keeps_its_verdicts() {
    let pictures = path_from(PICTURES_VARIABLE);
    let model = path_from(MODEL_VARIABLE);
    let scratch = env::temp_dir().join(format!("mars-depth-trial-{}", process::id()));
    fs::create_dir_all(&scratch).unwrap();
    let expected: Vec<Expected> = serde_json::from_str(VERDICTS).unwrap();
    let mut changed_upstream = Vec::new();
    let mut differences = Vec::new();
    for picture in &expected {
        let path = pictures.join(&picture.file);
        if sha256_of(&path) != picture.sha256 {
            changed_upstream.push(picture.url.as_str());
            continue;
        }
        let got = depth_facts(&path, &model, &scratch);
        let measures_held = (got.r2 - picture.r2).abs() < MEASURE_TOLERANCE
            && (got.top - picture.top).abs() < MEASURE_TOLERANCE;
        if got.verdict != picture.verdict || !measures_held {
            differences.push(format!(
                "{}: {} r2 {:.4} top {:.4}, was {} r2 {:.4} top {:.4}",
                picture.file,
                got.verdict,
                got.r2,
                got.top,
                picture.verdict,
                picture.r2,
                picture.top
            ));
        }
    }
    fs::remove_dir_all(&scratch).ok();
    assert!(
        changed_upstream.is_empty(),
        "pictures that no longer match their sha256: {changed_upstream:#?}"
    );
    assert!(differences.is_empty(), "{differences:#?}");
}
