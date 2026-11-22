use serde_json::{Map, Value, json};

use super::look;
use crate::util::py;

const STARTING: &str = "starting";
const WAITING_FOR_YOU: [&str; 3] = ["pairing", "password", "sign-in"];
const GLYPH_INBOX: &str = "\u{F0361}";

#[derive(Clone, Debug, Default)]
pub(super) struct Service {
    pub name: String,
    pub bus: String,
    pub props: Map<String, Value>,
}

impl Service {
    pub(super) fn state(&self) -> String {
        match self.props.get("State") {
            Some(Value::String(s)) => s.clone(),
            Some(other) if !other.is_null() => other.to_string(),
            _ => STARTING.into(),
        }
    }

    pub(super) fn waits_for_you(&self) -> bool {
        WAITING_FOR_YOU.contains(&self.state().as_str())
    }

    pub(super) fn unread(&self) -> i64 {
        look::int(self.props.get("Unread"))
    }

    pub(super) fn text(&self, key: &str) -> String {
        self.props
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    }

    fn pairing_code(&self) -> String {
        self.text("PairingCode")
    }

    pub(super) fn account(&self) -> String {
        self.text("Account")
    }

    pub(super) fn title(&self) -> String {
        self.text("Title")
    }

    pub(super) fn picture(&self) -> String {
        self.text("Picture")
    }

    pub(super) fn title_or_app(&self) -> String {
        Some(self.title())
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| look::app_name(&self.name))
    }

    pub(super) fn shown_name(&self, among: &[&Service]) -> String {
        let title = self.title();
        if !title.is_empty() {
            return title;
        }
        let app = look::app_of(&self.name);
        let twins = if app.name.is_empty() {
            0
        } else {
            among
                .iter()
                .filter(|s| std::ptr::eq(look::app_of(&s.name), app))
                .count()
        };
        let name = look::app_name(&self.name);
        if twins > 1 && !self.account().is_empty() {
            format!("{name} · {}", self.account())
        } else {
            name
        }
    }

    fn call_now(&self) -> Map<String, Value> {
        match self.props.get("Call") {
            Some(Value::Object(c)) if c.get("id").is_some_and(|id| py::truthy_opt(Some(id))) => {
                c.clone()
            }
            _ => Map::new(),
        }
    }

    pub(super) fn row(&self) -> Value {
        json!({"id": self.name, "name": self.name, "bus": self.bus, "state": self.state(), "unread": self.unread(),
               "pairing_code": self.pairing_code(), "account": self.account()})
    }
}

pub(super) fn bar(list: &[&Service]) -> Value {
    let unread: i64 = list.iter().map(|s| s.unread()).sum();
    let lines: Vec<String> = list
        .iter()
        .map(|s| {
            let name = s.shown_name(list);
            match s.state().as_str() {
                "connected" => match s.unread() {
                    0 => format!("{name}: nothing unread"),
                    n => format!("{name}: {n} unread"),
                },
                _ if s.waits_for_you() => format!("{name}: waiting to be linked"),
                "logged-out" => format!("{name}: signed out"),
                _ => format!("{name}: connecting"),
            }
        })
        .collect();
    let away = !list.is_empty() && !list.iter().any(|s| s.state() == "connected");
    let state = if away {
        "away"
    } else if unread != 0 {
        "unread"
    } else {
        "quiet"
    };
    json!({"on": !list.is_empty(), "unread": unread, "state": state, "tooltip": lines.join("\n"), "glyph": GLYPH_INBOX})
}

pub(super) fn call(by_name: &[&Service]) -> Value {
    for s in by_name {
        let c = s.call_now();
        if !c.is_empty() {
            let mut out = c;
            out.insert("service".into(), s.name.clone().into());
            out.insert("service_name".into(), s.shown_name(by_name).into());
            out.insert("on".into(), true.into());
            return Value::Object(out);
        }
    }
    json!({"on": false})
}

#[cfg(test)]
mod goldens {
    use super::*;

    const GOLDENS: &str = include_str!("../../../../goldens/inbox.jsonl");

    #[test]
    fn rows_and_the_bar_icon_against_their_python() {
        let mut n = 0;
        for line in GOLDENS.lines() {
            let c: Value = serde_json::from_str(line).unwrap();
            let services: Vec<Service> = c["services"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| Service {
                    name: s[0].as_str().unwrap().into(),
                    bus: String::new(),
                    props: s[1].as_object().unwrap().clone(),
                })
                .collect();
            let mut by_name: Vec<&Service> = services.iter().collect();
            by_name.sort_by(|a, b| a.name.cmp(&b.name));
            let mut b = bar(&by_name);
            b.as_object_mut().unwrap().remove("glyph");
            assert_eq!(b, c["out"]["bar"], "{line}");
            let rows: Vec<Value> = by_name
                .iter()
                .map(|s| json!({"name": s.name, "state": s.state(), "unread": s.unread(), "pairing_code": s.pairing_code(),
                                "account": s.account(), "call": Value::Object(s.call_now())}))
                .collect();
            assert_eq!(Value::Array(rows), c["out"]["rows"], "{line}");
            assert_eq!(
                json!(services.iter().map(Service::unread).sum::<i64>()),
                c["out"]["total"]
            );
            n += 1;
        }
        assert_eq!(n, 305);
    }
}
