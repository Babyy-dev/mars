use std::future::Future;
use std::io;
use std::time::Duration;

use nusb::MaybeFuture;
use nusb::transfer::ControlOut;
use nusb::transfer::ControlType;
use nusb::transfer::Recipient;

use crate::report::Report;
use crate::report::keyboard_descriptor;
use crate::report::mouse_descriptor;

pub const REGISTER_HID: u8 = 54;
pub const UNREGISTER_HID: u8 = 55;
pub const SET_HID_REPORT_DESCRIPTOR: u8 = 56;
pub const SEND_HID_EVENT: u8 = 57;
pub const DESCRIPTOR_CHUNK: usize = 64;
const CONTROL_TIMEOUT: Duration = Duration::from_secs(1);

pub trait VendorControl {
    fn vendor_out(
        &self,
        request: u8,
        value: u16,
        index: u16,
        data: &[u8],
    ) -> impl Future<Output = io::Result<()>>;
}

impl VendorControl for nusb::Device {
    async fn vendor_out(&self, request: u8, value: u16, index: u16, data: &[u8]) -> io::Result<()> {
        let request = ControlOut {
            control_type: ControlType::Vendor,
            recipient: Recipient::Device,
            request,
            value,
            index,
            data,
        };
        self.control_out(request, CONTROL_TIMEOUT).await?;
        Ok(())
    }
}

pub trait BlockingControl {
    fn vendor_out_blocking(
        &self,
        request: u8,
        value: u16,
        index: u16,
        data: &[u8],
    ) -> io::Result<()>;
}

impl BlockingControl for nusb::Device {
    fn vendor_out_blocking(
        &self,
        request: u8,
        value: u16,
        index: u16,
        data: &[u8],
    ) -> io::Result<()> {
        let request = ControlOut {
            control_type: ControlType::Vendor,
            recipient: Recipient::Device,
            request,
            value,
            index,
            data,
        };
        self.control_out(request, CONTROL_TIMEOUT).wait()?;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessoryHid {
    Mouse,
    Keyboard,
}

impl AccessoryHid {
    #[must_use]
    pub fn id(self) -> u16 {
        match self {
            AccessoryHid::Mouse => 1,
            AccessoryHid::Keyboard => 2,
        }
    }

    #[must_use]
    pub fn descriptor(self) -> Vec<u8> {
        match self {
            AccessoryHid::Mouse => mouse_descriptor(),
            AccessoryHid::Keyboard => keyboard_descriptor(),
        }
    }

    #[must_use]
    pub fn carrying(report: &Report) -> AccessoryHid {
        match report {
            Report::Mouse(_) => AccessoryHid::Mouse,
            Report::Keyboard(_) => AccessoryHid::Keyboard,
        }
    }
}

fn length(bytes: usize) -> io::Result<u16> {
    u16::try_from(bytes).map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "too long"))
}

type Request = (u8, u16, u16, Vec<u8>);

fn registration(hid: AccessoryHid) -> io::Result<Vec<Request>> {
    let descriptor = hid.descriptor();
    let mut requests = vec![(
        REGISTER_HID,
        hid.id(),
        length(descriptor.len())?,
        Vec::new(),
    )];
    for (offset, chunk) in (0..)
        .step_by(DESCRIPTOR_CHUNK)
        .zip(descriptor.chunks(DESCRIPTOR_CHUNK))
    {
        requests.push((
            SET_HID_REPORT_DESCRIPTOR,
            hid.id(),
            length(offset)?,
            chunk.to_vec(),
        ));
    }
    Ok(requests)
}

fn refused(request: u8, index: u16, error: &io::Error) -> io::Error {
    let step = if request == REGISTER_HID {
        format!("REGISTER_HID ({REGISTER_HID})")
    } else {
        format!("SET_HID_REPORT_DESC ({SET_HID_REPORT_DESCRIPTOR}) at byte {index}")
    };
    io::Error::new(error.kind(), format!("{step}: {error}"))
}

pub async fn register(control: &impl VendorControl, hid: AccessoryHid) -> io::Result<()> {
    for (request, value, index, data) in registration(hid)? {
        control
            .vendor_out(request, value, index, &data)
            .await
            .map_err(|error| refused(request, index, &error))?;
    }
    Ok(())
}

pub fn register_blocking(control: &impl BlockingControl, hid: AccessoryHid) -> io::Result<()> {
    for (request, value, index, data) in registration(hid)? {
        control
            .vendor_out_blocking(request, value, index, &data)
            .map_err(|error| refused(request, index, &error))?;
    }
    Ok(())
}

pub fn unregister_blocking(control: &impl BlockingControl, hid: AccessoryHid) -> io::Result<()> {
    control.vendor_out_blocking(UNREGISTER_HID, hid.id(), 0, &[])
}

pub fn send_blocking(control: &impl BlockingControl, report: &Report) -> io::Result<()> {
    let hid = AccessoryHid::carrying(report);
    control.vendor_out_blocking(SEND_HID_EVENT, hid.id(), 0, &report.bytes())
}

pub async fn unregister(control: &impl VendorControl, hid: AccessoryHid) -> io::Result<()> {
    control.vendor_out(UNREGISTER_HID, hid.id(), 0, &[]).await
}

pub async fn send(control: &impl VendorControl, report: &Report) -> io::Result<()> {
    let hid = AccessoryHid::carrying(report);
    control
        .vendor_out(SEND_HID_EVENT, hid.id(), 0, &report.bytes())
        .await
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::PoisonError;

    use super::*;
    use crate::report::KeyboardReport;
    use crate::report::MouseReport;

    #[derive(Default)]
    struct FakeDevice {
        heard: Mutex<Vec<Request>>,
        refuse: Option<u8>,
    }

    impl FakeDevice {
        fn heard(&self) -> Vec<Request> {
            self.heard
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        }
    }

    impl VendorControl for FakeDevice {
        async fn vendor_out(
            &self,
            request: u8,
            value: u16,
            index: u16,
            data: &[u8],
        ) -> io::Result<()> {
            if self.refuse == Some(request) {
                return Err(io::Error::from(io::ErrorKind::BrokenPipe));
            }
            self.heard
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((request, value, index, data.to_vec()));
            Ok(())
        }
    }

    #[tokio::test]
    async fn registering_sends_the_length_then_the_descriptor_in_chunks() {
        let device = FakeDevice::default();
        register(&device, AccessoryHid::Mouse)
            .await
            .expect("registers");
        let heard = device.heard();
        let descriptor = mouse_descriptor();
        assert_eq!(
            heard[0],
            (
                REGISTER_HID,
                1,
                length(descriptor.len()).expect("short"),
                vec![]
            )
        );
        let chunks: Vec<&Request> = heard[1..].iter().collect();
        assert_eq!(chunks.len(), descriptor.len().div_ceil(DESCRIPTOR_CHUNK));
        assert_eq!(chunks[1].2, 64);
        let joined: Vec<u8> = chunks.iter().flat_map(|chunk| chunk.3.clone()).collect();
        assert_eq!(joined, descriptor);
        assert!(
            chunks
                .iter()
                .all(|chunk| chunk.0 == SET_HID_REPORT_DESCRIPTOR && chunk.1 == 1)
        );
    }

    #[tokio::test]
    async fn events_go_to_the_hid_that_carries_them() {
        let device = FakeDevice::default();
        let key = Report::Keyboard(KeyboardReport {
            modifiers: 0,
            keys: [0x04, 0, 0, 0, 0, 0],
        });
        let moved = Report::Mouse(MouseReport {
            dx: 3,
            ..MouseReport::default()
        });
        send(&device, &key).await.expect("sent");
        send(&device, &moved).await.expect("sent");
        unregister(&device, AccessoryHid::Keyboard)
            .await
            .expect("unregistered");
        let heard = device.heard();
        assert_eq!(heard[0], (SEND_HID_EVENT, 2, 0, key.bytes()));
        assert_eq!(heard[1], (SEND_HID_EVENT, 1, 0, moved.bytes()));
        assert_eq!(heard[2], (UNREGISTER_HID, 2, 0, vec![]));
    }

    impl BlockingControl for FakeDevice {
        fn vendor_out_blocking(
            &self,
            request: u8,
            value: u16,
            index: u16,
            data: &[u8],
        ) -> io::Result<()> {
            if self.refuse == Some(request) {
                return Err(io::Error::from(io::ErrorKind::BrokenPipe));
            }
            self.heard
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((request, value, index, data.to_vec()));
            Ok(())
        }
    }

    #[tokio::test]
    async fn blocking_requests_match_the_async_ones() {
        let waited = FakeDevice::default();
        let awaited = FakeDevice::default();
        let moved = Report::Mouse(MouseReport {
            dy: -2,
            ..MouseReport::default()
        });
        register_blocking(&waited, AccessoryHid::Keyboard).expect("registers");
        send_blocking(&waited, &moved).expect("sent");
        unregister_blocking(&waited, AccessoryHid::Keyboard).expect("unregistered");
        register(&awaited, AccessoryHid::Keyboard)
            .await
            .expect("registers");
        send(&awaited, &moved).await.expect("sent");
        unregister(&awaited, AccessoryHid::Keyboard)
            .await
            .expect("unregistered");
        assert_eq!(waited.heard(), awaited.heard());
    }

    #[tokio::test]
    async fn a_refused_descriptor_fails_the_registration() {
        let device = FakeDevice {
            refuse: Some(SET_HID_REPORT_DESCRIPTOR),
            ..FakeDevice::default()
        };
        assert!(register(&device, AccessoryHid::Keyboard).await.is_err());
    }

    #[tokio::test]
    async fn a_refusal_names_the_request_that_was_refused() {
        let first = FakeDevice {
            refuse: Some(REGISTER_HID),
            ..FakeDevice::default()
        };
        let error = register(&first, AccessoryHid::Mouse)
            .await
            .expect_err("refused");
        assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
        assert!(error.to_string().starts_with("REGISTER_HID (54): "));
        let chunk = FakeDevice {
            refuse: Some(SET_HID_REPORT_DESCRIPTOR),
            ..FakeDevice::default()
        };
        let error = register_blocking(&chunk, AccessoryHid::Mouse).expect_err("refused");
        assert!(
            error
                .to_string()
                .starts_with("SET_HID_REPORT_DESC (56) at byte 0: ")
        );
    }
}
