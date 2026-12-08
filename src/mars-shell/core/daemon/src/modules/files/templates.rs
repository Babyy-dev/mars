use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::folder_helpers::FolderHelpers;
use super::naming;
use crate::util::wire_path::wire_path;
use crate::util::xdg;

pub(super) const FAMILY: &str = "files.templates";
pub(super) const TOPIC: &str = "files.templates/all";

struct Template {
    name: String,
    path: PathBuf,
}

#[must_use]
pub(super) fn folder() -> Option<PathBuf> {
    xdg::user_dir_named("TEMPLATES").filter(|folder| *folder != xdg::home())
}

#[must_use]
pub(super) fn files_in(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .collect()
}

pub(super) async fn files_helped(
    helpers: &FolderHelpers,
    top: &Path,
    folder: &Path,
) -> Vec<PathBuf> {
    let read = helpers.read_folder(top, folder).await;
    read.entries
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, facts)| facts.regular)
        .map(|(name, _)| folder.join(name))
        .collect()
}

#[must_use]
pub(super) fn listed(files: Vec<PathBuf>) -> Value {
    let mut templates = named(files);
    templates.sort_by(|first, second| naming::natural_order(&first.name, &second.name));
    let rows: Vec<Value> = templates
        .iter()
        .map(|template| json!({"name": template.name, "path": wire_path(&template.path)}))
        .collect();
    json!({"templates": rows})
}

fn named(files: Vec<PathBuf>) -> Vec<Template> {
    let shown: Vec<(PathBuf, String)> = files
        .into_iter()
        .map(|path| {
            let name = file_name(&path);
            (path, name)
        })
        .filter(|(_, name)| !name.starts_with('.'))
        .collect();
    let mut stem_counts: HashMap<String, usize> = HashMap::new();
    for (_, name) in &shown {
        *stem_counts
            .entry(naming::stem(name).to_string())
            .or_default() += 1;
    }
    shown
        .into_iter()
        .map(|(path, name)| {
            let name = if stem_counts[naming::stem(&name)] > 1 {
                name
            } else {
                naming::stem(&name).to_string()
            };
            Template { name, path }
        })
        .collect()
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let path =
                std::env::temp_dir().join(format!("mars-core-{name}-{}", std::process::id()));
            fs::remove_dir_all(&path).ok();
            fs::create_dir_all(&path).unwrap();
            Scratch(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }

    fn names(value: &Value) -> Vec<&str> {
        value["templates"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["name"].as_str().unwrap())
            .collect()
    }

    #[test]
    fn files_in_the_folder_are_offered_by_name_without_extension_in_natural_order() {
        let folder = Scratch::new("templates-offered");
        for name in [
            "Report 10.odt",
            "Report 9.odt",
            "notes.md",
            "Makefile",
            "backup.tar.gz",
        ] {
            fs::write(folder.0.join(name), "").unwrap();
        }
        let listed = listed(files_in(&folder.0));
        assert_eq!(
            names(&listed),
            ["backup", "Makefile", "notes", "Report 9", "Report 10"]
        );
        assert_eq!(
            listed["templates"][0]["path"],
            folder.0.join("backup.tar.gz").to_str().unwrap()
        );
    }

    #[test]
    fn hidden_files_and_folders_are_not_templates() {
        let folder = Scratch::new("templates-hidden");
        fs::write(folder.0.join(".hidden.txt"), "").unwrap();
        fs::create_dir(folder.0.join("Letters")).unwrap();
        fs::write(folder.0.join("Letter.txt"), "").unwrap();
        assert_eq!(names(&listed(files_in(&folder.0))), ["Letter"]);
    }

    #[test]
    fn a_missing_folder_offers_nothing() {
        let folder = Scratch::new("templates-missing");
        let empty = json!({"templates": []});
        assert_eq!(listed(files_in(&folder.0.join("gone"))), empty);
    }

    #[test]
    fn templates_sharing_a_name_show_their_whole_file_names() {
        let folder = Scratch::new("templates-shared");
        for name in ["Report.odt", "Report.docx", "Letter.txt"] {
            fs::write(folder.0.join(name), "").unwrap();
        }
        assert_eq!(
            names(&listed(files_in(&folder.0))),
            ["Letter", "Report.docx", "Report.odt"]
        );
    }

    #[test]
    fn a_link_counts_by_what_it_points_at() {
        let folder = Scratch::new("templates-links");
        let elsewhere = Scratch::new("templates-links-target");
        fs::write(elsewhere.0.join("Invoice.odt"), "").unwrap();
        fs::create_dir(elsewhere.0.join("Drafts")).unwrap();
        std::os::unix::fs::symlink(
            elsewhere.0.join("Invoice.odt"),
            folder.0.join("Invoice.odt"),
        )
        .unwrap();
        std::os::unix::fs::symlink(elsewhere.0.join("Drafts"), folder.0.join("Drafts")).unwrap();
        std::os::unix::fs::symlink(elsewhere.0.join("gone"), folder.0.join("Broken.txt")).unwrap();
        assert_eq!(names(&listed(files_in(&folder.0))), ["Invoice"]);
    }
}
