use std::collections::{BTreeSet, HashMap};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::super::filter::{FilterName, RowFilter};
use super::super::memory::Memory;
use super::super::mime::MimeDb;
use super::super::order::Order;
use super::super::shown_rows::{Shaping, ShownRows};
use super::super::special::SpecialDirs;
use super::open_folders::Folders;
use super::place_state::place_state;
use crate::module::Ctx;
use crate::util::arrivals::{self, ArrivalBoard};

pub(in super::super) struct FolderView {
    pub order: Order,
    pub hidden_shown: bool,
    pub filter: FilterName,
    pub path: PathBuf,
}

pub(in super::super) struct Publishing<'parts> {
    pub ctx: &'parts Ctx,
    pub mime: &'parts Arc<MimeDb>,
    pub memory: &'parts Memory,
    pub filter: &'parts dyn Fn(&FilterName) -> RowFilter,
    pub arrivals: &'parts ArrivalBoard,
    pub special: &'parts SpecialDirs,
}

impl Folders {
    pub(in super::super) fn publish_folder(&mut self, path: &Path, with: &Publishing<'_>) {
        self.publish_rows(path, with);
        self.publish_place(path, with);
    }

    fn publish_rows(&mut self, path: &Path, with: &Publishing<'_>) {
        let Some(folder) = self.open.get_mut(path) else {
            return;
        };
        folder.note_arrivals(with.arrivals.in_folder(path));
        let touched = std::mem::take(&mut folder.touched);
        for (topic, view) in self.views.iter().filter(|(_, view)| view.path == path) {
            match &folder.listing {
                Some(Ok(listing)) => {
                    let shaping = Shaping::new(view, listing, &folder.arrivals, with);
                    publish_view(topic, &shaping, &mut self.shown, &touched);
                }
                Some(Err(_)) => {
                    self.shown.remove(topic);
                    with.ctx.list(topic, Vec::new());
                }
                None => {}
            }
        }
    }

    pub(in super::super) fn publish_places(&self, with: &Publishing<'_>) {
        for path in self.open.keys() {
            self.publish_place(path, with);
        }
    }

    fn publish_place(&self, path: &Path, with: &Publishing<'_>) {
        let Some(folder) = self.open.get(path) else {
            return;
        };
        for (topic, _) in self
            .places
            .iter()
            .filter(|(_, place)| place.as_path() == path)
        {
            with.ctx.state(
                topic,
                place_state(path, folder, self.live(path), with.memory),
            );
        }
    }

    pub(in super::super) fn publish_arrivals(&mut self, with: &Publishing<'_>) {
        let mut moved = Vec::new();
        for (path, folder) in &mut self.open {
            let arrivals = with.arrivals.in_folder(path);
            if arrivals == folder.arrivals {
                continue;
            }
            if !arrivals::only_fractions_moved(&folder.arrivals, &arrivals) {
                moved.push(path.clone());
                continue;
            }
            folder.arrivals = arrivals;
            let Some(Ok(listing)) = &folder.listing else {
                continue;
            };
            for (topic, view) in self.views.iter().filter(|(_, view)| view.path == *path) {
                if let Some(rows) = self.shown.get(topic) {
                    let shaping = Shaping::new(view, listing, &folder.arrivals, with);
                    with.ctx.edit_list(topic, shaping.arriving_edits(rows));
                }
            }
        }
        for path in moved {
            self.publish_rows(&path, with);
        }
    }
}

fn publish_view(
    topic: &str,
    shaping: &Shaping<'_>,
    shown: &mut HashMap<String, ShownRows>,
    touched: &BTreeSet<OsString>,
) {
    let edits = shown
        .get_mut(topic)
        .and_then(|rows| shaping.edits(rows, touched));
    if let Some(edits) = edits {
        shaping.with.ctx.edit_list(topic, edits);
    } else {
        let (rows, values) = shaping.all();
        shown.insert(topic.to_string(), rows);
        shaping.with.ctx.list(topic, values);
    }
}
