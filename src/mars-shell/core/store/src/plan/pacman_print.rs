use std::io;
use std::path::Path;
use std::process::Command;
use std::process::Stdio;
use std::str::FromStr;

use thiserror::Error;

const PACMAN: &str = "pacman";
const PRINT_FORMAT: &str = "%n %v %r %s";
const PACMAN_NOTICE: &str = "::";
const PACMAN_ERROR: &str = "error: ";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Printed {
    pub(super) name: String,
    pub(super) version: String,
    pub(super) repo: String,
    pub(super) download: u64,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Transaction<'a> {
    Install(&'a [String]),
    UpdateAll { also: &'a [String] },
    Remove(&'a str),
}

#[derive(Debug, Error)]
pub(crate) enum PrintError {
    #[error("running pacman: {0}")]
    Start(#[from] io::Error),
    #[error("{0}")]
    Refused(String),
    #[error("pacman printed a line that isn't a package: {0:?}")]
    Unreadable(String),
}

impl<'a> Transaction<'a> {
    fn operation(self) -> &'static [&'static str] {
        match self {
            Transaction::Install(_) => &["-Sp", "--needed"],
            Transaction::UpdateAll { .. } => &["-Sup", "--needed"],
            Transaction::Remove(_) => &["-Rsp"],
        }
    }

    fn targets(self) -> Vec<&'a str> {
        match self {
            Transaction::Install(packages) | Transaction::UpdateAll { also: packages } => {
                packages.iter().map(String::as_str).collect()
            }
            Transaction::Remove(package) => vec![package],
        }
    }
}

pub(super) fn printed(
    db_path: &Path,
    transaction: Transaction<'_>,
) -> Result<Vec<Printed>, PrintError> {
    let mut command = Command::new(PACMAN);
    command
        .args(transaction.operation())
        .args(["--noconfirm", "--print-format", PRINT_FORMAT, "--dbpath"])
        .arg(db_path);
    let targets = transaction.targets();
    if !targets.is_empty() {
        command.arg("--").args(targets);
    }
    let output = command.env("LC_ALL", "C").stdin(Stdio::null()).output()?;
    if !output.status.success() {
        return Err(PrintError::Refused(refusal(&String::from_utf8_lossy(
            &output.stderr,
        ))));
    }
    parsed(&String::from_utf8_lossy(&output.stdout))
}

fn refusal(stderr: &str) -> String {
    stderr
        .lines()
        .find_map(|line| line.strip_prefix(PACMAN_ERROR))
        .unwrap_or(stderr.trim())
        .to_string()
}

pub(super) fn parsed(stdout: &str) -> Result<Vec<Printed>, PrintError> {
    stdout
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with(PACMAN_NOTICE))
        .map(str::parse)
        .collect()
}

impl FromStr for Printed {
    type Err = PrintError;

    fn from_str(line: &str) -> Result<Printed, PrintError> {
        let unreadable = || PrintError::Unreadable(line.to_string());
        let mut fields = line.split_whitespace();
        let (Some(name), Some(version), Some(repo), Some(size), None) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            return Err(unreadable());
        };
        Ok(Printed {
            name: name.to_string(),
            version: version.to_string(),
            repo: repo.to_string(),
            download: size.parse().map_err(|_| unreadable())?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn print_format_lines_become_packages_with_epochs_kept() {
        let stdout = "alsa-card-profiles 1:1.6.12-1 extra 28969\n\
            glib2 2.90.2-1 core 5367648\n\n\
            :: Replace foo with extra/bar? [Y/n]\n";
        assert_eq!(
            parsed(stdout).unwrap(),
            [
                Printed {
                    name: "alsa-card-profiles".to_string(),
                    version: "1:1.6.12-1".to_string(),
                    repo: "extra".to_string(),
                    download: 28_969,
                },
                Printed {
                    name: "glib2".to_string(),
                    version: "2.90.2-1".to_string(),
                    repo: "core".to_string(),
                    download: 5_367_648,
                },
            ]
        );
        assert!(parsed("").unwrap().is_empty());
    }

    #[test]
    fn a_line_that_is_not_four_fields_is_refused() {
        for line in [
            "glib2 2.90.2-1 core",
            "glib2 2.90.2-1 core big",
            "a b c 1 extra",
        ] {
            assert!(
                matches!(parsed(line), Err(PrintError::Unreadable(_))),
                "{line}"
            );
        }
    }

    #[test]
    fn pacman_refusals_keep_only_its_error_line() {
        let stderr = "warning: something\nerror: target not found: nosuchpkg\n";
        assert_eq!(refusal(stderr), "target not found: nosuchpkg");
        assert_eq!(refusal("odd failure\n"), "odd failure");
    }
}
