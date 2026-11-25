use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, SystemTime};

use tokio::process::Command;
use tokio::sync::Semaphore;

use crate::util::xdg;

const WIDEST_PX: u32 = 640;
const KEPT_FOR: Duration = Duration::from_hours(7 * 24);

static ONE_AT_A_TIME: Semaphore = Semaphore::const_new(1);

fn stills_dir() -> PathBuf {
    xdg::user_cache().join("mars").join("inbox-video-stills")
}

async fn still_name(video: &Path) -> Option<String> {
    let facts = tokio::fs::metadata(video).await.ok()?;
    let mut hasher = DefaultHasher::new();
    video.hash(&mut hasher);
    facts.len().hash(&mut hasher);
    facts.modified().ok()?.hash(&mut hasher);
    Some(format!("{:016x}.jpg", hasher.finish()))
}

async fn forget_old_stills(dir: &Path) {
    let Ok(mut entries) = tokio::fs::read_dir(dir).await else {
        return;
    };
    let now = SystemTime::now();
    while let Ok(Some(entry)) = entries.next_entry().await {
        let modified = entry.metadata().await.and_then(|m| m.modified());
        let old = modified.is_ok_and(|at| now.duration_since(at).is_ok_and(|age| age > KEPT_FOR));
        if old {
            tokio::fs::remove_file(entry.path()).await.ok();
        }
    }
}

pub(super) async fn first_frame(video: &str) -> Option<String> {
    let video = Path::new(video);
    let dir = stills_dir();
    let still = dir.join(still_name(video).await?);
    let _one_at_a_time = ONE_AT_A_TIME.acquire().await.ok()?;
    if tokio::fs::try_exists(&still).await.unwrap_or(false) {
        return Some(still.to_string_lossy().into_owned());
    }
    tokio::fs::create_dir_all(&dir).await.ok()?;
    forget_old_stills(&dir).await;
    let made = Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-threads", "1", "-i"])
        .arg(video)
        .args(["-frames:v", "1", "-vf"])
        .arg(format!("scale='min({WIDEST_PX},iw)':-2"))
        .arg("-y")
        .arg(&still)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .status()
        .await
        .ok()?;
    if !made.success() {
        tokio::fs::remove_file(&still).await.ok();
        log::info!("inbox: no first frame from {}", video.display());
        return None;
    }
    Some(still.to_string_lossy().into_owned())
}
