use std::env;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec};
use rustix::process::{Pid, PidfdFlags};

use crate::http::{Http, HttpErr};

pub const API: &str = "https://api.github.com/";
pub const REFUSED: [u16; 2] = [403, 429];
const UNAUTHORIZED: u16 = 401;
const TOKEN_VARIABLES: [&str; 2] = ["GH_TOKEN", "GITHUB_TOKEN"];
const GH: &str = "gh";
const GH_WAIT_TIMESPEC: Timespec = Timespec {
    tv_sec: 3,
    tv_nsec: 0,
};
const NO_TOKEN_KEPT: Duration = Duration::from_mins(5);

static TOKEN: TokenMemo = TokenMemo::new();

enum Looked {
    Never,
    Found(String),
    Missing(Instant),
}

struct TokenMemo(Mutex<Looked>);

impl TokenMemo {
    const fn new() -> TokenMemo {
        TokenMemo(Mutex::new(Looked::Never))
    }

    fn held(&self) -> MutexGuard<'_, Looked> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn token(&self, lookup: impl FnOnce() -> Option<String>) -> Option<String> {
        let mut looked = self.held();
        match &*looked {
            Looked::Found(token) => return Some(token.clone()),
            Looked::Missing(at) if at.elapsed() < NO_TOKEN_KEPT => return None,
            Looked::Missing(_) | Looked::Never => {}
        }
        let found = lookup();
        *looked = match &found {
            Some(token) => Looked::Found(token.clone()),
            None => Looked::Missing(Instant::now()),
        };
        found
    }

    fn forget(&self, rejected: &str) {
        let mut looked = self.held();
        if matches!(&*looked, Looked::Found(token) if token == rejected) {
            *looked = Looked::Never;
        }
    }
}

pub fn get(http: &dyn Http, url: &str) -> Result<Vec<u8>, HttpErr> {
    get_signed_in_when_refused(http, url, &TOKEN, signed_in_token)
}

fn get_signed_in_when_refused(
    http: &dyn Http,
    url: &str,
    memo: &TokenMemo,
    lookup: impl FnOnce() -> Option<String>,
) -> Result<Vec<u8>, HttpErr> {
    let refused = match http.get(url) {
        Err(HttpErr::Status(code)) if REFUSED.contains(&code) => code,
        answer => return answer,
    };
    if !url.starts_with(API) {
        return Err(HttpErr::Status(refused));
    }
    let Some(token) = memo.token(lookup) else {
        return Err(HttpErr::Status(refused));
    };
    let authorization = format!("Authorization: Bearer {token}");
    match http.get_with_secret_header(url, &authorization) {
        Err(HttpErr::Status(UNAUTHORIZED)) => {
            memo.forget(&token);
            Err(HttpErr::Status(refused))
        }
        answer => answer,
    }
}

#[must_use]
fn signed_in_token() -> Option<String> {
    token_from(|name| env::var(name).ok(), token_of_gh)
}

#[must_use]
fn token_from(
    variable: impl Fn(&str) -> Option<String>,
    gh: impl FnOnce() -> Option<String>,
) -> Option<String> {
    TOKEN_VARIABLES
        .into_iter()
        .find_map(|name| variable(name).as_deref().and_then(usable_token))
        .or_else(|| gh().as_deref().and_then(usable_token))
}

#[must_use]
fn usable_token(raw: &str) -> Option<String> {
    let token = raw.trim();
    let usable = !token.is_empty() && token.chars().all(|c| c.is_ascii_graphic());
    usable.then(|| token.to_string())
}

fn token_of_gh() -> Option<String> {
    let mut command = Command::new(GH);
    command
        .args(["auth", "token", "--hostname", "github.com"])
        .env("GH_PROMPT_DISABLED", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    crate::stop_with_core(&mut command);
    let mut child = command.spawn().ok()?;
    if !exited_within(&child) {
        child.kill().ok();
        child.wait().ok();
        return None;
    }
    let status = child.wait().ok()?;
    let mut token = String::new();
    child.stdout.take()?.read_to_string(&mut token).ok()?;
    status.success().then_some(token)
}

fn exited_within(child: &Child) -> bool {
    let Some(pid) = Pid::from_raw(child.id().cast_signed()) else {
        return false;
    };
    let Ok(exit) = rustix::process::pidfd_open(pid, PidfdFlags::empty()) else {
        return false;
    };
    let mut exited = [PollFd::new(&exit, PollFlags::IN)];
    matches!(
        rustix::event::poll(&mut exited, Some(&GH_WAIT_TIMESPEC)),
        Ok(1)
    )
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::mem;
    use std::sync::Mutex;

    use super::*;

    const TREES: &str = "https://api.github.com/repos/alice/walls/git/trees/HEAD?recursive=1";
    const TOKEN: &str = "ghp_alice";

    #[derive(Debug, PartialEq)]
    enum Sent {
        Plain,
        WithHeader(String),
    }

    struct GitHub {
        plain: Result<Vec<u8>, HttpErr>,
        signed_in: Result<Vec<u8>, HttpErr>,
        sent: Mutex<Vec<Sent>>,
    }

    impl GitHub {
        fn answering(plain: Result<Vec<u8>, HttpErr>, signed_in: Result<Vec<u8>, HttpErr>) -> Self {
            GitHub {
                plain,
                signed_in,
                sent: Mutex::new(Vec::new()),
            }
        }

        fn sent(&self) -> Vec<Sent> {
            mem::take(&mut *self.sent.lock().unwrap())
        }
    }

    impl Http for GitHub {
        fn get(&self, _url: &str) -> Result<Vec<u8>, HttpErr> {
            self.sent.lock().unwrap().push(Sent::Plain);
            self.plain.clone()
        }

        fn get_with_secret_header(&self, _url: &str, header: &str) -> Result<Vec<u8>, HttpErr> {
            self.sent
                .lock()
                .unwrap()
                .push(Sent::WithHeader(header.to_string()));
            self.signed_in.clone()
        }
    }

    fn bearer() -> Sent {
        Sent::WithHeader(format!("Authorization: Bearer {TOKEN}"))
    }

    #[test]
    fn a_refusal_without_a_token_asks_only_once() {
        let github = GitHub::answering(Err(HttpErr::Status(403)), Ok(b"tree".to_vec()));
        let answer = get_signed_in_when_refused(&github, TREES, &TokenMemo::new(), || None);
        assert_eq!(answer, Err(HttpErr::Status(403)));
        assert_eq!(github.sent(), [Sent::Plain]);
    }

    #[test]
    fn a_refusal_with_a_token_asks_again_signed_in() {
        for refused in REFUSED {
            let github = GitHub::answering(Err(HttpErr::Status(refused)), Ok(b"tree".to_vec()));
            let answer = get_signed_in_when_refused(&github, TREES, &TokenMemo::new(), || {
                Some(TOKEN.to_string())
            });
            assert_eq!(answer, Ok(b"tree".to_vec()));
            assert_eq!(github.sent(), [Sent::Plain, bearer()]);
        }
    }

    #[test]
    fn a_rejected_token_reports_the_first_refusal() {
        let github = GitHub::answering(
            Err(HttpErr::Status(429)),
            Err(HttpErr::Status(UNAUTHORIZED)),
        );
        let answer = get_signed_in_when_refused(&github, TREES, &TokenMemo::new(), || {
            Some(TOKEN.to_string())
        });
        assert_eq!(answer, Err(HttpErr::Status(429)));
        assert_eq!(github.sent(), [Sent::Plain, bearer()]);
    }

    #[test]
    fn a_found_token_is_kept_until_a_401_forgets_it() {
        let memo = TokenMemo::new();
        let looked = Cell::new(0);
        let lookup = || {
            looked.set(looked.get() + 1);
            Some(TOKEN.to_string())
        };
        let ok = GitHub::answering(Err(HttpErr::Status(403)), Ok(b"tree".to_vec()));
        get_signed_in_when_refused(&ok, TREES, &memo, lookup).unwrap();
        get_signed_in_when_refused(&ok, TREES, &memo, lookup).unwrap();
        assert_eq!(looked.get(), 1);
        let revoked = GitHub::answering(
            Err(HttpErr::Status(403)),
            Err(HttpErr::Status(UNAUTHORIZED)),
        );
        get_signed_in_when_refused(&revoked, TREES, &memo, lookup).unwrap_err();
        get_signed_in_when_refused(&ok, TREES, &memo, lookup).unwrap();
        assert_eq!(looked.get(), 2);
    }

    #[test]
    fn a_missing_token_is_not_looked_up_again_in_a_burst() {
        let memo = TokenMemo::new();
        let looked = Cell::new(0);
        let github = GitHub::answering(Err(HttpErr::Status(403)), Ok(b"tree".to_vec()));
        for _ in 0..3 {
            let answer = get_signed_in_when_refused(&github, TREES, &memo, || {
                looked.set(looked.get() + 1);
                None
            });
            assert_eq!(answer, Err(HttpErr::Status(403)));
        }
        assert_eq!(looked.get(), 1);
    }

    #[test]
    fn a_url_outside_the_api_never_gets_the_token() {
        let github = GitHub::answering(Err(HttpErr::Status(403)), Ok(b"tree".to_vec()));
        let asked = Cell::new(false);
        let answer = get_signed_in_when_refused(
            &github,
            "https://github.com/alice/walls",
            &TokenMemo::new(),
            || {
                asked.set(true);
                Some(TOKEN.to_string())
            },
        );
        assert_eq!(answer, Err(HttpErr::Status(403)));
        assert_eq!(github.sent(), [Sent::Plain]);
        assert!(!asked.get());
    }

    #[test]
    fn other_failures_are_not_retried() {
        for failure in [
            HttpErr::Status(404),
            HttpErr::Status(UNAUTHORIZED),
            HttpErr::Offline("no route".into()),
        ] {
            let github = GitHub::answering(Err(failure.clone()), Ok(b"tree".to_vec()));
            let answer = get_signed_in_when_refused(&github, TREES, &TokenMemo::new(), || {
                Some(TOKEN.to_string())
            });
            assert_eq!(answer, Err(failure));
            assert_eq!(github.sent(), [Sent::Plain]);
        }
    }

    #[test]
    fn a_blank_gh_token_falls_through_to_github_token() {
        let variable = |name: &str| match name {
            "GH_TOKEN" => Some(" \n".to_string()),
            "GITHUB_TOKEN" => Some("ghp_bob\n".to_string()),
            _ => None,
        };
        assert_eq!(token_from(variable, || None), Some("ghp_bob".to_string()));
    }

    #[test]
    fn gh_output_is_checked_like_a_variable() {
        assert_eq!(
            token_from(|_| None, || Some("gho_charlie\n".to_string())),
            Some("gho_charlie".to_string())
        );
        assert_eq!(token_from(|_| None, || Some("\n".to_string())), None);
        assert_eq!(token_from(|_| Some("bad token".to_string()), || None), None);
    }
}
