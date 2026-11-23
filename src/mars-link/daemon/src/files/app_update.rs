use std::collections::HashMap;
use std::ffi::OsString;
use std::fmt::Write;
use std::fs;
use std::fs::File;
use std::io;
use std::io::Read;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;

use mars_link_core::lock;
use mars_link_files::AppUpdate;
use mars_link_files::FileInfo;
use mars_link_files::Outcome;
use mars_link_files::ReadyFiles;
use mars_link_files::TransferId;
use mars_link_files::Transfers;
use mars_link_proto::PublicKey;
use sha2::Digest;
use sha2::Sha256;

use crate::devices::Devices;

const VERSION_SUFFIX: &str = ".version";
const APP_NAME: &str = "mars-link.apk";
const APK_MIME: &str = "application/vnd.android.package-archive";
const SHA256_HEX_LEN: usize = 64;
const READ_BLOCK_BYTES: usize = 1024 * 1024;
const RETRIES: u32 = 3;

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct AppBuild {
    pub(crate) version_code: u64,
    pub(crate) version_name: String,
    pub(crate) sha256: String,
}

impl AppBuild {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let mut version_code = None;
        let mut version_name = String::new();
        let mut sha256 = None;
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "versionCode" => version_code = value.parse::<u64>().ok(),
                "versionName" => value.clone_into(&mut version_name),
                "sha256" => sha256 = Some(value.to_ascii_lowercase()),
                _ => {}
            }
        }
        let sha256 = sha256.filter(|sha| {
            sha.len() == SHA256_HEX_LEN && sha.bytes().all(|byte| byte.is_ascii_hexdigit())
        })?;
        Some(Self {
            version_code: version_code.filter(|code| *code > 0)?,
            version_name,
            sha256,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Retry {
    pub(crate) peer: PublicKey,
    pub(crate) on_device: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum UpdateEnded {
    NotAnUpdate,
    Over,
    Retry(Retry),
}

#[derive(Default)]
struct Ledger {
    claimed: HashMap<PublicKey, u64>,
    running: HashMap<TransferId, PublicKey>,
    told: HashMap<PublicKey, u64>,
    failures: HashMap<PublicKey, u32>,
}

impl Ledger {
    fn claim(&mut self, peer: PublicKey, on_device: Option<u64>, build: u64) -> bool {
        let Some(on_device) = on_device else {
            return false;
        };
        self.told.insert(peer, on_device);
        let busy = self.running.values().any(|running| *running == peer);
        if build <= on_device || busy || self.claimed.get(&peer) == Some(&build) {
            return false;
        }
        self.claimed.insert(peer, build);
        true
    }

    fn forget(&mut self, peer: PublicKey) {
        if !self.running.values().any(|running| *running == peer) {
            self.claimed.remove(&peer);
        }
    }

    fn forget_device(&mut self, peer: PublicKey) {
        self.forget(peer);
        self.told.remove(&peer);
        self.failures.remove(&peer);
    }

    fn release(&mut self, peer: PublicKey) {
        self.claimed.remove(&peer);
    }

    fn ended(&mut self, transfer: TransferId, outcome: Outcome) -> UpdateEnded {
        let Some(peer) = self.running.remove(&transfer) else {
            return UpdateEnded::NotAnUpdate;
        };
        match outcome {
            Outcome::Failed(_) => {
                self.claimed.remove(&peer);
                let failures = self.failures.entry(peer).or_default();
                *failures += 1;
                let on_device = self.told.get(&peer).copied();
                match on_device {
                    Some(on_device) if *failures <= RETRIES => {
                        UpdateEnded::Retry(Retry { peer, on_device })
                    }
                    _ => UpdateEnded::Over,
                }
            }
            Outcome::Canceled { .. } => {
                self.claimed.remove(&peer);
                UpdateEnded::Over
            }
            _ => UpdateEnded::Over,
        }
    }
}

#[derive(Clone)]
pub(crate) struct AppUpdates {
    app: PathBuf,
    ledger: Arc<Mutex<Ledger>>,
}

impl AppUpdates {
    pub(crate) fn new(app: PathBuf, devices: &Devices) -> Self {
        let ledger: Arc<Mutex<Ledger>> = Arc::default();
        let forgetting = Arc::clone(&ledger);
        devices.on_forget(move |device| {
            if let Ok(peer) = device.parse::<PublicKey>() {
                lock(&forgetting).forget_device(peer);
            }
        });
        Self { app, ledger }
    }

    pub(crate) async fn offer(
        &self,
        transfers: &Transfers,
        peer: PublicKey,
        on_device: Option<u64>,
    ) {
        let Some(build) = read_build(&self.app) else {
            return;
        };
        if !self.ledger().claim(peer, on_device, build.version_code) {
            return;
        }
        let app = self.app.clone();
        let sha256 = build.sha256.clone();
        let opened = tokio::task::spawn_blocking(move || open_checked(&app, &sha256))
            .await
            .ok()
            .flatten();
        let Some((file, size)) = opened else {
            self.ledger().release(peer);
            return;
        };
        let info = FileInfo {
            name: APP_NAME.to_owned(),
            size,
            mime: APK_MIME.to_owned(),
        };
        let update = AppUpdate {
            version_code: build.version_code,
            sha256: build.sha256,
        };
        let mut ledger = self.ledger();
        let transfer =
            transfers.send_app_update(peer, info, Box::new(ReadyFiles::new(vec![file])), update);
        ledger.running.insert(transfer, peer);
        log::info!(
            "sending mars-link {} ({}) to {peer}, which runs {}",
            build.version_name,
            build.version_code,
            on_device.unwrap_or_default()
        );
    }

    pub(crate) async fn check(
        &self,
        transfers: &Transfers,
        peer: PublicKey,
        on_device: Option<u64>,
    ) -> Option<AppBuild> {
        self.ledger().forget(peer);
        self.offer(transfers, peer, on_device).await;
        let app = self.app.clone();
        tokio::task::spawn_blocking(move || read_build(&app))
            .await
            .ok()
            .flatten()
    }

    pub(crate) fn ended(&self, transfer: TransferId, outcome: Outcome) -> UpdateEnded {
        let ended = self.ledger().ended(transfer, outcome);
        if ended != UpdateEnded::NotAnUpdate {
            log::info!("the app update ended: {outcome:?}");
        }
        ended
    }

    fn ledger(&self) -> MutexGuard<'_, Ledger> {
        lock(&self.ledger)
    }
}

fn version_path(app: &Path) -> PathBuf {
    let mut path = OsString::from(app.as_os_str());
    path.push(VERSION_SUFFIX);
    PathBuf::from(path)
}

fn read_build(app: &Path) -> Option<AppBuild> {
    let text = fs::read_to_string(version_path(app)).ok()?;
    let build = AppBuild::parse(&text);
    if build.is_none() {
        log::warn!("the app's version file doesn't read as one");
    }
    build
}

fn open_checked(app: &Path, sha256: &str) -> Option<(File, u64)> {
    let file = File::open(app).ok()?;
    let size = file.metadata().ok()?.len();
    match hash_hex(&file) {
        Ok(found) if found == sha256 => Some((file, size)),
        Ok(_) => {
            log::warn!("the app doesn't match its version file; not sending it");
            None
        }
        Err(error) => {
            log::warn!("reading the app failed: {}", error.kind());
            None
        }
    }
}

fn hash_hex(mut file: &File) -> io::Result<String> {
    let mut hasher = Sha256::new();
    let mut block = vec![0; READ_BLOCK_BYTES];
    loop {
        let read = file.read(&mut block)?;
        if read == 0 {
            break;
        }
        hasher.update(&block[..read]);
    }
    let mut hex = String::with_capacity(SHA256_HEX_LEN);
    for byte in hasher.finalize() {
        write!(hex, "{byte:02x}").expect("writing to a string never fails");
    }
    Ok(hex)
}

#[cfg(test)]
mod tests {
    use mars_link_files::Failure;
    use mars_link_files::Refusal;

    use super::*;

    const SHA: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

    fn key(byte: u8) -> PublicKey {
        PublicKey::from_bytes([byte; 32])
    }

    #[test]
    fn the_version_file_reads_back() {
        let text = format!(
            "versionCode=466448\nversionName=0.1.0\nsha256={}\n",
            SHA.to_uppercase()
        );
        assert_eq!(
            AppBuild::parse(&text),
            Some(AppBuild {
                version_code: 466_448,
                version_name: "0.1.0".to_owned(),
                sha256: SHA.to_owned(),
            })
        );
        assert_eq!(AppBuild::parse("versionCode=5\nversionName=0.1.0\n"), None);
        assert_eq!(
            AppBuild::parse(&format!("versionCode=x\nsha256={SHA}")),
            None
        );
        assert_eq!(
            AppBuild::parse(&format!("versionCode=0\nsha256={SHA}")),
            None
        );
        assert_eq!(AppBuild::parse("versionCode=5\nsha256=abc"), None);
    }

    #[test]
    fn only_an_older_app_that_tells_its_version_gets_one_offer_per_version() {
        let mut ledger = Ledger::default();
        let phone = key(1);
        assert!(!ledger.claim(phone, None, 10));
        assert!(!ledger.claim(phone, Some(10), 10));
        assert!(!ledger.claim(phone, Some(11), 10));
        assert!(ledger.claim(phone, Some(9), 10));
        ledger.running.insert(TransferId(1), phone);
        assert!(!ledger.claim(phone, Some(9), 10));
        assert_eq!(
            ledger.ended(TransferId(1), Outcome::Done),
            UpdateEnded::Over
        );
        assert!(!ledger.claim(phone, Some(9), 10));
        assert!(ledger.claim(phone, Some(9), 11));
        assert!(ledger.claim(key(2), Some(9), 11));
    }

    #[test]
    fn a_failed_update_is_offered_again_and_a_refused_one_is_not() {
        let mut ledger = Ledger::default();
        let phone = key(1);
        assert!(ledger.claim(phone, Some(1), 2));
        ledger.running.insert(TransferId(1), phone);
        let retry = Retry {
            peer: phone,
            on_device: 1,
        };
        assert_eq!(
            ledger.ended(TransferId(1), Outcome::Failed(Failure::LinkLost)),
            UpdateEnded::Retry(retry)
        );
        assert!(ledger.claim(phone, Some(1), 2));
        ledger.running.insert(TransferId(2), phone);
        assert_eq!(
            ledger.ended(TransferId(2), Outcome::Refused(Refusal::Declined)),
            UpdateEnded::Over
        );
        assert!(!ledger.claim(phone, Some(1), 2));
        assert_eq!(
            ledger.ended(TransferId(3), Outcome::Done),
            UpdateEnded::NotAnUpdate
        );
    }

    #[test]
    fn a_failed_update_is_retried_a_few_times_only() {
        let mut ledger = Ledger::default();
        let phone = key(1);
        for transfer in 1..=RETRIES + 1 {
            assert!(ledger.claim(phone, Some(1), 2));
            ledger
                .running
                .insert(TransferId(u64::from(transfer)), phone);
            let ended = ledger.ended(
                TransferId(u64::from(transfer)),
                Outcome::Failed(Failure::NoAnswer),
            );
            assert_eq!(matches!(ended, UpdateEnded::Retry(_)), transfer <= RETRIES);
        }
    }

    #[test]
    fn a_check_offers_the_same_version_again_but_not_twice_at_once() {
        let mut ledger = Ledger::default();
        let phone = key(1);
        assert!(ledger.claim(phone, Some(1), 2));
        ledger.running.insert(TransferId(1), phone);
        assert_eq!(
            ledger.ended(TransferId(1), Outcome::Refused(Refusal::Declined)),
            UpdateEnded::Over
        );
        ledger.forget(phone);
        assert!(ledger.claim(phone, Some(1), 2));
        ledger.running.insert(TransferId(2), phone);
        ledger.forget(phone);
        assert!(!ledger.claim(phone, Some(1), 2));
    }

    #[test]
    fn the_app_is_sent_only_when_it_matches_its_version_file() {
        let folder =
            std::env::temp_dir().join(format!("mars-link-app-update-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let app = folder.join("mars-link.apk");
        fs::write(&app, b"test").unwrap();
        assert!(read_build(&app).is_none());
        fs::write(
            version_path(&app),
            format!("versionCode=3\nversionName=0.1.0\nsha256={SHA}\n"),
        )
        .unwrap();
        assert_eq!(read_build(&app).map(|build| build.version_code), Some(3));
        assert_eq!(open_checked(&app, SHA).map(|(_, size)| size), Some(4));
        fs::write(&app, b"tset").unwrap();
        assert!(open_checked(&app, SHA).is_none());
        fs::remove_dir_all(&folder).ok();
    }
}
