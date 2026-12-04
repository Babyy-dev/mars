use std::net::IpAddr;
use std::net::Ipv4Addr;
use std::time::SystemTime;

use mars_link_proto::PublicKey;
use serde::Deserialize;
use serde::Serialize;

use super::Hub;
use super::direct_group::CoreMessage;
use crate::link_task::Link;
use crate::networks::interface_of;
use crate::place::current_place;
use crate::subnets::Subnet;

#[derive(Serialize, Deserialize)]
pub(super) struct NetworksTold {
    subnets: Vec<String>,
}

impl Hub {
    pub(super) fn place(&self) -> Option<String> {
        current_place(self.given_place.as_deref(), &self.networks)
    }

    pub(super) fn own_subnets(&self) -> Vec<Subnet> {
        self.networks.iter().filter_map(Subnet::of).collect()
    }

    pub(super) fn is_elsewhere(&self, address: IpAddr) -> bool {
        match address {
            IpAddr::V4(address) => !self
                .networks
                .iter()
                .any(|network| network.contains(address)),
            IpAddr::V6(_) => false,
        }
    }

    pub(super) fn tell_networks(&self, link: &Link) {
        link.send_if_open(self.networks_message());
    }

    pub(super) fn tell_networks_to_everyone(&self) {
        let message = self.networks_message();
        for link in self.links.values() {
            link.send_if_open(message.clone());
        }
    }

    fn networks_message(&self) -> Vec<u8> {
        let subnets = self
            .networks
            .iter()
            .filter(|network| !self.is_direct_group_address(network.address))
            .filter_map(Subnet::of)
            .filter(|subnet| subnet.worth_reaching())
            .map(|subnet| subnet.to_string())
            .collect();
        CoreMessage::Networks(NetworksTold { subnets }).to_bytes()
    }

    fn is_direct_group_address(&self, address: Ipv4Addr) -> bool {
        self.direct_group_interface.is_some()
            && interface_of(IpAddr::V4(address)) == self.direct_group_interface
    }

    pub(super) fn learn_networks(&mut self, peer: PublicKey, told: &NetworksTold) {
        let Some(place) = self.place() else {
            log::debug!("{peer} told its networks, but this network can't be told apart");
            return;
        };
        let told: Vec<Subnet> = told
            .subnets
            .iter()
            .filter_map(|text| text.parse().ok())
            .collect();
        let now = SystemTime::now();
        let own = self.own_subnets();
        let learned = self.known_subnets.learn(&place, &told, &own, now);
        let forgot = self.known_subnets.forget_untold(now);
        if learned {
            log::info!("{peer} is on {told:?}; kept for {place}");
            self.announcing.restart();
        }
        if learned || forgot {
            self.save_known_subnets();
        }
    }

    pub(super) fn subnets_to_reach(&mut self) -> Vec<Subnet> {
        if self.known_subnets.forget_untold(SystemTime::now()) {
            self.save_known_subnets();
        }
        let Some(place) = self.place() else {
            return Vec::new();
        };
        self.known_subnets.to_reach(&place, &self.own_subnets())
    }

    fn save_known_subnets(&self) {
        if let Err(error) = self.store.save_known_subnets(&self.known_subnets) {
            log::error!("couldn't save the networks devices were seen on: {error}");
        }
    }
}
