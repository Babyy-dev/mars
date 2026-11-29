mod aur;
mod cached_icons;
mod catalog_file;
mod image_queue;
mod images;
mod installed;
mod job;
mod live;
mod pacman;
mod pages;
mod part_of_mars;
mod plan;
mod restart_rule;
mod search;
mod serve;

use std::env;
use std::process::ExitCode;

const SERVE: &str = "serve";
const USAGE_EXIT: u8 = 2;

fn main() -> ExitCode {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let command = env::args().nth(1);
    if command.as_deref() != Some(SERVE) {
        log::error!("usage: mars-store serve");
        return ExitCode::from(USAGE_EXIT);
    }
    match serve::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            log::error!("talking to mars-core: {error}");
            ExitCode::FAILURE
        }
    }
}
