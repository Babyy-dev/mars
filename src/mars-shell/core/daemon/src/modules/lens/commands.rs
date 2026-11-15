use std::sync::Arc;

use serde_json::{Value, json};
use tokio::fs;

use super::acts;
use super::codes;
use super::ocr;
use super::picture::{self, Picture, PictureError};
use super::sections::SectionFinder;
use super::selection::{self, Selection};
use super::session::{Lens, Opened, Overlay, Screen, Step, language_name};
use super::shot::{self, Area};
use super::translate;
use crate::mailbox::{Cmd, CmdError};

fn number(args: &Value, key: &str) -> Result<f64, CmdError> {
    args.get(key)
        .and_then(Value::as_f64)
        .filter(|n| n.is_finite())
        .ok_or_else(|| CmdError::bad_request(format!("{key}: a number")))
}

fn text<'args>(args: &'args Value, key: &str) -> Result<&'args str, CmdError> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| CmdError::bad_request(format!("{key}: a string")))
}

fn area_of(args: &Value) -> Result<Area, CmdError> {
    Ok(Area {
        x: number(args, "x")?,
        y: number(args, "y")?,
        w: number(args, "w")?,
        h: number(args, "h")?,
    })
}

fn failed(error: &dyn std::fmt::Display) -> CmdError {
    CmdError::new("failed", error.to_string())
}

fn not_open() -> CmdError {
    CmdError::unavailable("lens isn't open".into())
}

async fn cropped_with_thumb(
    shot: Arc<shot::Shot>,
    area: Area,
    thumb: std::path::PathBuf,
) -> Result<Picture, CmdError> {
    let picture = tokio::task::spawn_blocking(move || {
        let picture = shot.crop(area);
        let small = selection::thumbnail(&picture).to_png()?;
        Ok::<_, PictureError>((picture, small))
    })
    .await
    .map_err(|e| failed(&e))?
    .map_err(|e| failed(&e))?;
    fs::write(&thumb, picture.1).await.map_err(|e| failed(&e))?;
    Ok(picture.0)
}

impl Lens {
    pub(super) async fn command(&mut self, cmd: Cmd) {
        let answer = match cmd.verb.as_str() {
            "lens.open" => self.open().await,
            "lens.close" => {
                self.close().await;
                Ok(json!({}))
            }
            "lens.select" => self.select(&cmd.args).await,
            "lens.pick" => self.pick(&cmd.args).await,
            "lens.clear" => self.clear(),
            "lens.section" => self.section(&cmd.args).await,
            "lens.translate" => self.translate(&cmd.args),
            "lens.translate_screen" => self.translate_screen(&cmd.args),
            verb if verb.starts_with("lens.") => match self.ctx.acting() {
                Ok(()) => self.act(verb, &cmd.args).await,
                Err(denied) => Err(denied),
            },
            other => Err(CmdError::unknown(format!("no command {other}"))),
        };
        cmd.reply.send(answer);
    }

    fn opened(&mut self) -> Result<&mut Opened, CmdError> {
        self.opened.as_mut().ok_or_else(not_open)
    }

    async fn open(&mut self) -> Result<Value, CmdError> {
        self.close().await;
        self.generation += 1;
        fs::create_dir_all(&self.dir)
            .await
            .map_err(|e| failed(&e))?;
        let path = self.dir.join(format!("screen-{}.ppm", self.generation));
        let shot = match shot::take(&path).await {
            Ok(shot) => Arc::new(shot),
            Err(error) => {
                self.ctx.hub.tell(
                    "notify",
                    "notify.post",
                    json!({"app": "Lens", "summary": "Screen capture failed", "body": error.to_string()}),
                );
                return Err(failed(&error));
            }
        };
        let answer = shot.json();
        self.opened = Some(Opened {
            generation: self.generation,
            shot,
            screen: Screen::Reading,
            codes: Vec::new(),
            selection: None,
            translation: None,
            overlay: Overlay::Off,
            overlay_request: 0,
            finder: None,
            tasks: Vec::new(),
            next_selection: 0,
        });
        self.start_screen_reading();
        self.publish();
        Ok(answer)
    }

    async fn close(&mut self) {
        if self.opened.take().is_none() {
            return;
        }
        fs::remove_dir_all(&self.dir).await.ok();
        self.publish();
    }

    fn new_selection_id(&mut self) -> Result<(u64, Arc<shot::Shot>), CmdError> {
        let opened = self.opened()?;
        opened.next_selection += 1;
        opened.translation = None;
        Ok((opened.next_selection, Arc::clone(&opened.shot)))
    }

    async fn select(&mut self, args: &Value) -> Result<Value, CmdError> {
        let area = area_of(args)?;
        let (id, shot) = self.new_selection_id()?;
        let thumb = self.dir.join(format!("thumb-{id}.png"));
        let picture = cropped_with_thumb(shot, area, thumb.clone()).await?;
        let scan_file = self.dir.join(format!("area-{id}.ppm"));
        let chosen = Selection::of_area(id, picture, thumb);
        let picture = Arc::clone(&chosen.picture);
        let steps = self.steps.clone();
        let opened = self.opened.as_mut().ok_or_else(not_open)?;
        let generation = opened.generation;
        opened.selection = Some(chosen);
        opened.tasks.push(self.ctx.spawn(async move {
            let ppm = picture.to_ppm();
            let codes = match fs::write(&scan_file, ppm).await {
                Ok(()) => codes::distinct_texts(codes::scan(&scan_file).await),
                Err(_) => Vec::new(),
            };
            let words = ocr::read((*picture).clone())
                .await
                .map_err(|e| e.to_string());
            let step = Step::AreaRead {
                generation,
                id,
                words,
                codes,
            };
            steps.send(step).ok();
        }));
        self.publish();
        Ok(json!({}))
    }

    async fn pick(&mut self, args: &Value) -> Result<Value, CmdError> {
        let first = picture::whole(number(args, "first")?);
        let last = picture::whole(number(args, "last")?);
        let Some(Screen::Read { words, .. }) = self.opened.as_ref().map(|o| &o.screen) else {
            return Err(CmdError::unavailable("the screen isn't read yet".into()));
        };
        let (first, last) = (first.min(last), first.max(last));
        let chosen = words
            .get(first..=last)
            .ok_or_else(|| CmdError::not_found(format!("no words {first}..{last}")))?
            .to_vec();
        let (id, shot) = self.new_selection_id()?;
        let area = selection::words_area(&shot, &chosen);
        let thumb = self.dir.join(format!("thumb-{id}.png"));
        let picture = cropped_with_thumb(shot, area, thumb.clone()).await?;
        self.opened()?.selection = Some(Selection::of_words(id, picture, thumb, &chosen));
        self.publish();
        Ok(json!({}))
    }

    fn clear(&mut self) -> Result<Value, CmdError> {
        let opened = self.opened()?;
        opened.selection = None;
        opened.translation = None;
        self.publish();
        Ok(json!({}))
    }

    async fn section(&mut self, args: &Value) -> Result<Value, CmdError> {
        let (x, y) = (number(args, "x")?, number(args, "y")?);
        let opened = self.opened()?;
        let shot = Arc::clone(&opened.shot);
        let words = match &opened.screen {
            Screen::Read { words, .. } => Arc::clone(words),
            Screen::Reading | Screen::Failed(_) => Arc::from(Vec::new()),
        };
        let finder = opened.finder.clone();
        let (finder, found) = tokio::task::spawn_blocking(move || {
            let finder = finder.unwrap_or_else(|| {
                Arc::new(SectionFinder::new(&shot.picture, shot.width, shot.height))
            });
            let found = finder.find(x, y, &words);
            (finder, found)
        })
        .await
        .map_err(|e| failed(&e))?;
        self.opened()?.finder = Some(finder);
        Ok(json!({ "box": found.map(|a| json!([a.x, a.y, a.w, a.h])) }))
    }

    fn translate(&mut self, args: &Value) -> Result<Value, CmdError> {
        let words = text(args, "text")?.to_string();
        let language = text(args, "language")?.to_string();
        let steps = self.steps.clone();
        let opened = self.opened.as_mut().ok_or_else(not_open)?;
        let id = opened.selection.as_ref().ok_or_else(not_open)?.id;
        opened.translation = Some(json!({"state": "working", "meta": "translating…"}));
        let generation = opened.generation;
        opened.tasks.push(self.ctx.spawn(async move {
            let answer = translation_answer(&words, &language).await;
            steps
                .send(Step::Translated {
                    generation,
                    id,
                    answer,
                })
                .ok();
        }));
        self.publish();
        Ok(json!({}))
    }

    fn translate_screen(&mut self, args: &Value) -> Result<Value, CmdError> {
        let language = args.get("language").and_then(Value::as_str);
        let opened = self.opened()?;
        if let Some(language) = language {
            self.start_screen_translation(language.to_string());
        } else {
            opened.overlay_request += 1;
            opened.overlay = Overlay::Off;
        }
        self.publish();
        Ok(json!({}))
    }

    async fn act(&mut self, verb: &str, args: &Value) -> Result<Value, CmdError> {
        match verb {
            "lens.copy" => acts::copy_text(text(args, "text")?)
                .await
                .map_err(|e| failed(&e))?,
            "lens.search" => self.open_uri(&acts::search_url(text(args, "text")?)),
            "lens.open_link" => self.open_uri(text(args, "url")?),
            "lens.copy_image" => acts::copy_image(self.chosen()?)
                .await
                .map_err(|e| failed(&e))?,
            "lens.image_search" => {
                let page = acts::image_search_page(self.chosen()?)
                    .await
                    .map_err(|e| failed(&e))?;
                self.open_uri(&page);
            }
            "lens.save" => {
                let path = acts::save(self.chosen()?).await.map_err(|e| failed(&e))?;
                let body = acts::tilde(&path);
                self.ctx.hub.tell(
                    "notify",
                    "notify.post",
                    json!({"app": "Lens", "summary": "Saved selection", "body": body}),
                );
            }
            other => return Err(CmdError::unknown(format!("no command {other}"))),
        }
        Ok(json!({}))
    }

    fn chosen(&mut self) -> Result<Picture, CmdError> {
        let opened = self.opened()?;
        let chosen = opened.selection.as_ref().ok_or_else(not_open)?;
        Ok((*chosen.picture).clone())
    }

    fn open_uri(&self, uri: &str) {
        self.ctx
            .hub
            .tell("spawn", "spawn.open", json!({ "uri": uri }));
    }
}

async fn translation_answer(words: &str, language: &str) -> Value {
    let name = language_name(language);
    match translate::translate(words, language).await {
        Err(error) => {
            json!({"state": "failed", "meta": "translation failed", "text": error.to_string()})
        }
        Ok(found) if found.same_language || translate::same_text(&found.text, words) => json!({
            "state": "same",
            "meta": format!("already in {name}"),
            "text": format!("This is already in {name}. Pick another language with the → {name} button or ⇧T."),
        }),
        Ok(found) => json!({
            "state": "done",
            "meta": format!("{} → {}", found.source, found.target),
            "text": found.text,
        }),
    }
}
