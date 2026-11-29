use std::collections::HashMap;
use std::collections::HashSet;
use std::env;
use std::fs;
use std::io;
use std::path::Path;
use std::process::Command;
use std::process::Stdio;
use std::time::Duration;

use mars_store_catalog::AurBuild;
use mars_store_catalog::aur_build_of;
use mars_store_catalog::package_name_of;
use thiserror::Error;

use super::pinned::PinError;
use super::pinned::Pinned;
use super::rpc;
use super::rpc::AurRecord;
use super::rpc::RpcError;
use super::srcinfo;
use crate::pacman::PackageDbs;
use crate::plan::user_folder;

const BUILD_TIMES_FILE: &str = "mars/store/aur-build-times";
const INSTALLED_FILE: &str = "mars/store/aur-installed";
const BASE_BUILD: Duration = Duration::from_mins(2);
const PER_HEAVY_TOOL: Duration = Duration::from_mins(6);
const MINUTE: Duration = Duration::from_mins(1);
const MOST_AUR_BUILDS: usize = 12;
const PACMAN: &str = "pacman";
const DEPTEST_SOME_MISSING: i32 = 127;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BuildTime {
    ReadyMade,
    About(Duration),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct BuildHistory {
    last_builds: HashMap<String, Duration>,
    installed_before: HashSet<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PlannedBuild {
    pub(crate) package: String,
    pub(crate) base: String,
    pub(crate) version: String,
    pub(crate) maintainer: Option<String>,
    pub(crate) commit: String,
    pub(crate) time: BuildTime,
    pub(crate) first_time: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct AurPlan {
    pub(crate) builds: Vec<PlannedBuild>,
    pub(crate) repo_depends: Vec<String>,
    pub(crate) repo_build_tools: Vec<String>,
}

#[derive(Debug, Error)]
pub(crate) enum AurPlanError {
    #[error(transparent)]
    Rpc(#[from] RpcError),
    #[error(transparent)]
    Pin(#[from] PinError),
    #[error("{0} is not in the AUR")]
    NotInAur(String),
    #[error("{needed_by} needs {dependency}, which is neither in Arch Linux nor in the AUR")]
    Unresolvable {
        needed_by: String,
        dependency: String,
    },
    #[error("{0} needs more than {MOST_AUR_BUILDS} AUR packages built")]
    TooMany(String),
    #[error("reading {package}'s build description: {source}")]
    SourceInfo {
        package: String,
        #[source]
        source: io::Error,
    },
    #[error("checking which dependencies are installed: {0}")]
    DepTest(#[source] io::Error),
}

#[must_use]
pub(crate) fn build_time(
    package: &str,
    build_tools: &[String],
    history: &BuildHistory,
) -> BuildTime {
    if aur_build_of(package) == AurBuild::Binary {
        return BuildTime::ReadyMade;
    }
    if let Some(&last) = history.last_builds.get(package) {
        return BuildTime::About(last);
    }
    let heavy = u32::try_from(heavy_tools(build_tools)).unwrap_or(u32::MAX);
    BuildTime::About(BASE_BUILD.saturating_add(PER_HEAVY_TOOL.saturating_mul(heavy)))
}

fn heavy_tools(build_tools: &[String]) -> usize {
    let names: Vec<&str> = build_tools
        .iter()
        .map(|tool| package_name_of(tool))
        .collect();
    let has = |wanted: &[&str]| names.iter().any(|name| wanted.contains(name));
    let has_prefix = |prefix: &str| names.iter().any(|name| name.starts_with(prefix));
    [
        has(&["rust", "cargo"]),
        has(&["go"]),
        has(&["nodejs", "npm"]) || has_prefix("electron"),
        has(&["cmake"]) && has_prefix("qt6"),
        has(&["chromium"]),
    ]
    .into_iter()
    .filter(|&present| present)
    .count()
}

impl BuildTime {
    #[must_use]
    pub(crate) fn minutes(self) -> Option<u64> {
        match self {
            BuildTime::ReadyMade => None,
            BuildTime::About(time) => Some(time.as_secs().div_ceil(MINUTE.as_secs()).max(1)),
        }
    }
}

impl BuildHistory {
    #[must_use]
    pub(crate) fn read() -> BuildHistory {
        let state = user_folder("XDG_STATE_HOME", ".local/state");
        BuildHistory::parsed(
            &read_if_present(&state.join(BUILD_TIMES_FILE)),
            &read_if_present(&state.join(INSTALLED_FILE)),
        )
    }

    fn parsed(build_times: &str, installed: &str) -> BuildHistory {
        let last_builds = build_times
            .lines()
            .filter_map(|line| {
                let (package, seconds) = line.split_once(' ')?;
                let seconds: u64 = seconds.trim().parse().ok()?;
                Some((package.to_string(), Duration::from_secs(seconds)))
            })
            .collect();
        let installed_before = installed
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(String::from)
            .collect();
        BuildHistory {
            last_builds,
            installed_before,
        }
    }
}

fn read_if_present(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|error| {
        if error.kind() != io::ErrorKind::NotFound {
            log::warn!("reading {}: {error}", path.display());
        }
        String::new()
    })
}

pub(crate) fn planned(
    target: &AurRecord,
    dbs: &PackageDbs,
    db_path: &Path,
) -> Result<AurPlan, AurPlanError> {
    let mut resolving = Resolving {
        dbs,
        db_path,
        history: BuildHistory::read(),
        plan: AurPlan::default(),
        visited: HashSet::new(),
    };
    resolving.add(target)?;
    Ok(resolving.plan)
}

struct Resolving<'a> {
    dbs: &'a PackageDbs,
    db_path: &'a Path,
    history: BuildHistory,
    plan: AurPlan,
    visited: HashSet<String>,
}

impl Resolving<'_> {
    fn add(&mut self, record: &AurRecord) -> Result<(), AurPlanError> {
        if !self.visited.insert(record.name.clone()) {
            return Ok(());
        }
        if self.visited.len() > MOST_AUR_BUILDS {
            return Err(AurPlanError::TooMany(record.name.clone()));
        }
        let pinned = Pinned::fetched(&record.base)?;
        let text = pinned
            .source_info()
            .map_err(|source| AurPlanError::SourceInfo {
                package: record.name.clone(),
                source,
            })?;
        let info = srcinfo::parsed(&text, &record.name, env::consts::ARCH);
        let mut from_aur = self.sorted_into_repo(&info.depends, Need::Run)?;
        from_aur.extend(self.sorted_into_repo(&info.build_tools, Need::Build)?);
        self.add_aur_dependencies(&record.name, &from_aur)?;
        self.plan.builds.push(PlannedBuild {
            package: record.name.clone(),
            base: record.base.clone(),
            version: info.version,
            maintainer: record.maintainer.clone(),
            commit: pinned.commit,
            time: build_time(&record.name, &info.build_tools, &self.history),
            first_time: self.dbs.installed(&record.name).is_none()
                && !self.history.installed_before.contains(&record.name),
        });
        Ok(())
    }

    fn sorted_into_repo(
        &mut self,
        entries: &[String],
        need: Need,
    ) -> Result<Vec<String>, AurPlanError> {
        let mut from_aur = Vec::new();
        for entry in unsatisfied(self.db_path, entries).map_err(AurPlanError::DepTest)? {
            let name = package_name_of(&entry).to_string();
            if !self.dbs.repo_provides(&name) {
                from_aur.push(name);
                continue;
            }
            let list = match need {
                Need::Run => &mut self.plan.repo_depends,
                Need::Build => &mut self.plan.repo_build_tools,
            };
            if !list.contains(&name) {
                list.push(name);
            }
        }
        Ok(from_aur)
    }

    fn add_aur_dependencies(
        &mut self,
        needed_by: &str,
        names: &[String],
    ) -> Result<(), AurPlanError> {
        let wanted: Vec<&str> = names
            .iter()
            .map(String::as_str)
            .filter(|name| !self.visited.contains(*name))
            .collect();
        if wanted.is_empty() {
            return Ok(());
        }
        let found = rpc::info(&wanted)?;
        for name in wanted {
            let Some(dependency) = found.iter().find(|record| record.name == name) else {
                return Err(AurPlanError::Unresolvable {
                    needed_by: needed_by.to_string(),
                    dependency: name.to_string(),
                });
            };
            self.add(dependency)?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum Need {
    Run,
    Build,
}

fn unsatisfied(db_path: &Path, entries: &[String]) -> io::Result<Vec<String>> {
    if entries.is_empty() {
        return Ok(Vec::new());
    }
    let output = Command::new(PACMAN)
        .arg("--dbpath")
        .arg(db_path)
        .arg("-T")
        .arg("--")
        .args(entries)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()?;
    match output.status.code() {
        Some(0) => Ok(Vec::new()),
        Some(DEPTEST_SOME_MISSING) => Ok(String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(String::from)
            .collect()),
        _ => Err(io::Error::other(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tools(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_string()).collect()
    }

    #[test]
    fn ready_made_packages_need_no_build_time() {
        let history = BuildHistory::default();
        assert_eq!(
            build_time("localsend-bin", &tools(&["cargo"]), &history),
            BuildTime::ReadyMade
        );
        assert_eq!(BuildTime::ReadyMade.minutes(), None);
    }

    #[test]
    fn each_heavy_build_tool_adds_six_minutes_to_two() {
        let history = BuildHistory::default();
        let minutes = |names: &[&str]| build_time("app", &tools(names), &history).minutes();
        assert_eq!(minutes(&[]), Some(2));
        assert_eq!(minutes(&["git", "python"]), Some(2));
        assert_eq!(minutes(&["rust", "cargo>=1.80"]), Some(8));
        assert_eq!(minutes(&["go", "npm", "electron33"]), Some(14));
        assert_eq!(minutes(&["cmake"]), Some(2));
        assert_eq!(minutes(&["cmake", "qt6-tools", "chromium"]), Some(14));
    }

    #[test]
    fn the_last_local_build_replaces_the_rule() {
        let history = BuildHistory::parsed("app 600\napp 125\nother x\n", "app\n\n");
        assert_eq!(
            build_time("app", &tools(&["rust"]), &history).minutes(),
            Some(3)
        );
        assert_eq!(
            build_time("new", &tools(&["rust"]), &history).minutes(),
            Some(8)
        );
        assert!(history.installed_before.contains("app"));
        assert_eq!(history.installed_before.len(), 1);
    }
}
