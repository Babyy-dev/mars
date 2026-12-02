mod annotation;
mod day;
mod refreshed;
mod repos;
mod squash;
mod state;
mod wanted_thumb;

use std::env;
use std::path::PathBuf;
use std::time::Duration;

use mars_fetch::http::Curl;
use mars_wallpaper_collections::MAX_PICTURE_BYTES;

use crate::day::Day;
use crate::refreshed::Refresh;
use crate::repos::Repos;
use crate::squash::Squashed;
use crate::state::State;

const USAGE: &str = "usage: mars-wallpaper-thumbs THEME_DIR OUT_DIR [--squash]";
const SQUASH: &str = "--squash";
const AGENT: &str = "mars-wallpaper-thumbs/1";
const MAX_TIME: Duration = Duration::from_mins(2);
const STALL_TIME: Duration = Duration::from_mins(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Run {
    Daily,
    Squash,
}

struct Arguments {
    theme: PathBuf,
    out: PathBuf,
    run: Run,
}

fn arguments() -> anyhow::Result<Arguments> {
    let mut paths = Vec::new();
    let mut run = Run::Daily;
    for argument in env::args_os().skip(1) {
        if argument == SQUASH {
            run = Run::Squash;
        } else {
            paths.push(PathBuf::from(argument));
        }
    }
    let [theme, out] = <[PathBuf; 2]>::try_from(paths).map_err(|_| anyhow::anyhow!(USAGE))?;
    Ok(Arguments { theme, out, run })
}

fn main() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
        .format(annotation::annotated)
        .init();
    let arguments = arguments()?;
    let offered = mars_wallpaper_collections::default_collections(&arguments.theme)?;
    for skipped in &offered.skipped_schemes {
        log::warn!("scheme skipped: {skipped}");
    }
    let repos = Repos::of(&offered.names);
    let mut state = State::read(&arguments.out)?;
    state.keep_only(&repos);
    let today = Day::today();
    let web = Curl::new(AGENT)
        .https_only()
        .within(MAX_TIME)
        .given_up_when_stalled_for(STALL_TIME)
        .up_to(MAX_PICTURE_BYTES);
    let refresh = Refresh {
        repos: &repos,
        out: &arguments.out,
        http: &web,
        run: arguments.run,
        today,
    };
    let refreshed = refresh.refreshed(&mut state)?;
    state.written(&arguments.out)?;
    log::info!("made {}, failed {}", refreshed.made, refreshed.failed);
    if arguments.run == Run::Daily {
        return Ok(());
    }
    match squash::squashed(&arguments.out, &refreshed, &offered.skipped_schemes)? {
        Squashed::Dropped { thumbs } => {
            state.forget_failures_not_in(&refreshed.live);
            log::info!("dropped {thumbs} thumbnails no collection names");
        }
        Squashed::KeptEveryThumb => {}
    }
    state.squashed_on(today);
    state.written(&arguments.out)
}
