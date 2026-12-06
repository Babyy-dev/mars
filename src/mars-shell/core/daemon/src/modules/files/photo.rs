use std::fs;
use std::io::BufReader;
use std::ops::RangeInclusive;

use exif::{Exif, In, Reader, Tag, Value as ExifValue};
use jiff::civil::DateTime;
use serde_json::{Map, Value};

const EXIF_STAMP: &str = "%Y:%m:%d %H:%M:%S";
const TURNED_ORIENTATIONS: RangeInclusive<u32> = 5..=8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PictureSize {
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Shot {
    pub taken: Option<DateTime>,
    pub camera: Option<String>,
    pub size: Option<PictureSize>,
}

pub(super) fn shot(file: fs::File) -> Option<Shot> {
    let exif = exif_of(file)?;
    Some(Shot {
        taken: taken(&exif),
        camera: camera(&exif),
        size: picture_size(&exif),
    })
}

pub(super) fn facts(file: fs::File) -> Option<Value> {
    let exif = exif_of(file)?;
    let found = [
        (
            "taken",
            taken(&exif).map(|moment| Value::from(moment.to_string())),
        ),
        ("camera", camera(&exif).map(Value::from)),
        ("lens", text(&exif, Tag::LensModel).map(Value::from)),
        ("aperture", measure(&exif, Tag::FNumber).map(Value::from)),
        (
            "shutter",
            measure(&exif, Tag::ExposureTime).map(Value::from),
        ),
        (
            "iso",
            whole(&exif, Tag::PhotographicSensitivity).map(Value::from),
        ),
        ("focal", measure(&exif, Tag::FocalLength).map(Value::from)),
        (
            "orientation",
            whole(&exif, Tag::Orientation).map(Value::from),
        ),
    ];
    let facts: Map<String, Value> = found
        .into_iter()
        .filter_map(|(key, value)| Some((key.to_owned(), value?)))
        .collect();
    (!facts.is_empty()).then_some(Value::Object(facts))
}

fn exif_of(file: fs::File) -> Option<Exif> {
    Reader::new()
        .read_from_container(&mut BufReader::new(file))
        .ok()
}

fn taken(exif: &Exif) -> Option<DateTime> {
    let stamp = text(exif, Tag::DateTimeOriginal).or_else(|| text(exif, Tag::DateTime))?;
    DateTime::strptime(EXIF_STAMP, stamp).ok()
}

fn picture_size(exif: &Exif) -> Option<PictureSize> {
    let width = whole(exif, Tag::PixelXDimension).or_else(|| whole(exif, Tag::ImageWidth))?;
    let height = whole(exif, Tag::PixelYDimension).or_else(|| whole(exif, Tag::ImageLength))?;
    let turned = whole(exif, Tag::Orientation)
        .is_some_and(|orientation| TURNED_ORIENTATIONS.contains(&orientation));
    Some(if turned {
        PictureSize {
            width: height,
            height: width,
        }
    } else {
        PictureSize { width, height }
    })
}

fn camera(exif: &Exif) -> Option<String> {
    let make = text(exif, Tag::Make);
    let model = text(exif, Tag::Model);
    match (make, model) {
        (Some(make), Some(model)) if names_maker(&model, &make) => Some(model),
        (Some(make), Some(model)) => Some(format!("{make} {model}")),
        (make, model) => model.or(make),
    }
}

fn names_maker(model: &str, make: &str) -> bool {
    let brand = make.split_whitespace().next().unwrap_or(make);
    model
        .get(..brand.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(brand))
}

fn text(exif: &Exif, tag: Tag) -> Option<String> {
    let field = exif.get_field(tag, In::PRIMARY)?;
    let ExifValue::Ascii(parts) = &field.value else {
        return None;
    };
    let shown = String::from_utf8_lossy(parts.first()?);
    let shown = shown.trim_matches(|letter: char| letter == '\0' || letter.is_whitespace());
    (!shown.is_empty()).then(|| shown.to_owned())
}

fn measure(exif: &Exif, tag: Tag) -> Option<f64> {
    let field = exif.get_field(tag, In::PRIMARY)?;
    let ExifValue::Rational(parts) = &field.value else {
        return None;
    };
    let value = parts.first()?.to_f64();
    (value.is_finite() && value > 0.0).then_some(value)
}

fn whole(exif: &Exif, tag: Tag) -> Option<u32> {
    exif.get_field(tag, In::PRIMARY)?
        .value
        .get_uint(0)
        .filter(|value| *value > 0)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;
    use std::io::Write;
    use std::path::PathBuf;

    use exif::experimental::Writer;
    use exif::{Field, Rational};
    use serde_json::json;

    use super::*;

    fn ascii(tag: Tag, words: &str) -> Field {
        Field {
            tag,
            ifd_num: In::PRIMARY,
            value: ExifValue::Ascii(vec![words.as_bytes().to_vec()]),
        }
    }

    fn rational(tag: Tag, num: u32, denom: u32) -> Field {
        Field {
            tag,
            ifd_num: In::PRIMARY,
            value: ExifValue::Rational(vec![Rational { num, denom }]),
        }
    }

    fn short(tag: Tag, value: u16) -> Field {
        Field {
            tag,
            ifd_num: In::PRIMARY,
            value: ExifValue::Short(vec![value]),
        }
    }

    fn long(tag: Tag, value: u32) -> Field {
        Field {
            tag,
            ifd_num: In::PRIMARY,
            value: ExifValue::Long(vec![value]),
        }
    }

    fn photo_with(fields: &[Field], name: &str) -> PathBuf {
        let mut writer = Writer::new();
        for field in fields {
            writer.push_field(field);
        }
        let mut tiff = Cursor::new(Vec::new());
        writer.write(&mut tiff, false).unwrap();
        let path =
            std::env::temp_dir().join(format!("mars-photo-{name}-{}.tif", std::process::id()));
        fs::File::create(&path)
            .unwrap()
            .write_all(tiff.get_ref())
            .unwrap();
        path
    }

    fn facts_of(path: &PathBuf) -> Option<Value> {
        let found = facts(fs::File::open(path).unwrap());
        fs::remove_file(path).unwrap();
        found
    }

    #[test]
    fn a_photo_tells_when_and_how_it_was_taken() {
        let path = photo_with(
            &[
                ascii(Tag::Make, "Google"),
                ascii(Tag::Model, "Pixel 8"),
                ascii(Tag::LensModel, "Pixel 8 back camera 6.9mm f/1.68"),
                ascii(Tag::DateTimeOriginal, "2026:11:20 14:03:11"),
                rational(Tag::FNumber, 168, 100),
                rational(Tag::ExposureTime, 1, 250),
                rational(Tag::FocalLength, 69, 10),
                short(Tag::PhotographicSensitivity, 100),
                short(Tag::Orientation, 6),
            ],
            "full",
        );
        assert_eq!(
            facts_of(&path),
            Some(json!({
                "taken": "2026-11-20T14:03:11",
                "camera": "Google Pixel 8",
                "lens": "Pixel 8 back camera 6.9mm f/1.68",
                "aperture": 1.68,
                "shutter": 0.004,
                "iso": 100,
                "focal": 6.9,
                "orientation": 6,
            }))
        );
    }

    #[test]
    fn a_model_that_names_its_maker_is_not_named_twice() {
        let path = photo_with(
            &[
                ascii(Tag::Make, "NIKON CORPORATION"),
                ascii(Tag::Model, "NIKON D750"),
            ],
            "maker",
        );
        assert_eq!(facts_of(&path), Some(json!({"camera": "NIKON D750"})));
    }

    #[test]
    fn blank_or_broken_fields_are_left_out() {
        let path = photo_with(
            &[
                ascii(Tag::Model, "  "),
                ascii(Tag::DateTimeOriginal, "0000:00:00 00:00:00"),
                rational(Tag::FNumber, 0, 0),
            ],
            "blank",
        );
        assert_eq!(facts_of(&path), None);
    }

    #[test]
    fn a_turned_photo_tells_its_size_as_it_is_shown() {
        let path = photo_with(
            &[
                long(Tag::PixelXDimension, 4080),
                long(Tag::PixelYDimension, 3072),
                short(Tag::Orientation, 6),
                ascii(Tag::DateTimeOriginal, "2026:10:03 09:14:22"),
            ],
            "turned",
        );
        let found = shot(fs::File::open(&path).unwrap());
        fs::remove_file(&path).unwrap();
        let found = found.unwrap();
        assert_eq!(
            found.size,
            Some(PictureSize {
                width: 3072,
                height: 4080
            })
        );
        assert_eq!(
            found.taken.map(|moment| moment.to_string()).as_deref(),
            Some("2026-10-03T09:14:22")
        );
    }

    #[test]
    fn a_file_without_exif_has_no_photo_facts() {
        let path = std::env::temp_dir().join(format!("mars-photo-none-{}.txt", std::process::id()));
        fs::write(&path, b"just words").unwrap();
        assert_eq!(facts_of(&path), None);
    }
}
