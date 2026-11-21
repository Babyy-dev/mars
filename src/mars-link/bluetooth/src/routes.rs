use std::collections::BTreeMap;
use std::collections::BTreeSet;

use crate::gatt::ReportKind;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Subscription {
    #[default]
    None,
    Live,
    Remembered,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Delivery {
    Socket(String),
    Broadcast,
    Nowhere,
}

#[derive(Debug, Clone, Default)]
struct Peer {
    connected: bool,
    bonded: bool,
    mouse: Subscription,
    keyboard: Subscription,
}

impl Peer {
    fn subscription(&self, kind: ReportKind) -> Subscription {
        match kind {
            ReportKind::Mouse => self.mouse,
            ReportKind::Keyboard => self.keyboard,
        }
    }

    fn subscription_mut(&mut self, kind: ReportKind) -> &mut Subscription {
        match kind {
            ReportKind::Mouse => &mut self.mouse,
            ReportKind::Keyboard => &mut self.keyboard,
        }
    }

    fn hears(&self, kind: ReportKind) -> bool {
        self.connected && self.subscription(kind) != Subscription::None
    }

    fn lose_link(&mut self) {
        self.connected = false;
        let bonded = self.bonded;
        for kind in ReportKind::BOTH {
            let subscription = self.subscription_mut(kind);
            *subscription = match (*subscription, bonded) {
                (Subscription::None, _) | (_, false) => Subscription::None,
                (Subscription::Live | Subscription::Remembered, true) => Subscription::Remembered,
            };
        }
    }
}

#[derive(Debug, Default)]
pub struct Routes {
    peers: BTreeMap<String, Peer>,
    owners: BTreeMap<String, String>,
    input_seen: BTreeMap<String, bool>,
    bond_told: BTreeMap<String, bool>,
}

impl Routes {
    pub fn own(&mut self, address: &str, device: &str) {
        self.owners.retain(|_, owner| owner != device);
        self.owners.insert(address.to_owned(), device.to_owned());
    }

    pub fn disown(&mut self, device: &str) -> Option<String> {
        let address = self.address_of(device)?;
        self.owners.remove(&address);
        self.input_seen.remove(device);
        self.bond_told.remove(device);
        Some(address)
    }

    #[must_use]
    pub fn address_of(&self, device: &str) -> Option<String> {
        self.owners
            .iter()
            .find(|(_, owner)| *owner == device)
            .map(|(address, _)| address.clone())
    }

    #[must_use]
    pub fn owner_of(&self, address: &str) -> Option<&str> {
        self.owners.get(address).map(String::as_str)
    }

    #[must_use]
    pub fn owners(&self) -> &BTreeMap<String, String> {
        &self.owners
    }

    #[must_use]
    pub fn connected(&self, address: &str) -> bool {
        self.peers.get(address).is_some_and(|peer| peer.connected)
    }

    pub fn seen(&mut self, address: &str, connected: bool, bonded: bool) {
        let peer = self.peers.entry(address.to_owned()).or_default();
        peer.bonded = bonded;
        if connected {
            peer.connected = true;
        } else if peer.connected || !bonded {
            peer.lose_link();
        }
    }

    pub fn gone(&mut self, address: &str) {
        self.peers.remove(address);
    }

    pub fn subscribed(&mut self, address: &str, kind: ReportKind) {
        let peer = self.peers.entry(address.to_owned()).or_default();
        peer.connected = true;
        *peer.subscription_mut(kind) = Subscription::Live;
    }

    pub fn closed(&mut self, address: &str, kind: ReportKind) {
        let Some(peer) = self.peers.get_mut(address) else {
            return;
        };
        if peer.connected {
            *peer.subscription_mut(kind) = Subscription::None;
        }
    }

    pub fn bluez_restarted(&mut self) {
        self.peers.clear();
    }

    pub fn input_seen(&mut self, device: &str, seen: bool) {
        self.input_seen.insert(device.to_owned(), seen);
    }

    pub fn bond_told(&mut self, device: &str, bonded: bool) {
        self.bond_told.insert(device.to_owned(), bonded);
    }

    #[must_use]
    pub fn needs_pairing(&self, device: &str) -> bool {
        let bonded_here = self
            .address_of(device)
            .and_then(|address| self.peers.get(&address))
            .is_some_and(|peer| peer.bonded);
        !bonded_here || self.bond_told.get(device) == Some(&false)
    }

    #[must_use]
    pub fn subscription(&self, address: &str, kind: ReportKind) -> Subscription {
        self.peers
            .get(address)
            .map_or(Subscription::None, |peer| peer.subscription(kind))
    }

    #[must_use]
    pub fn delivery(&self, device: &str, kind: ReportKind) -> Delivery {
        let Some(address) = self.address_of(device) else {
            return Delivery::Nowhere;
        };
        let Some(peer) = self.peers.get(&address).filter(|peer| peer.connected) else {
            return Delivery::Nowhere;
        };
        match peer.subscription(kind) {
            Subscription::Live => Delivery::Socket(address),
            Subscription::Remembered if self.alone(&address, kind) => Delivery::Broadcast,
            Subscription::Remembered | Subscription::None => Delivery::Nowhere,
        }
    }

    fn alone(&self, address: &str, kind: ReportKind) -> bool {
        self.peers
            .iter()
            .all(|(other, peer)| other == address || !peer.hears(kind))
    }

    #[must_use]
    pub fn reachable(&self) -> BTreeSet<String> {
        self.owners
            .values()
            .filter(|device| self.input_seen.get(*device).copied().unwrap_or(false))
            .filter(|device| {
                ReportKind::BOTH
                    .into_iter()
                    .all(|kind| self.delivery(device, kind) != Delivery::Nowhere)
            })
            .cloned()
            .collect()
    }

    #[must_use]
    pub fn waiting_for_link(&self, linked: &BTreeSet<String>) -> bool {
        self.owners
            .iter()
            .any(|(address, device)| linked.contains(device) && !self.connected(address))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_claimed_bond_needs_no_pairing_unless_the_device_lost_it() {
        let mut routes = Routes::default();
        assert!(routes.needs_pairing("tab"));
        routes.own(TAB, "tab");
        assert!(routes.needs_pairing("tab"));
        routes.seen(TAB, false, true);
        assert!(!routes.needs_pairing("tab"));
        routes.bond_told("tab", true);
        assert!(!routes.needs_pairing("tab"));
        routes.bond_told("tab", false);
        assert!(routes.needs_pairing("tab"));
    }

    const TAB: &str = "AA:AA:AA:AA:AA:01";
    const PHONE: &str = "AA:AA:AA:AA:AA:02";

    fn routes_with_tab() -> Routes {
        let mut routes = Routes::default();
        routes.own(TAB, "tab");
        routes.input_seen("tab", true);
        routes.seen(TAB, true, true);
        routes
    }

    fn subscribe_both(routes: &mut Routes, address: &str) {
        for kind in ReportKind::BOTH {
            routes.subscribed(address, kind);
        }
    }

    #[test]
    fn a_subscribed_device_gets_its_own_socket() {
        let mut routes = routes_with_tab();
        assert!(routes.reachable().is_empty());
        subscribe_both(&mut routes, TAB);
        assert_eq!(
            routes.delivery("tab", ReportKind::Mouse),
            Delivery::Socket(TAB.into())
        );
        assert_eq!(routes.reachable(), BTreeSet::from(["tab".to_owned()]));
        assert_eq!(
            routes.delivery("phone", ReportKind::Mouse),
            Delivery::Nowhere
        );
    }

    #[test]
    fn losing_one_subscription_while_connected_is_unreachable() {
        let mut routes = routes_with_tab();
        subscribe_both(&mut routes, TAB);
        routes.closed(TAB, ReportKind::Keyboard);
        assert_eq!(
            routes.subscription(TAB, ReportKind::Keyboard),
            Subscription::None
        );
        assert!(routes.reachable().is_empty());
        assert_eq!(
            routes.delivery("tab", ReportKind::Mouse),
            Delivery::Socket(TAB.into())
        );
    }

    #[test]
    fn a_bonded_device_that_comes_back_is_reached_by_broadcast_only_while_alone() {
        let mut routes = routes_with_tab();
        subscribe_both(&mut routes, TAB);
        routes.seen(TAB, false, true);
        routes.closed(TAB, ReportKind::Mouse);
        assert_eq!(
            routes.subscription(TAB, ReportKind::Mouse),
            Subscription::Remembered
        );
        assert!(routes.reachable().is_empty());
        routes.seen(TAB, true, true);
        assert_eq!(
            routes.delivery("tab", ReportKind::Mouse),
            Delivery::Broadcast
        );
        assert_eq!(routes.reachable(), BTreeSet::from(["tab".to_owned()]));

        routes.own(PHONE, "phone");
        routes.input_seen("phone", true);
        routes.seen(PHONE, true, true);
        subscribe_both(&mut routes, PHONE);
        assert_eq!(routes.delivery("tab", ReportKind::Mouse), Delivery::Nowhere);
        assert_eq!(routes.reachable(), BTreeSet::from(["phone".to_owned()]));
    }

    #[test]
    fn an_unbonded_device_forgets_its_subscriptions_with_its_link() {
        let mut routes = routes_with_tab();
        routes.seen(TAB, true, false);
        subscribe_both(&mut routes, TAB);
        routes.seen(TAB, false, false);
        routes.seen(TAB, true, false);
        assert!(routes.reachable().is_empty());
    }

    #[test]
    fn the_device_must_have_seen_its_input_devices() {
        let mut routes = routes_with_tab();
        subscribe_both(&mut routes, TAB);
        routes.input_seen("tab", false);
        assert!(routes.reachable().is_empty());
        routes.input_seen("tab", true);
        assert_eq!(routes.reachable().len(), 1);
    }

    #[test]
    fn a_bluez_restart_forgets_every_subscription() {
        let mut routes = routes_with_tab();
        subscribe_both(&mut routes, TAB);
        routes.bluez_restarted();
        assert!(routes.reachable().is_empty());
        assert_eq!(routes.owner_of(TAB), Some("tab"));
    }

    #[test]
    fn a_device_owns_one_address_and_disowning_drops_it() {
        let mut routes = routes_with_tab();
        routes.own(PHONE, "tab");
        assert_eq!(routes.owner_of(TAB), None);
        assert_eq!(routes.address_of("tab").as_deref(), Some(PHONE));
        assert_eq!(routes.disown("tab").as_deref(), Some(PHONE));
        assert!(routes.owners().is_empty());
    }

    #[test]
    fn advertising_is_wanted_while_a_linked_owner_is_not_connected() {
        let mut routes = routes_with_tab();
        let linked = BTreeSet::from(["tab".to_owned()]);
        assert!(!routes.waiting_for_link(&linked));
        routes.seen(TAB, false, true);
        assert!(routes.waiting_for_link(&linked));
        assert!(!routes.waiting_for_link(&BTreeSet::new()));
    }
}
