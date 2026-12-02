use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use super::build_error::BuildError;
use super::ready_made::ReadyShape;
use super::shape::{DrawnFrame, Look, Shape};

const HYPRCURSOR_UTIL: &str = "hyprcursor-util";
const CURSORS_DIRECTORY: &str = "hyprcursors";
const MANIFEST: &str = "manifest.hl";
const META: &str = "meta.hl";
const MADE_THEME_PREFIX: &str = "theme_";
const SOURCE_FOLDER: &str = "hyprcursor-source";
const MADE_FOLDER: &str = "hyprcursor-made";
const RESIZE_ALGORITHM: &str = "bilinear";
const SIZE_IGNORED_FOR_SVG: u32 = 0;

struct Picture {
    file: String,
    side: u32,
    delay: Option<Duration>,
    bytes: Vec<u8>,
}

pub(super) fn write_hyprcursor_theme(
    name: &str,
    shapes: &[Shape],
    workbench: &Path,
    theme: &Path,
) -> Result<(), BuildError> {
    let source = workbench.join(SOURCE_FOLDER);
    let made = workbench.join(MADE_FOLDER);
    write_source(name, shapes, &source)?;
    fs::create_dir(&made).map_err(BuildError::io("creating", &made))?;
    packed(&source, &made)?;
    let made_theme = made.join(format!("{MADE_THEME_PREFIX}{name}"));
    for part in [MANIFEST, CURSORS_DIRECTORY] {
        let from = made_theme.join(part);
        fs::rename(&from, theme.join(part)).map_err(BuildError::io("moving", &from))?;
    }
    Ok(())
}

fn write_source(name: &str, shapes: &[Shape], source: &Path) -> Result<(), BuildError> {
    let cursors = source.join(CURSORS_DIRECTORY);
    fs::create_dir_all(&cursors).map_err(BuildError::io("creating", &cursors))?;
    let manifest = source.join(MANIFEST);
    fs::write(&manifest, manifest_text(name)).map_err(BuildError::io("writing", &manifest))?;
    for shape in shapes {
        write_shape_folder(shape, &cursors.join(&shape.ready.name))?;
    }
    Ok(())
}

fn manifest_text(name: &str) -> String {
    format!("name = {name}\nversion = 1\ncursors_directory = {CURSORS_DIRECTORY}\n")
}

fn write_shape_folder(shape: &Shape, folder: &Path) -> Result<(), BuildError> {
    fs::create_dir(folder).map_err(BuildError::io("creating", folder))?;
    let pictures = match &shape.look {
        Look::Drawn(frames) => drawn_pictures(frames, &shape.ready.delays),
        Look::Bitmaps => bitmap_pictures(&shape.ready)?,
    };
    for picture in &pictures {
        let path = folder.join(&picture.file);
        fs::write(&path, &picture.bytes).map_err(BuildError::io("writing", &path))?;
    }
    let meta = folder.join(META);
    fs::write(&meta, meta_text(&shape.ready, &pictures)).map_err(BuildError::io("writing", &meta))
}

fn drawn_pictures(frames: &[DrawnFrame], delays: &[Duration]) -> Vec<Picture> {
    let animated = frames.len() > 1;
    frames
        .iter()
        .zip(delays)
        .enumerate()
        .map(|(index, (frame, delay))| Picture {
            file: format!("frame-{}.svg", index + 1),
            side: SIZE_IGNORED_FOR_SVG,
            delay: animated.then_some(*delay),
            bytes: frame.svg.clone().into_bytes(),
        })
        .collect()
}

fn bitmap_pictures(ready: &ReadyShape) -> Result<Vec<Picture>, BuildError> {
    let mut pictures = Vec::new();
    for (nominal, images) in &ready.bitmaps {
        let animated = images.len() > 1;
        for (index, image) in images.iter().enumerate() {
            let bytes = image
                .pixels
                .encode_png()
                .map_err(|source| BuildError::Png {
                    shape: ready.name.clone(),
                    source,
                })?;
            pictures.push(Picture {
                file: format!("{nominal}-{}.png", index + 1),
                side: image.width(),
                delay: animated.then_some(image.delay),
                bytes,
            });
        }
    }
    Ok(pictures)
}

fn meta_text(ready: &ReadyShape, pictures: &[Picture]) -> String {
    let mut lines = vec![
        format!("resize_algorithm = {RESIZE_ALGORITHM}"),
        format!("hotspot_x = {:.4}", ready.spot.x),
        format!("hotspot_y = {:.4}", ready.spot.y),
    ];
    lines.extend(
        ready
            .aliases
            .iter()
            .map(|alias| format!("define_override = {alias}")),
    );
    lines.extend(pictures.iter().map(size_line));
    lines.push(String::new());
    lines.join("\n")
}

fn size_line(picture: &Picture) -> String {
    match picture.delay {
        Some(delay) => format!(
            "define_size = {}, {}, {}",
            picture.side,
            picture.file,
            delay.as_millis()
        ),
        None => format!("define_size = {}, {}", picture.side, picture.file),
    }
}

fn packed(source: &Path, made: &Path) -> Result<(), BuildError> {
    let output = Command::new(HYPRCURSOR_UTIL)
        .arg("--create")
        .arg(source)
        .arg("--output")
        .arg(made)
        .stdin(Stdio::null())
        .output()
        .map_err(|source| BuildError::HyprcursorNotStarted { source })?;
    if output.status.success() {
        return Ok(());
    }
    Err(BuildError::Hyprcursor {
        said: String::from_utf8_lossy(&output.stderr).trim().to_string(),
    })
}
