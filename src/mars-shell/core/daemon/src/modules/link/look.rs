use std::collections::HashMap;
use std::time::Duration;

use super::devices::Device;

pub(super) const LOOK_LIMIT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Look {
    #[default]
    Idle,
    Looking,
    NotFound,
}

impl Look {
    #[must_use]
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Look::Idle => "",
            Look::Looking => "looking",
            Look::NotFound => "not_found",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct LookNumber(u64);

struct KeptLook {
    number: LookNumber,
    look: Look,
}

#[derive(Default)]
pub(super) struct Looks {
    by_key: HashMap<String, KeptLook>,
    started: u64,
}

impl Looks {
    pub(super) fn start(&mut self, key: &str) -> LookNumber {
        self.started += 1;
        let number = LookNumber(self.started);
        let look = Look::Looking;
        self.by_key
            .insert(key.to_string(), KeptLook { number, look });
        number
    }

    pub(super) fn ran_out(&mut self, key: &str, number: LookNumber) -> bool {
        match self.by_key.get_mut(key) {
            Some(kept) if kept.number == number && kept.look == Look::Looking => {
                kept.look = Look::NotFound;
                true
            }
            _ => false,
        }
    }

    pub(super) fn failed(&mut self, key: &str, number: LookNumber) -> bool {
        let current = self
            .by_key
            .get(key)
            .is_some_and(|kept| kept.number == number);
        if current {
            self.by_key.remove(key);
        }
        current
    }

    pub(super) fn clear(&mut self) {
        self.by_key.clear();
    }

    pub(super) fn show_on(&mut self, devices: &mut [Device]) {
        self.by_key.retain(|key, _| {
            devices
                .iter()
                .any(|device| device.key == *key && !device.is_linked())
        });
        for device in devices {
            device.look = self.of(&device.key);
        }
    }

    fn of(&self, key: &str) -> Look {
        self.by_key.get(key).map_or(Look::Idle, |kept| kept.look)
    }
}

#[cfg(test)]
mod tests {
    use super::super::devices;
    use super::*;

    fn tablet(link: &str) -> Vec<Device> {
        devices::listed(vec![(
            "tab".into(),
            "Tab".into(),
            link.into(),
            String::new(),
            true,
        )])
    }

    fn shown(looks: &mut Looks, link: &str) -> Look {
        let mut devices = tablet(link);
        looks.show_on(&mut devices);
        devices[0].look
    }

    #[test]
    fn a_look_that_runs_out_is_not_found_until_another_starts() {
        let mut looks = Looks::default();
        let first = looks.start("tab");
        assert_eq!(shown(&mut looks, ""), Look::Looking);
        assert!(looks.ran_out("tab", first));
        assert_eq!(shown(&mut looks, ""), Look::NotFound);
        looks.start("tab");
        assert_eq!(shown(&mut looks, ""), Look::Looking);
    }

    #[test]
    fn an_older_look_running_out_leaves_the_newer_one_looking() {
        let mut looks = Looks::default();
        let first = looks.start("tab");
        let second = looks.start("tab");
        assert!(!looks.ran_out("tab", first));
        assert!(!looks.failed("tab", first));
        assert_eq!(shown(&mut looks, ""), Look::Looking);
        assert!(looks.failed("tab", second));
        assert_eq!(shown(&mut looks, ""), Look::Idle);
    }

    #[test]
    fn a_device_that_is_reached_or_forgotten_drops_its_look() {
        let mut looks = Looks::default();
        let look = looks.start("tab");
        assert_eq!(shown(&mut looks, "wifi"), Look::Idle);
        assert!(!looks.ran_out("tab", look));
        assert_eq!(shown(&mut looks, ""), Look::Idle);

        looks.start("tab");
        looks.show_on(&mut []);
        assert_eq!(shown(&mut looks, ""), Look::Idle);
    }
}
