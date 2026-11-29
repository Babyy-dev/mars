use std::env;
use std::io;
use std::path::Path;
use std::path::PathBuf;
use std::thread;

use crate::pacman::PACMAN_DB_FOLDER;
use crate::pacman::PackageDbs;
use crate::pacman::PackageDbsError;
use crate::pacman::TransactionWatch;
use crate::part_of_mars::PartOfMars;
use crate::restart_rule::RestartRule;

const PACMAN_DB_FOLDER_OVERRIDE: &str = "MARS_STORE_PACMAN_DB";

#[derive(Default)]
pub(crate) struct Live {
    pub(crate) packages: PackageDbs,
    pub(crate) part_of_mars: PartOfMars,
    pub(crate) restart: RestartRule,
}

impl Live {
    fn read(db_folder: &Path) -> Result<Live, PackageDbsError> {
        Ok(Live {
            packages: PackageDbs::read(db_folder)?,
            part_of_mars: PartOfMars::read(),
            restart: RestartRule::of_running_kernel(),
        })
    }

    #[must_use]
    pub(crate) fn is_removable(&self, package: &str) -> bool {
        self.packages.installed(package).is_some() && self.part_of_mars.lets_remove(package)
    }
}

#[must_use]
pub(crate) fn pacman_db_folder() -> PathBuf {
    env::var_os(PACMAN_DB_FOLDER_OVERRIDE)
        .map_or_else(|| PathBuf::from(PACMAN_DB_FOLDER), PathBuf::from)
}

pub(crate) fn read_now() -> Result<Live, PackageDbsError> {
    Live::read(&pacman_db_folder())
}

pub(crate) fn read_now_and_after_each_transaction(
    still_listening: impl Fn(Result<Live, PackageDbsError>) -> bool + Send + 'static,
) -> io::Result<()> {
    let db_folder = pacman_db_folder();
    thread::Builder::new()
        .name("packages".to_string())
        .spawn(move || {
            let watch = TransactionWatch::start(&db_folder).inspect_err(|error| {
                log::warn!("package changes show only after the Store restarts: {error}");
            });
            loop {
                if !still_listening(Live::read(&db_folder)) {
                    return;
                }
                let Ok(watch) = &watch else {
                    return;
                };
                if let Err(error) = watch.wait_for_transaction_end() {
                    log::warn!("waiting for pacman to finish: {error}");
                    return;
                }
            }
        })
        .map(drop)
}
