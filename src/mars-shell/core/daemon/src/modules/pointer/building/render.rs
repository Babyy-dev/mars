use resvg::tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};
use resvg::usvg::Tree;

#[must_use]
pub(super) fn rendered(drawing: &Tree, width: u32, height: u32) -> Pixmap {
    let mut pixmap = blank(width, height);
    let size = drawing.size();
    let fit = Transform::from_scale(width as f32 / size.width(), height as f32 / size.height());
    resvg::render(drawing, fit, &mut pixmap.as_mut());
    pixmap
}

#[must_use]
pub(super) fn resized(picture: &Pixmap, width: u32, height: u32) -> Pixmap {
    if picture.width() == width && picture.height() == height {
        return picture.clone();
    }
    let mut pixmap = blank(width, height);
    let fit = Transform::from_scale(
        width as f32 / picture.width() as f32,
        height as f32 / picture.height() as f32,
    );
    let smooth = PixmapPaint {
        quality: FilterQuality::Bicubic,
        ..PixmapPaint::default()
    };
    pixmap.draw_pixmap(0, 0, picture.as_ref(), &smooth, fit, None);
    pixmap
}

fn blank(width: u32, height: u32) -> Pixmap {
    Pixmap::new(width, height).expect("pointer images are between 1 and 32767 px a side")
}
