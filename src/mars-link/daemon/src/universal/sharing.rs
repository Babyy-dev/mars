use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Sharing {
    AllBut(BTreeSet<String>),
    Only(BTreeSet<String>),
}

impl Default for Sharing {
    fn default() -> Self {
        Sharing::AllBut(BTreeSet::new())
    }
}

impl Sharing {
    #[must_use]
    pub(crate) fn none() -> Self {
        Sharing::Only(BTreeSet::new())
    }

    #[must_use]
    pub(crate) fn with(&self, device: &str) -> bool {
        match self {
            Sharing::AllBut(withheld) => !withheld.contains(device),
            Sharing::Only(shared) => shared.contains(device),
        }
    }

    pub(crate) fn set(&mut self, device: &str, on: bool) {
        let (listed, listing) = match self {
            Sharing::AllBut(withheld) => (withheld, !on),
            Sharing::Only(shared) => (shared, on),
        };
        if listing {
            listed.insert(device.to_owned());
        } else {
            listed.remove(device);
        }
    }

    pub(crate) fn forget(&mut self, device: &str) {
        let (Sharing::AllBut(listed) | Sharing::Only(listed)) = self;
        listed.remove(device);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_device_is_shared_until_turned_off() {
        let mut sharing = Sharing::default();
        assert!(sharing.with("phone"));
        sharing.set("phone", false);
        assert!(!sharing.with("phone"));
        assert!(sharing.with("tablet"));
        sharing.set("phone", true);
        assert!(sharing.with("phone"));
    }

    #[test]
    fn after_a_cut_short_capture_only_devices_turned_on_again_are_shared() {
        let mut sharing = Sharing::none();
        assert!(!sharing.with("phone"));
        sharing.set("tablet", true);
        assert!(sharing.with("tablet"));
        assert!(!sharing.with("phone"));
    }

    #[test]
    fn a_forgotten_device_comes_back_with_the_default() {
        let mut sharing = Sharing::default();
        sharing.set("phone", false);
        sharing.forget("phone");
        assert!(sharing.with("phone"));
        let mut latched = Sharing::none();
        latched.set("phone", true);
        latched.forget("phone");
        assert!(!latched.with("phone"));
    }
}
