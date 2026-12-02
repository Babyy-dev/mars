use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use super::build_error::BuildError;
use super::marker::without_hotspot_marker;
use super::recolour::{Recolour, recoloured};

const SVG_EXTENSION: &str = "svg";
const NUMBER_SEPARATORS: [char; 2] = ['-', '_'];

pub(super) struct Drawing {
    pub frames: Vec<PathBuf>,
}

#[derive(Default)]
pub(super) struct Drawings {
    by_name: BTreeMap<String, Vec<Drawing>>,
}

struct NumberedFile {
    number: u32,
    path: PathBuf,
}

#[derive(Default)]
struct FolderListing {
    subfolders: Vec<PathBuf>,
    single_files: Vec<(String, PathBuf)>,
    numbered_files: BTreeMap<String, Vec<NumberedFile>>,
}

impl Drawing {
    pub(super) fn texts(&self, recolour: Option<&Recolour>) -> Result<Vec<String>, BuildError> {
        self.frames
            .iter()
            .map(|frame| -> Result<String, BuildError> {
                let text = fs::read_to_string(frame).map_err(BuildError::io("reading", frame))?;
                let text = without_hotspot_marker(&text);
                Ok(match recolour {
                    Some(recolour) => recoloured(&text, recolour),
                    None => text.into_owned(),
                })
            })
            .collect()
    }
}

impl Drawings {
    pub(super) fn index(folder: &Path) -> Result<Drawings, BuildError> {
        let listing = FolderListing::of(folder)?;
        let mut drawings = Drawings::default();
        for subfolder in &listing.subfolders {
            let Some(name) = file_name(subfolder) else {
                continue;
            };
            let frames = numbered_frames_in(subfolder)?;
            if !frames.is_empty() {
                drawings.add(name, frames);
            }
        }
        for (name, files) in &listing.numbered_files {
            drawings.add(name, files.iter().map(|file| file.path.clone()).collect());
        }
        for (name, path) in &listing.single_files {
            drawings.add(name, vec![path.clone()]);
        }
        for (name, files) in &listing.numbered_files {
            for file in files.iter().rev() {
                drawings.add(name, vec![file.path.clone()]);
            }
        }
        Ok(drawings)
    }

    #[must_use]
    pub(super) fn named(&self, name: &str) -> &[Drawing] {
        self.by_name
            .get(name)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    fn add(&mut self, name: &str, frames: Vec<PathBuf>) {
        self.by_name
            .entry(name.to_string())
            .or_default()
            .push(Drawing { frames });
    }
}

impl FolderListing {
    fn of(folder: &Path) -> Result<FolderListing, BuildError> {
        let mut listing = FolderListing::default();
        for path in entries(folder)? {
            if path.is_dir() {
                listing.subfolders.push(path);
                continue;
            }
            let Some(stem) = svg_stem(&path) else {
                continue;
            };
            if let Some((name, number)) = numbered_name(stem) {
                listing
                    .numbered_files
                    .entry(name.to_string())
                    .or_default()
                    .push(NumberedFile {
                        number,
                        path: path.clone(),
                    });
            }
            listing.single_files.push((stem.to_string(), path));
        }
        for files in listing.numbered_files.values_mut() {
            files.sort_by_key(|file| file.number);
        }
        Ok(listing)
    }
}

fn entries(folder: &Path) -> Result<Vec<PathBuf>, BuildError> {
    let listing = fs::read_dir(folder).map_err(BuildError::io("listing", folder))?;
    let mut paths = Vec::new();
    for entry in listing {
        paths.push(entry.map_err(BuildError::io("listing", folder))?.path());
    }
    paths.sort();
    Ok(paths)
}

fn numbered_frames_in(folder: &Path) -> Result<Vec<PathBuf>, BuildError> {
    let mut frames: Vec<(Option<u32>, PathBuf)> = entries(folder)?
        .into_iter()
        .filter_map(|path| {
            let number = numbered_name(svg_stem(&path)?).map(|(_, number)| number);
            Some((number, path))
        })
        .collect();
    frames.sort();
    Ok(frames.into_iter().map(|(_, path)| path).collect())
}

fn file_name(path: &Path) -> Option<&str> {
    path.file_name().and_then(OsStr::to_str)
}

fn svg_stem(path: &Path) -> Option<&str> {
    if !path.is_file() || path.extension() != Some(OsStr::new(SVG_EXTENSION)) {
        return None;
    }
    path.file_stem().and_then(OsStr::to_str)
}

fn numbered_name(stem: &str) -> Option<(&str, u32)> {
    let name_end = stem
        .trim_end_matches(|letter: char| letter.is_ascii_digit())
        .len();
    let number: u32 = stem[name_end..].parse().ok()?;
    let name = stem[..name_end].strip_suffix(NUMBER_SEPARATORS)?;
    (!name.is_empty()).then_some((name, number))
}
