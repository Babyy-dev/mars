use std::time::Duration;

use serde_json::Value;

use crate::util::py;

use super::files::{Files, Iface, s};
use super::glyphs::{GLYPH_ALERT, GLYPH_OFF, GLYPH_ON, GLYPH_WAIT};

const VERIFY_FOR: Duration = Duration::from_secs(12);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::modules::vpn) enum StatusKind {
    Off,
    Wait,
    Connecting,
    Silent,
    Bypassed,
    Blocked,
    On,
}

impl StatusKind {
    pub(in crate::modules::vpn) fn as_str(self) -> &'static str {
        match self {
            StatusKind::Off => "off",
            StatusKind::Wait => "wait",
            StatusKind::Connecting => "connecting",
            StatusKind::Silent => "silent",
            StatusKind::Bypassed => "bypassed",
            StatusKind::Blocked => "blocked",
            StatusKind::On => "on",
        }
    }

    pub(super) fn glyph(self) -> &'static str {
        match self {
            StatusKind::On => GLYPH_ON,
            StatusKind::Off => GLYPH_OFF,
            StatusKind::Connecting | StatusKind::Wait => GLYPH_WAIT,
            StatusKind::Silent | StatusKind::Bypassed | StatusKind::Blocked => GLYPH_ALERT,
        }
    }

    pub(super) fn is_alert(self) -> bool {
        matches!(
            self,
            StatusKind::Silent | StatusKind::Bypassed | StatusKind::Blocked
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::modules::vpn) struct Status {
    pub kind: StatusKind,
    pub name: Option<String>,
}

impl Status {
    pub(in crate::modules::vpn) fn tunnel_up(&self) -> Option<&str> {
        let up = matches!(
            self.kind,
            StatusKind::On | StatusKind::Connecting | StatusKind::Silent | StatusKind::Bypassed
        );
        if up { self.name.as_deref() } else { None }
    }
}

impl Files {
    pub(in crate::modules::vpn) fn tunnel(&self) -> Option<&Iface> {
        self.net.iter().filter(|i| i.wireguard).find(|i| {
            self.index
                .iter()
                .any(|e| e.get("name").and_then(Value::as_str) == Some(i.name.as_str()))
        })
    }

    fn up_since(&self) -> f64 {
        py::number(self.state.get("up_since"), 0.0)
    }

    pub(in crate::modules::vpn) fn status(&self, now: f64) -> Status {
        let intended = s(&self.state, "profile").filter(|p| !p.is_empty());
        if let Some(t) = self.tunnel() {
            let kind = if s(&self.state, "bypassed") == Some(t.name.as_str()) {
                StatusKind::Bypassed
            } else if t.rx_packets > 0 {
                StatusKind::On
            } else if now - self.up_since() < VERIFY_FOR.as_secs_f64() {
                StatusKind::Connecting
            } else {
                StatusKind::Silent
            };
            return Status {
                kind,
                name: Some(t.name.clone()),
            };
        }
        if let Some(owner) = &self.killswitch {
            return Status {
                kind: StatusKind::Blocked,
                name: Some(intended.map_or_else(|| owner.clone(), String::from)),
            };
        }
        match intended {
            Some(i) => Status {
                kind: StatusKind::Wait,
                name: Some(i.to_string()),
            },
            None => Status {
                kind: StatusKind::Off,
                name: None,
            },
        }
    }

    pub(in crate::modules::vpn) fn silent_edge(&self, now: f64) -> Option<f64> {
        let t = self.tunnel()?;
        if t.rx_packets > 0 || s(&self.state, "bypassed") == Some(t.name.as_str()) {
            return None;
        }
        let at = self.up_since() + VERIFY_FOR.as_secs_f64();
        (at > now).then_some(at)
    }
}
