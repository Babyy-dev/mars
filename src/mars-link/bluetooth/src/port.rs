use std::sync::Arc;

use mars_link_pointer::pilot::HidSink;
use mars_link_pointer::report::Report;
use rustix::net::SendFlags;
use serde_json::json;

use crate::HERE;
use crate::gatt::ReportKind;
use crate::routes::Delivery;
use crate::shared::Shared;

#[derive(Clone)]
pub struct Port {
    shared: Arc<Shared>,
}

impl Port {
    pub(crate) fn new(shared: Arc<Shared>) -> Port {
        Port { shared }
    }

    #[must_use]
    pub fn reachable(&self, device: &str) -> bool {
        self.shared.hub().routes.reachable().contains(device)
    }

    #[must_use]
    pub fn send(&self, device: &str, report: &Report) -> bool {
        let kind = ReportKind::of(report);
        let bytes = report.bytes();
        let hub = self.shared.hub();
        match hub.routes.delivery(device, kind) {
            Delivery::Socket(address) => {
                let Some(socket) = hub.sockets.get(&(address, kind)) else {
                    return false;
                };
                let flags = SendFlags::DONTWAIT | SendFlags::NOSIGNAL;
                match rustix::net::send(socket.as_ref(), &bytes, flags) {
                    Ok(sent) => sent == bytes.len(),
                    Err(error) => {
                        log::info!("a Bluetooth report to {device} failed: {error}");
                        false
                    }
                }
            }
            Delivery::Broadcast => self.shared.broadcasts.try_send((kind, bytes)).is_ok(),
            Delivery::Nowhere => false,
        }
    }

    pub fn here(&self, device: &str, here: bool) {
        self.shared.send(device, HERE, json!({ "here": here }));
    }
}

impl HidSink for Port {
    fn send(&mut self, device: &str, report: Report) -> bool {
        Port::send(self, device, &report)
    }
}
