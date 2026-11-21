use std::collections::HashMap;
use std::io;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;
use std::time::Duration;
use std::time::Instant;

use mars_link_core::lock;
use mars_link_pointer::accessory_hid;
use mars_link_pointer::accessory_hid::AccessoryHid;
use mars_link_pointer::pilot::HidSink;
use mars_link_pointer::report::Report;

use crate::universal::driver::Sink;

pub(crate) const SLOW_SEND: Duration = Duration::from_millis(100);

pub(crate) trait HidPort: Send + Sync {
    fn send(&self, report: &Report) -> io::Result<()>;
    fn keyboard(&self, present: bool) -> io::Result<()>;
}

impl HidPort for nusb::Device {
    fn send(&self, report: &Report) -> io::Result<()> {
        accessory_hid::send_blocking(self, report)
    }

    fn keyboard(&self, present: bool) -> io::Result<()> {
        if present {
            accessory_hid::register_blocking(self, AccessoryHid::Keyboard)
        } else {
            accessory_hid::unregister_blocking(self, AccessoryHid::Keyboard)
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct HidPorts(Arc<Mutex<HashMap<String, Arc<dyn HidPort>>>>);

impl HidPorts {
    fn ports(&self) -> MutexGuard<'_, HashMap<String, Arc<dyn HidPort>>> {
        lock(&self.0)
    }

    pub(crate) fn add(&self, device: &str, port: Arc<dyn HidPort>) {
        self.ports().insert(device.to_owned(), port);
    }

    pub(crate) fn remove(&self, device: &str) {
        self.ports().remove(device);
    }

    pub(crate) fn add_unless_present(&self, device: &str, port: Arc<dyn HidPort>) -> bool {
        let mut ports = self.ports();
        if ports.contains_key(device) {
            return false;
        }
        ports.insert(device.to_owned(), port);
        true
    }

    pub(crate) fn remove_if_same(&self, device: &str, port: &Arc<dyn HidPort>) -> bool {
        let mut ports = self.ports();
        let same = ports
            .get(device)
            .is_some_and(|present| Arc::ptr_eq(present, port));
        if same {
            ports.remove(device);
        }
        same
    }

    fn get(&self, device: &str) -> Option<Arc<dyn HidPort>> {
        self.ports().get(device).cloned()
    }
}

pub(crate) struct HidSinks {
    ports: HidPorts,
}

impl HidSinks {
    pub(crate) fn new(ports: HidPorts) -> Self {
        HidSinks { ports }
    }
}

impl HidSink for HidSinks {
    fn send(&mut self, device: &str, report: Report) -> bool {
        let Some(port) = self.ports.get(device) else {
            return false;
        };
        let started = Instant::now();
        let sent = port
            .send(&report)
            .inspect_err(|error| log::info!("a report to {device} failed: {error}"))
            .is_ok();
        let took = started.elapsed();
        if sent && took > SLOW_SEND {
            log::info!("a report to {device} took {} ms", took.as_millis());
            return false;
        }
        sent
    }
}

impl Sink for HidSinks {
    fn keyboard(&mut self, device: &str, present: bool) {
        let Some(port) = self.ports.get(device) else {
            return;
        };
        if let Err(error) = port.keyboard(present) {
            log::info!("the keyboard on {device} (present {present}) failed: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use mars_link_pointer::report::MouseReport;

    use super::*;

    #[derive(Default)]
    struct FakePort {
        heard: Mutex<Vec<String>>,
        broken: bool,
        slow: Option<Duration>,
    }

    impl HidPort for FakePort {
        fn send(&self, _report: &Report) -> io::Result<()> {
            if let Some(slow) = self.slow {
                std::thread::sleep(slow);
            }
            if self.broken {
                return Err(io::Error::from(io::ErrorKind::NotConnected));
            }
            lock(&self.heard).push("report".into());
            Ok(())
        }

        fn keyboard(&self, present: bool) -> io::Result<()> {
            lock(&self.heard).push(format!("keyboard {present}"));
            Ok(())
        }
    }

    #[test]
    fn reports_reach_only_a_device_with_a_port() {
        let ports = HidPorts::default();
        let mut sinks = HidSinks::new(ports.clone());
        let report = Report::Mouse(MouseReport::default());
        assert!(!sinks.send("tab", report));
        let port = Arc::new(FakePort::default());
        ports.add("tab", Arc::clone(&port) as Arc<dyn HidPort>);
        assert!(sinks.send("tab", report));
        sinks.keyboard("tab", true);
        ports.remove("tab");
        assert!(!sinks.send("tab", report));
        assert_eq!(*lock(&port.heard), vec!["report", "keyboard true"]);
    }

    #[test]
    fn a_failing_port_fails_the_send() {
        let ports = HidPorts::default();
        ports.add(
            "tab",
            Arc::new(FakePort {
                broken: true,
                ..FakePort::default()
            }),
        );
        let mut sinks = HidSinks::new(ports);
        assert!(!sinks.send("tab", Report::Mouse(MouseReport::default())));
    }

    #[test]
    fn a_send_slower_than_its_limit_fails() {
        let ports = HidPorts::default();
        ports.add(
            "tab",
            Arc::new(FakePort {
                slow: Some(SLOW_SEND * 2),
                ..FakePort::default()
            }),
        );
        let mut sinks = HidSinks::new(ports);
        assert!(!sinks.send("tab", Report::Mouse(MouseReport::default())));
    }
}
