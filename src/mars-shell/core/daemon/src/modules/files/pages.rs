use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use md5::{Digest, Md5};
use serde_json::{Value, json};
use tokio::process::Command;
use tokio::task::{AbortHandle, JoinSet};

use super::mime::{Kind, MimeDb};
use super::{Done, failed};
use crate::hub::ClientId;
use crate::mailbox::{CmdError, Reply};
use crate::util::{file_uri, random_hex, xdg};
use mars_fetch::http;

const RENDERER: &str = "pdftoppm";
const LONGEST_SIDE_PX: &str = "1024";
const RENDER_LIMIT: Duration = Duration::from_secs(10);

struct Rendering {
    asked: u64,
    reply: Reply,
    job: AbortHandle,
}

pub(super) struct PageAsk {
    pub client: ClientId,
    pub pdf: PathBuf,
    pub reply: Reply,
}

#[derive(Default)]
pub(super) struct Renders {
    asked: u64,
    running: HashMap<ClientId, Rendering>,
}

impl Renders {
    pub(super) fn start(&mut self, ask: PageAsk, mime: Arc<MimeDb>, jobs: &mut JoinSet<Done>) {
        let PageAsk { client, pdf, reply } = ask;
        self.asked += 1;
        let asked = self.asked;
        let job = jobs.spawn(async move {
            Done::Paged {
                client,
                asked,
                result: first_page(pdf, mime).await,
            }
        });
        let started = Rendering { asked, reply, job };
        if let Some(earlier) = self.running.insert(client, started) {
            earlier.job.abort();
            earlier
                .reply
                .err(CmdError::canceled("a newer page was asked for".into()));
        }
    }

    pub(super) fn finished(
        &mut self,
        client: ClientId,
        asked: u64,
        result: Result<Value, CmdError>,
    ) {
        if self
            .running
            .get(&client)
            .is_some_and(|rendering| rendering.asked == asked)
            && let Some(rendering) = self.running.remove(&client)
        {
            rendering.reply.send(result);
        }
    }
}

fn pages_dir() -> PathBuf {
    xdg::cache().join("mars/files/pages")
}

enum Picture {
    Made(PathBuf),
    ToMake { pdf: PathBuf, picture: PathBuf },
}

async fn first_page(pdf: PathBuf, mime: Arc<MimeDb>) -> Result<Value, CmdError> {
    let picture = match off_thread(move || looked_up(pdf, &mime)).await? {
        Picture::Made(picture) => picture,
        Picture::ToMake { pdf, picture } => {
            render(&pdf, &picture).await?;
            picture
        }
    };
    Ok(json!({"picture": picture}))
}

async fn off_thread<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, CmdError> + Send + 'static,
) -> Result<T, CmdError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|lost| failed(&lost))?
}

fn looked_up(pdf: PathBuf, mime: &MimeDb) -> Result<Picture, CmdError> {
    let name = pdf
        .file_name()
        .map(|name| name.to_string_lossy())
        .unwrap_or_default();
    if mime.kind(mime.by_name(&name)) != Kind::Pdf {
        return Err(CmdError::bad_request("only a PDF has pages".into()));
    }
    let modified = fs::metadata(&pdf)
        .and_then(|meta| meta.modified())
        .map_err(|error| failed(&error))?;
    let digest = Md5::digest(file_uri::uri_of_path(&pdf).as_bytes());
    let picture = pages_dir().join(format!("{}.png", http::hex(&digest)));
    if reusable(&picture, modified) {
        return Ok(Picture::Made(picture));
    }
    fs::create_dir_all(pages_dir()).map_err(|error| failed(&error))?;
    Ok(Picture::ToMake { pdf, picture })
}

pub(super) fn reusable(picture: &Path, modified: SystemTime) -> bool {
    let made = made_since(picture, modified);
    if made {
        mark_used(picture);
    }
    made
}

fn made_since(picture: &Path, modified: SystemTime) -> bool {
    fs::metadata(picture)
        .and_then(|meta| meta.modified())
        .is_ok_and(|made| made >= modified)
}

fn mark_used(picture: &Path) {
    let used_now = fs::FileTimes::new().set_accessed(SystemTime::now());
    let touched = fs::File::open(picture).and_then(|file| file.set_times(used_now));
    if let Err(error) = touched {
        log::debug!("{}: {error}", picture.display());
    }
}

async fn render(pdf: &Path, picture: &Path) -> Result<(), CmdError> {
    let part = pages_dir().join(format!("{}.part", random_hex()));
    let rendering = Command::new(RENDERER)
        .args([
            "-png",
            "-singlefile",
            "-f",
            "1",
            "-l",
            "1",
            "-scale-to",
            LONGEST_SIDE_PX,
        ])
        .arg(pdf)
        .arg(&part)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .status();
    let status = tokio::time::timeout(RENDER_LIMIT, rendering)
        .await
        .map_err(|_| failed(&format!("{RENDERER} took longer than {RENDER_LIMIT:?}")))
        .and_then(|status| status.map_err(|error| failed(&error)));
    let rendered = part.with_extension("part.png");
    let picture = picture.to_path_buf();
    off_thread(move || {
        let placed = match status {
            Ok(status) if status.success() => {
                fs::rename(&rendered, &picture).map_err(|error| failed(&error))
            }
            Ok(status) => Err(failed(&format!("{RENDERER}: {status}"))),
            Err(error) => Err(error),
        };
        if placed.is_err()
            && let Err(error) = fs::remove_file(&rendered)
        {
            log::debug!("{}: {error}", rendered.display());
        }
        placed
    })
    .await
}
