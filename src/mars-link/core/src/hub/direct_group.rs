use mars_link_proto::PublicKey;
use serde::Deserialize;
use serde::Serialize;
use tokio::sync::OwnedSemaphorePermit;

use super::Hub;
use super::Notice;
use super::reach::NetworksTold;
use crate::link_task::Link;
use crate::store::Group;

const CORE_MESSAGE: u8 = 1;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum CoreMessage {
    DirectGroup(Group),
    Networks(NetworksTold),
}

impl CoreMessage {
    pub(super) fn to_bytes(&self) -> Vec<u8> {
        let mut message = vec![CORE_MESSAGE];
        serde_json::to_writer(&mut message, self).expect("a core message always serializes");
        message
    }
}

impl Hub {
    pub(super) fn on_message(
        &mut self,
        peer: PublicKey,
        message: Vec<u8>,
        room: OwnedSemaphorePermit,
    ) {
        match message.split_first() {
            Some((&CORE_MESSAGE, body)) => self.on_core_message(peer, body),
            _ => self.notices.send_message(peer, message, room),
        }
    }

    pub(super) fn tell_direct_group(&self, link: &Link) {
        if let Some(group) = &self.direct_group {
            let told = CoreMessage::DirectGroup(Group::from(group.clone()));
            link.send_if_open(told.to_bytes());
        }
    }

    fn on_core_message(&mut self, peer: PublicKey, body: &[u8]) {
        match serde_json::from_slice::<CoreMessage>(body) {
            Ok(CoreMessage::DirectGroup(group)) => self.learn_direct_group(peer, group),
            Ok(CoreMessage::Networks(told)) => self.learn_networks(peer, &told),
            Err(error) => log::debug!("{peer} sent a core message this side doesn't know: {error}"),
        }
    }

    fn learn_direct_group(&mut self, peer: PublicKey, group: Group) {
        if self.direct_group.is_some() {
            return;
        }
        let Some(pair) = self.pairs.iter_mut().find(|pair| pair.key == peer) else {
            return;
        };
        if pair.direct_group.as_ref() == Some(&group) {
            return;
        }
        pair.direct_group = Some(group);
        self.save_pairs();
        self.notify(Notice::DevicesChanged);
    }
}
