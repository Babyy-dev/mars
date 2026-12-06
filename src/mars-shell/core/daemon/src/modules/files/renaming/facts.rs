use std::borrow::Cow;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use jiff::Timestamp;
use lofty::config::ParseOptions;
use lofty::file::TaggedFileExt;
use lofty::probe::Probe;
use lofty::tag::Accessor;

use super::super::details;
use super::super::mime::Kind;
use super::super::photo::{self, PictureSize, Shot};
use super::batch::Item;
use super::rule::{FactSource, Rule};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Needs {
    pub photo: bool,
    pub song: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct SongTags {
    pub artist: Option<String>,
    pub album: Option<String>,
    pub title: Option<String>,
    pub track: Option<u32>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Facts {
    pub photo: Shot,
    pub song: SongTags,
}

#[derive(Clone, Default)]
struct Known {
    photo: Option<Shot>,
    song: Option<SongTags>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct FactKey {
    path: PathBuf,
    modified: Option<Timestamp>,
    size: u64,
}

#[derive(Default)]
pub(crate) struct FactCache(Mutex<HashMap<FactKey, Known>>);

impl Needs {
    #[must_use]
    pub(super) fn of(rule: &Rule) -> Needs {
        let mut needs = Needs::default();
        for source in rule.details().filter_map(|detail| detail.kind().source()) {
            needs = needs.with(source);
        }
        needs
    }

    #[must_use]
    pub(super) fn with(self, source: FactSource) -> Needs {
        match source {
            FactSource::Photo => Needs {
                photo: true,
                ..self
            },
            FactSource::Song => Needs { song: true, ..self },
        }
    }
}

impl FactCache {
    pub(super) fn facts_of(&self, item: &Item, needs: Needs) -> Facts {
        let key = FactKey {
            path: item.path.clone(),
            modified: item.modified_at,
            size: item.size,
        };
        let mut known = self.entries().get(&key).cloned().unwrap_or_default();
        let reads_photo = needs.photo && known.photo.is_none() && item.is_regular(Kind::Image);
        let reads_song = needs.song && known.song.is_none() && item.is_regular(Kind::Audio);
        if reads_photo {
            known.photo = Some(photo_facts(item));
        }
        if reads_song {
            known.song = Some(song_tags(&item.path));
        }
        if reads_photo || reads_song {
            self.entries().insert(key, known.clone());
        }
        Facts {
            photo: known.photo.unwrap_or_default(),
            song: known.song.unwrap_or_default(),
        }
    }

    fn entries(&self) -> MutexGuard<'_, HashMap<FactKey, Known>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn photo_facts(item: &Item) -> Shot {
    let shot = details::file_contents(&item.path)
        .ok()
        .and_then(photo::shot)
        .unwrap_or_default();
    Shot {
        size: shot.size.or_else(|| size_from_header(item)),
        ..shot
    }
}

fn size_from_header(item: &Item) -> Option<PictureSize> {
    let head = details::image_head(&item.path)?;
    let (width, height) = details::image_size(&head, &item.mime)?;
    Some(PictureSize {
        width: u32::try_from(width).ok()?,
        height: u32::try_from(height).ok()?,
    })
}

fn song_tags(path: &Path) -> SongTags {
    let options = ParseOptions::new()
        .read_properties(false)
        .read_cover_art(false);
    let tagged = Probe::open(path)
        .ok()
        .map(|probe| probe.options(options))
        .and_then(|probe| probe.guess_file_type().ok())
        .and_then(|probe| probe.read().ok());
    let Some(tagged) = tagged else {
        return SongTags::default();
    };
    let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) else {
        return SongTags::default();
    };
    SongTags {
        artist: filled(tag.artist()),
        album: filled(tag.album()),
        title: filled(tag.title()),
        track: tag.track().filter(|track| *track > 0),
    }
}

fn filled(text: Option<Cow<'_, str>>) -> Option<String> {
    let text = text?;
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}
