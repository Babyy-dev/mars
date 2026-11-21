use serde_json::{Value, json};

pub(super) const TOPIC: &str = "drag";
const EVENT: &str = "marsdrag>>";
const URI_LIST: &str = "text/uri-list";
const LINK: &str = "text/x-moz-url";
const TEXT: [&str; 5] = [
    "text/plain",
    "text/plain;charset=utf-8",
    "UTF8_STRING",
    "TEXT",
    "STRING",
];
const IMAGE: &str = "image/";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sendable {
    Files,
    Url,
    Text,
}

impl Sendable {
    fn word(self) -> &'static str {
        match self {
            Sendable::Files => "files",
            Sendable::Url => "url",
            Sendable::Text => "text",
        }
    }

    fn offered_as(mimes: &[&str]) -> Option<Sendable> {
        if mimes.contains(&LINK) {
            return Some(Sendable::Url);
        }
        if mimes.contains(&URI_LIST) {
            return Some(Sendable::Files);
        }
        mimes
            .iter()
            .any(|mime| TEXT.contains(mime))
            .then_some(Sendable::Text)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Point {
    x: f64,
    y: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum DragEvent {
    Started {
        sendable: Option<Sendable>,
        image: bool,
    },
    Moved(Point),
    Ended,
}

impl DragEvent {
    pub(super) fn heard(line: &[u8]) -> Option<DragEvent> {
        let line = str::from_utf8(line).ok()?.trim_end();
        let said = line.strip_prefix(EVENT)?;
        let (what, rest) = said.split_once(',').unwrap_or((said, ""));
        match what {
            "start" => {
                let mimes: Vec<&str> = rest.split(',').filter(|mime| !mime.is_empty()).collect();
                Some(DragEvent::Started {
                    sendable: Sendable::offered_as(&mimes),
                    image: mimes.iter().any(|mime| mime.starts_with(IMAGE)),
                })
            }
            "move" => {
                let (x, y) = rest.split_once(',')?;
                Some(DragEvent::Moved(Point {
                    x: x.parse().ok()?,
                    y: y.parse().ok()?,
                }))
            }
            "end" => Some(DragEvent::Ended),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Drag {
    active: bool,
    sendable: Option<Sendable>,
    image: bool,
    at: Option<Point>,
}

impl Drag {
    pub(super) fn follow(&mut self, event: DragEvent) {
        match event {
            DragEvent::Started { sendable, image } => {
                *self = Drag {
                    active: true,
                    sendable,
                    image,
                    at: None,
                };
            }
            DragEvent::Moved(at) if self.active => self.at = Some(at),
            DragEvent::Moved(_) => {}
            DragEvent::Ended => self.active = false,
        }
    }

    pub(super) fn json(self) -> Value {
        json!({
            "active": self.active,
            "sendable": self.sendable.is_some(),
            "what": self.sendable.map(Sendable::word),
            "image": self.image,
            "x": self.at.map(|at| at.x),
            "y": self.at.map(|at| at.y),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown_after(lines: &[&str]) -> Value {
        let mut drag = Drag::default();
        for line in lines {
            if let Some(event) = DragEvent::heard(line.as_bytes()) {
                drag.follow(event);
            }
        }
        drag.json()
    }

    #[test]
    fn a_file_managers_drag_sends_files() {
        assert_eq!(
            shown_after(&["marsdrag>>start,text/uri-list,x-special/gnome-icon-list\n"]),
            json!({
                "active": true, "sendable": true, "what": "files", "image": false,
                "x": null, "y": null,
            })
        );
    }

    #[test]
    fn a_browsers_link_or_picture_is_a_url_and_says_it_offered_an_image() {
        let shown =
            shown_after(&["marsdrag>>start,image/png,text/uri-list,text/x-moz-url,text/html"]);
        assert_eq!(
            (shown["what"].clone(), shown["image"].clone()),
            (json!("url"), json!(true))
        );
    }

    #[test]
    fn the_pointer_is_followed_only_during_a_drag() {
        let shown = shown_after(&[
            "marsdrag>>move,5,5",
            "marsdrag>>start,text/plain",
            "marsdrag>>move,1820.5,40",
        ]);
        assert_eq!(
            (shown["x"].clone(), shown["y"].clone()),
            (json!(1820.5), json!(40.0))
        );
        assert_eq!(shown_after(&["marsdrag>>move,5,5"])["x"], Value::Null);
        assert_eq!(
            shown_after(&["marsdrag>>start,text/plain"])["x"],
            Value::Null
        );
    }

    #[test]
    fn plain_text_alone_goes_to_the_clipboard() {
        assert_eq!(
            shown_after(&["marsdrag>>start,text/plain;charset=utf-8,UTF8_STRING"])["what"],
            "text"
        );
    }

    #[test]
    fn a_drag_with_nothing_a_device_takes_is_not_sendable() {
        assert_eq!(
            shown_after(&["marsdrag>>start,application/x-color,text/html"]),
            json!({
                "active": true, "sendable": false, "what": null, "image": false,
                "x": null, "y": null,
            })
        );
    }

    #[test]
    fn the_end_keeps_what_was_offered_so_the_drop_can_still_ask() {
        assert_eq!(
            shown_after(&[
                "marsdrag>>start,image/jpeg,text/x-moz-url",
                "workspace>>2",
                "marsdrag>>end,dropped",
            ]),
            json!({
                "active": false, "sendable": true, "what": "url", "image": true,
                "x": null, "y": null,
            })
        );
    }
}
