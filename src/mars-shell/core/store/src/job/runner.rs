use std::fs::File;
use std::io;
use std::io::BufRead;
use std::io::BufReader;
use std::io::Write;
use std::process::ChildStdin;
use std::process::ChildStdout;
use std::process::Command;
use std::process::Stdio;
use std::sync::mpsc;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::RecvTimeoutError;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;

use rustix::fs::FlockOperation;
use rustix::io::Errno;
use serde_json::Value;

use super::helper_call::HelperCall;
use super::progress::Failure;
use super::progress::HelperLine;
use super::progress::Progress;
use super::progress::Stage;
use crate::live;
use crate::live::Live;
use crate::pacman::PACMAN_LOCK_FILE;
use crate::pacman::PackageDbsError;

const PKEXEC: &str = "pkexec";
const HELPER: &str = "/etc/mars/store-helper";
const MARS_LOCK: &str = "/run/mars-store/lock";
const WAIT_CHECK_EVERY: Duration = Duration::from_millis(500);
const CANCEL_LINE: &[u8] = b"cancel\n";

pub(crate) enum Report {
    Progress(Value),
    Ended {
        job: Value,
        live: Option<Result<Live, PackageDbsError>>,
    },
}

pub(crate) struct CancelSwitch {
    asks: Sender<()>,
}

struct Run<R> {
    progress: Progress,
    shown: Value,
    report: R,
}

impl CancelSwitch {
    pub(crate) fn pull_if_running(&self) {
        self.asks.send(()).ok();
    }
}

pub(crate) fn started(
    progress: Progress,
    call: HelperCall,
    report: impl Fn(Report) + Send + 'static,
) -> io::Result<CancelSwitch> {
    let (asks, asked) = mpsc::channel();
    thread::Builder::new()
        .name("job".to_string())
        .spawn(move || {
            let mut run = Run {
                shown: progress.to_json(),
                progress,
                report,
            };
            run.through(&call, asked);
            let live = run.progress.changed_system().then(live::read_now);
            (run.report)(Report::Ended {
                job: run.progress.to_json(),
                live,
            });
        })
        .map(|_| CancelSwitch { asks })
}

impl<R: Fn(Report)> Run<R> {
    fn through(&mut self, call: &HelperCall, asked: Receiver<()>) {
        let Some(_mars_lock) = self.mars_lock_taken(&asked) else {
            return;
        };
        if call.verb.waits_for_pacman() && !self.pacman_finished(&asked) {
            return;
        }
        self.progress.enter(Stage::Auth);
        self.show();
        self.helper_ran(call, asked);
    }

    fn mars_lock_taken(&mut self, asked: &Receiver<()>) -> Option<File> {
        let lock = match File::open(MARS_LOCK) {
            Ok(lock) => lock,
            Err(error) => {
                log::warn!("opening {MARS_LOCK}: {error}");
                self.progress.failed_before_helper(Failure::not_set_up());
                return None;
            }
        };
        loop {
            match rustix::fs::flock(&lock, FlockOperation::NonBlockingLockExclusive) {
                Ok(()) => return Some(lock),
                Err(Errno::AGAIN) => {}
                Err(error) => {
                    log::warn!("locking {MARS_LOCK}: {error}");
                    self.progress.failed_before_helper(Failure::not_set_up());
                    return None;
                }
            }
            if self.canceled_while(Stage::WaitingLock, asked) {
                return None;
            }
        }
    }

    fn pacman_finished(&mut self, asked: &Receiver<()>) -> bool {
        let pacman_lock = live::pacman_db_folder().join(PACMAN_LOCK_FILE);
        while pacman_lock.exists() {
            if self.canceled_while(Stage::WaitingOther, asked) {
                return false;
            }
        }
        true
    }

    fn canceled_while(&mut self, stage: Stage, asked: &Receiver<()>) -> bool {
        self.progress.enter(stage);
        self.show();
        match asked.recv_timeout(WAIT_CHECK_EVERY) {
            Err(RecvTimeoutError::Timeout) => false,
            Ok(()) | Err(RecvTimeoutError::Disconnected) => {
                self.progress.canceled_before_helper();
                true
            }
        }
    }

    fn helper_ran(&mut self, call: &HelperCall, asked: Receiver<()>) {
        let spawned = Command::new(PKEXEC)
            .arg(HELPER)
            .args(call.argv())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn();
        let mut helper = match spawned {
            Ok(helper) => helper,
            Err(error) => {
                log::warn!("starting {PKEXEC} {HELPER}: {error}");
                self.progress.helper_exited(None);
                return;
            }
        };
        let input = helper.stdin.take().expect("the helper's stdin is piped");
        let output = helper.stdout.take().expect("the helper's stdout is piped");
        if let Err(error) = cancels_forwarded(asked, input) {
            log::warn!("this job can't be canceled: {error}");
        }
        self.followed(output);
        let exit_code = match helper.wait() {
            Ok(status) => status.code(),
            Err(error) => {
                log::warn!("waiting for {HELPER}: {error}");
                None
            }
        };
        self.progress.helper_exited(exit_code);
    }

    fn followed(&mut self, output: ChildStdout) {
        for line in BufReader::new(output).lines() {
            let line = match line {
                Ok(line) => line,
                Err(error) => {
                    log::warn!("reading {HELPER}: {error}");
                    return;
                }
            };
            match HelperLine::parsed(&line) {
                Some(heard) => self.progress.heard(heard),
                None => log::info!("{HELPER} said: {line}"),
            }
            self.show();
        }
    }

    fn show(&mut self) {
        let now = self.progress.to_json();
        if now == self.shown {
            return;
        }
        self.shown = now.clone();
        (self.report)(Report::Progress(now));
    }
}

fn cancels_forwarded(asked: Receiver<()>, mut input: ChildStdin) -> io::Result<()> {
    thread::Builder::new()
        .name("job-cancel".to_string())
        .spawn(move || {
            for () in asked {
                if input.write_all(CANCEL_LINE).is_err() {
                    return;
                }
            }
        })
        .map(drop)
}
