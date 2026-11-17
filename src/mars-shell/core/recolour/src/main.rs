mod arguments;
mod cover;
mod picture;
mod recolour;

use std::fs;
use std::process::ExitCode;

use anyhow::Context;

use arguments::Arguments;
use picture::Picture;

fn main() -> ExitCode {
    let arguments = match Arguments::from_args() {
        Ok(arguments) => arguments,
        Err(error) => {
            report(&error.to_string());
            report(arguments::USAGE);
            return ExitCode::from(2);
        }
    };
    match recoloured_file(&arguments) {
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
    eprintln!("mars-recolour: {text}");
}

fn recoloured_file(arguments: &Arguments) -> anyhow::Result<()> {
    let data = fs::read(&arguments.input)
        .with_context(|| format!("reading {}", arguments.input.display()))?;
    let mut picture = Picture::decoded(&data)
        .with_context(|| format!("decoding {}", arguments.input.display()))?;
    drop(data);
    if let Some(size) = arguments.cover {
        picture = cover::covering(picture, size);
    }
    if let Some(palette) = &arguments.palette {
        recolour::recolour_in_place(&mut picture, palette, arguments.strength);
    }
    picture
        .save(&arguments.output)
        .with_context(|| format!("writing {}", arguments.output.display()))
}
