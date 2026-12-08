use std::path::PathBuf;

use tokio::task::JoinSet;

use super::super::Done;
use super::super::folder_helpers::FolderHelpers;
use super::super::templates;
use super::super::watching::Change;
use super::open_folders::Folders;
use crate::modules::fileops::mounts;

pub(super) struct FollowedTemplates {
    folder: Option<PathBuf>,
    watched: bool,
    changed: bool,
    latest_read: u64,
}

impl Folders {
    pub(in super::super) fn follow_templates(
        &mut self,
        folder: Option<PathBuf>,
        jobs: &mut JoinSet<Done>,
    ) {
        let watched = folder
            .as_deref()
            .is_some_and(|folder| mounts::stallable_top(folder).is_none());
        if let Some(folder) = folder.as_deref().filter(|_| watched) {
            self.watches.hold(folder);
        }
        self.templates = Some(FollowedTemplates {
            folder,
            watched,
            changed: true,
            latest_read: 0,
        });
        self.reread_changed_templates(jobs);
    }

    pub(in super::super) fn leave_templates(&mut self) {
        if let Some(FollowedTemplates {
            folder: Some(folder),
            watched: true,
            ..
        }) = self.templates.take()
        {
            self.watches.release(&folder);
        }
    }

    #[must_use]
    pub(in super::super) fn templates_read_is_latest(&self, read: u64) -> bool {
        self.templates
            .as_ref()
            .is_some_and(|followed| followed.latest_read == read)
    }

    pub(super) fn note_templates_change(&mut self, change: &Change) {
        if let Some(followed) = &mut self.templates {
            followed.changed |= followed.folder.as_ref() == Some(&change.path);
        }
    }

    #[must_use]
    pub(super) fn templates_changed(&self) -> bool {
        self.templates
            .as_ref()
            .is_some_and(|followed| followed.changed)
    }

    pub(super) fn reread_changed_templates(&mut self, jobs: &mut JoinSet<Done>) {
        let Some(followed) = &mut self.templates else {
            return;
        };
        if !std::mem::take(&mut followed.changed) {
            return;
        }
        self.generations += 1;
        followed.latest_read = self.generations;
        read_templates(
            self.generations,
            followed.folder.clone(),
            &self.helpers,
            jobs,
        );
    }
}

fn read_templates(
    read: u64,
    folder: Option<PathBuf>,
    helpers: &FolderHelpers,
    jobs: &mut JoinSet<Done>,
) {
    let Some(folder) = folder else {
        jobs.spawn(async move {
            Done::Templates {
                read,
                listed: templates::listed(Vec::new()),
            }
        });
        return;
    };
    if let Some(top) = mounts::stallable_top(&folder) {
        let helpers = helpers.clone();
        jobs.spawn(async move {
            let files = templates::files_helped(&helpers, &top, &folder).await;
            Done::Templates {
                read,
                listed: templates::listed(files),
            }
        });
        return;
    }
    jobs.spawn_blocking(move || Done::Templates {
        read,
        listed: templates::listed(templates::files_in(&folder)),
    });
}
