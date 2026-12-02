use resvg::usvg::{Options, Tree};

use super::build_error::BuildError;
use super::drawings::Drawings;
use super::likeness::drawn_like;
use super::ready_made::ReadyShape;
use super::recolour::Recolour;

pub(super) struct DrawnFrame {
    pub svg: String,
    pub tree: Tree,
}

pub(super) enum Look {
    Drawn(Vec<DrawnFrame>),
    Bitmaps,
}

pub(super) struct Shape {
    pub ready: ReadyShape,
    pub look: Look,
}

impl Shape {
    pub(super) fn chosen(
        ready: ReadyShape,
        drawings: &Drawings,
        recolour: Option<&Recolour>,
    ) -> Result<Shape, BuildError> {
        let look = chosen_look(&ready, drawings, recolour)?;
        Ok(Shape { ready, look })
    }
}

fn chosen_look(
    ready: &ReadyShape,
    drawings: &Drawings,
    recolour: Option<&Recolour>,
) -> Result<Look, BuildError> {
    let with_same_frame_count = ready
        .names()
        .flat_map(|name| drawings.named(name))
        .filter(|drawing| drawing.frames.len() == ready.frame_count());
    for drawing in with_same_frame_count {
        let Some(frames) = parsed(drawing.texts(recolour)?) else {
            continue;
        };
        let fits = ready
            .largest_bitmaps()
            .is_none_or(|images| drawn_like(&frames, images));
        if fits {
            return Ok(Look::Drawn(frames));
        }
    }
    if ready.bitmaps.is_empty() {
        return Err(BuildError::NoDrawing {
            shape: ready.name.clone(),
        });
    }
    Ok(Look::Bitmaps)
}

fn parsed(svgs: Vec<String>) -> Option<Vec<DrawnFrame>> {
    let options = Options::default();
    svgs.into_iter()
        .map(|svg| {
            let tree = Tree::from_str(&svg, &options).ok()?;
            Some(DrawnFrame { svg, tree })
        })
        .collect()
}
