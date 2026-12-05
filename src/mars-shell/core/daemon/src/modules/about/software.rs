use std::fs;
use std::process::Stdio;

use serde_json::Value;
use serde_json::json;
use tokio::process::Command;

use crate::modules::hypr::socket;
use crate::util;
use crate::util::shell_words;
use crate::util::xdg;

const OS_RELEASE: [&str; 2] = ["/etc/os-release", "/usr/lib/os-release"];
const VERSION_KEYS: [&str; 3] = ["VERSION", "VERSION_ID", "BUILD_ID"];
const KERNEL_RELEASE: &str = "/proc/sys/kernel/osrelease";
const GIT: &str = "git";
const LAST_COMMIT: [&str; 3] = ["log", "-1", "--format=%h %ct"];
const MS_PER_SECOND: i64 = 1000;
const DEPLOYED: &str = "mars/deployed";
const CHANGES_MARK: &str = "+changes";
const DEPLOYED_KEY: &str = "deployed";
const COMMITTED_KEY: &str = "committed";

#[must_use]
pub(super) fn os_json() -> Value {
    let release = OS_RELEASE
        .iter()
        .find_map(|path| fs::read_to_string(path).ok())
        .unwrap_or_default();
    let field = |key: &str| os_release_field(&release, key);
    json!({
        "name": field("NAME"),
        "version": VERSION_KEYS.into_iter().find_map(field),
    })
}

fn os_release_field(release: &str, key: &str) -> Option<String> {
    let value = release
        .lines()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))?;
    shell_words::shell_argv(value)?.into_iter().next()
}

#[must_use]
pub(super) fn kernel_release() -> Option<String> {
    Some(fs::read_to_string(KERNEL_RELEASE).ok()?.trim().to_string())
}

pub(super) async fn mars_json() -> Value {
    if let Ok(deployed) = tokio::fs::read_to_string(xdg::user_state().join(DEPLOYED)).await
        && let Some(deployed) = commit_json(&deployed, DEPLOYED_KEY)
    {
        return deployed;
    }
    let Some(repo) = util::repo_dir() else {
        return Value::Null;
    };
    let output = Command::new(GIT)
        .arg("-C")
        .arg(&repo)
        .args(LAST_COMMIT)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output()
        .await;
    match output {
        Ok(output) if output.status.success() => {
            commit_json(&String::from_utf8_lossy(&output.stdout), COMMITTED_KEY)
                .unwrap_or(Value::Null)
        }
        Ok(output) => {
            log::warn!("git log in {}: {}", repo.display(), output.status);
            Value::Null
        }
        Err(error) => {
            log::warn!("git log in {}: {error}", repo.display());
            Value::Null
        }
    }
}

fn commit_json(line: &str, when: &str) -> Option<Value> {
    let (commit, seconds) = line.trim().split_once(' ')?;
    let seconds: i64 = seconds.parse().ok()?;
    let (commit, changes) = match commit.strip_suffix(CHANGES_MARK) {
        Some(commit) => (commit, true),
        None => (commit, false),
    };
    Some(json!({"commit": commit, "changes": changes, when: seconds * MS_PER_SECOND}))
}

pub(super) async fn hyprland_version() -> Option<String> {
    let answer = socket::query("version").await.ok()?;
    Some(answer.get("version")?.as_str()?.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELEASE: &str = "NAME=\"Mars\"\nID=mars\nVERSION_ID=2\nBUILD_ID=rolling\n";

    #[test]
    fn os_release_values_lose_their_quotes() {
        assert_eq!(os_release_field(RELEASE, "NAME").as_deref(), Some("Mars"));
        assert_eq!(os_release_field(RELEASE, "ID").as_deref(), Some("mars"));
    }

    #[test]
    fn a_key_never_matches_a_longer_key() {
        assert_eq!(os_release_field(RELEASE, "VERSION"), None);
        assert_eq!(
            os_release_field(RELEASE, "VERSION_ID").as_deref(),
            Some("2")
        );
    }

    #[test]
    fn a_commit_line_gives_hash_changes_and_milliseconds_under_its_meaning() {
        assert_eq!(
            commit_json("abc1234 1700000000\n", COMMITTED_KEY),
            Some(json!({
                "commit": "abc1234",
                "changes": false,
                "committed": 1_700_000_000_000_i64,
            }))
        );
        assert_eq!(
            commit_json("abc1234+changes 1700000000\n", DEPLOYED_KEY),
            Some(json!({
                "commit": "abc1234",
                "changes": true,
                "deployed": 1_700_000_000_000_i64,
            }))
        );
        assert_eq!(commit_json("", DEPLOYED_KEY), None);
    }
}
