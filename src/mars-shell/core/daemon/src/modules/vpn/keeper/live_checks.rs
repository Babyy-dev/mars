use serde_json::Value;

use super::{
    Counters, ICON, ICON_ACQUIRING, ICON_DISCONNECTED, Job, Keeper, Network, RECHECK_ROUTES,
    RETRY_MIN, Routes, SILENT_RESTART, STALL_AFTER, STALLED_PACKETS_SENT, Seen, Urgency, restarted,
    text,
};
use crate::modules::vpn::model;
use crate::util::py;

impl Keeper {
    pub(super) fn check_routes(&mut self, w: &mut dyn Network, name: &str, seen: &Seen) {
        let (now, profiles) = (seen.now, seen.profiles);
        let bypassed_before = text(seen.state, "bypassed");
        if !w.bypassed(name) {
            self.routes = Routes::Settled;
            if bypassed_before.is_some() {
                w.save_state(vec![("bypassed", Value::Null)]);
                self.backoff = RETRY_MIN;
                self.retry_at = 0.0;
                let back = model::describe(profiles, Some(name));
                w.notify("VPN back", &back, ICON, Urgency::Normal);
                self.exit_lookup_wanted = true;
            }
            return;
        }
        let first_sighting = self.routes != Routes::Suspect && bypassed_before != Some(name);
        self.routes = Routes::Suspect;
        self.later(Job::Check, w.mono(), RECHECK_ROUTES);
        if first_sighting {
            return;
        }
        if bypassed_before != Some(name) {
            w.log(&format!("traffic is going around {name}; restarting it"));
            w.save_state(vec![("bypassed", name.into())]);
            let place = model::describe(profiles, Some(name));
            w.notify(
                "VPN not protecting you",
                &format!("Traffic was going around {place}. Reconnecting…"),
                ICON_DISCONNECTED,
                Urgency::Critical,
            );
        }
        if now < self.retry_at {
            return;
        }
        if restarted(w, name) {
            w.save_state(vec![("up_since", now.into())]);
            if w.files().killswitch.as_deref() == Some(name) {
                w.raise_killswitch(name);
            }
        }
        self.retry_later(now);
    }

    pub(super) fn check_stall(&mut self, w: &mut dyn Network, name: &str, seen: &Seen) -> bool {
        let now = seen.now;
        let traffic = w.traffic(name);
        let place = model::describe(seen.profiles, Some(name));
        if traffic.received == 0 {
            self.restart_if_silent_too_long(w, name, seen, &place);
            return false;
        }
        if self.silent_told {
            self.silent_told = false;
            w.notify("VPN connected", &place, ICON, Urgency::Normal);
        }
        let fresh = match &self.counters {
            Some(c) => c.name != name || traffic.received > c.traffic.received,
            None => true,
        };
        if fresh {
            self.counters = Some(Counters {
                name: name.to_string(),
                since: now,
                traffic,
            });
            return true;
        }
        let stalled = self.counters.as_ref().is_some_and(|c| {
            now - c.since > STALL_AFTER.as_secs_f64()
                && traffic.sent - c.traffic.sent >= STALLED_PACKETS_SENT
        });
        if stalled {
            w.log(&format!("{name} stopped answering; restarting it"));
            w.notify(
                "VPN not responding",
                &format!("Reconnecting to {place}…"),
                ICON_ACQUIRING,
                Urgency::Normal,
            );
            self.counters = None;
            if restarted(w, name) && w.files().killswitch.as_deref() == Some(name) {
                w.raise_killswitch(name);
            }
            w.save_state(vec![("changed", now.into()), ("up_since", now.into())]);
        }
        true
    }

    fn restart_if_silent_too_long(
        &mut self,
        w: &mut dyn Network,
        name: &str,
        seen: &Seen,
        place: &str,
    ) {
        let now = seen.now;
        let up_since = py::number(seen.state.get("up_since"), now);
        if now - up_since <= SILENT_RESTART.as_secs_f64() || now < self.retry_at {
            return;
        }
        if !self.silent_told {
            w.notify(
                "VPN not responding",
                &format!("{place} isn't answering. Trying again…"),
                ICON_ACQUIRING,
                Urgency::Normal,
            );
            self.silent_told = true;
        }
        if restarted(w, name) {
            w.save_state(vec![("up_since", now.into()), ("changed", now.into())]);
            if w.files().killswitch.as_deref() == Some(name) {
                w.raise_killswitch(name);
            }
            self.exit_lookup_wanted = true;
        }
        self.retry_later(now);
    }
}
