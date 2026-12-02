mod arguments;
mod depth_map;
mod estimator;
mod facts;
mod flat_check;
mod model_input;
mod peak_memory;

use std::fs;
use std::process::ExitCode;
use std::time::Instant;

use anyhow::Context;
use mars_picture::Picture;

use arguments::Arguments;
use facts::Facts;
use model_input::ModelInput;

fn main() -> ExitCode {
    let arguments = match Arguments::from_args() {
        Ok(arguments) => arguments,
        Err(error) => {
            report(&error.to_string());
            report(arguments::USAGE);
            return ExitCode::from(2);
        }
    };
    match depth_files(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            report(&format!("{error:#}"));
            ExitCode::FAILURE
        }
    }
}

#[expect(
    clippy::print_stderr,
    reason = "a child process tells its parent why it failed on stderr"
)]
fn report(text: &str) {
    eprintln!("mars-depth: {text}");
}

fn depth_files(arguments: &Arguments) -> anyhow::Result<()> {
    let started = Instant::now();
    let data = fs::read(&arguments.input)
        .with_context(|| format!("reading {}", arguments.input.display()))?;
    let picture = Picture::decoded(&data)
        .with_context(|| format!("decoding {}", arguments.input.display()))?;
    drop(data);
    let input = ModelInput::from_picture(picture);
    let depth = estimator::estimated_depth(&arguments.model, input)
        .with_context(|| format!("running {}", arguments.model.display()))?;
    let normalised = depth.normalised();
    let flatness = flat_check::flatness(&normalised.map);
    let smoothed = normalised.map.smoothed();
    smoothed
        .to_grey_picture()
        .save_png(&arguments.map)
        .with_context(|| format!("writing {}", arguments.map.display()))?;
    let took = started.elapsed();
    Facts::of(
        &arguments.model_name,
        &smoothed,
        flatness,
        normalised.spread,
        took,
    )
    .save(&arguments.facts)
    .with_context(|| format!("writing {}", arguments.facts.display()))
}
