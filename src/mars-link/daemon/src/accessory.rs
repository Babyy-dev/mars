use std::io;
use std::ops::RangeInclusive;
use std::pin::Pin;
use std::task::Context;
use std::task::Poll;
use std::time::Duration;

use mars_link_core::Carrier;
use mars_link_proto::PublicKey;
use nusb::DeviceInfo;
use nusb::Interface;
use nusb::descriptors::TransferType;
use nusb::io::EndpointRead;
use nusb::io::EndpointWrite;
use nusb::transfer::Bulk;
use nusb::transfer::ControlIn;
use nusb::transfer::ControlOut;
use nusb::transfer::ControlType;
use nusb::transfer::Direction;
use nusb::transfer::In;
use nusb::transfer::Out;
use nusb::transfer::Recipient;
use tokio::io::AsyncRead;
use tokio::io::AsyncWrite;
use tokio::io::ReadBuf;
use tokio::sync::oneshot;

const ACCESSORY_VENDOR: u16 = 0x18d1;
const ACCESSORY_PRODUCTS: RangeInclusive<u16> = 0x2d00..=0x2d05;
const MTP_INTERFACE: (u8, u8, u8) = (0x06, 0x01, 0x01);
const ADB_INTERFACE: (u8, u8, u8) = (0xff, 0x42, 0x01);
const GET_PROTOCOL: u8 = 51;
const SEND_STRING: u8 = 52;
const START: u8 = 53;
const MANUFACTURER: &str = "mars";
const MODEL: &str = "link";
const DESCRIPTION: &str = "mars-link";
const VERSION: &str = "1";
const CONTROL_TIMEOUT: Duration = Duration::from_secs(1);
const ACCESSORY_INTERFACE: u8 = 0;
const TRANSFER_SIZE: usize = 16 * 1024;
const TRANSFERS_IN_FLIGHT: usize = 4;

pub(crate) fn is_accessory(info: &DeviceInfo) -> bool {
    info.vendor_id() == ACCESSORY_VENDOR && ACCESSORY_PRODUCTS.contains(&info.product_id())
}

pub(crate) fn may_be_android(info: &DeviceInfo) -> bool {
    info.interfaces().any(|interface| {
        let kind = (
            interface.class(),
            interface.subclass(),
            interface.protocol(),
        );
        kind == MTP_INTERFACE || kind == ADB_INTERFACE
    })
}

pub(crate) async fn switch(info: &DeviceInfo, laptop: PublicKey) -> io::Result<()> {
    let device = info.open().await?;
    let version = device
        .control_in(
            ControlIn {
                control_type: ControlType::Vendor,
                recipient: Recipient::Device,
                request: GET_PROTOCOL,
                value: 0,
                index: 0,
                length: 2,
            },
            CONTROL_TIMEOUT,
        )
        .await?;
    if version.iter().all(|&byte| byte == 0) {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "no accessory mode",
        ));
    }
    let serial = laptop.to_string();
    let strings = [MANUFACTURER, MODEL, DESCRIPTION, VERSION, "", &serial];
    for (index, text) in (0..).zip(strings) {
        let mut data = text.as_bytes().to_vec();
        data.push(0);
        device
            .control_out(vendor_out(SEND_STRING, index, &data), CONTROL_TIMEOUT)
            .await?;
    }
    device
        .control_out(vendor_out(START, 0, &[]), CONTROL_TIMEOUT)
        .await?;
    Ok(())
}

fn vendor_out(request: u8, index: u16, data: &[u8]) -> ControlOut<'_> {
    ControlOut {
        control_type: ControlType::Vendor,
        recipient: Recipient::Device,
        request,
        value: 0,
        index,
        data,
    }
}

pub(crate) struct Opened {
    pub(crate) carrier: Carrier,
    pub(crate) released: oneshot::Receiver<()>,
    pub(crate) device: nusb::Device,
}

pub(crate) async fn open(info: &DeviceInfo) -> io::Result<Opened> {
    let device = info.open().await?;
    let interface = device.claim_interface(ACCESSORY_INTERFACE).await?;
    let (incoming, outgoing) = bulk_endpoints(&interface).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "the accessory has no bulk endpoints",
        )
    })?;
    let reader = interface
        .endpoint::<Bulk, In>(incoming)?
        .reader(TRANSFER_SIZE)
        .with_num_transfers(TRANSFERS_IN_FLIGHT);
    let writer = interface
        .endpoint::<Bulk, Out>(outgoing)?
        .writer(TRANSFER_SIZE)
        .with_num_transfers(TRANSFERS_IN_FLIGHT);
    let (released, on_released) = oneshot::channel();
    let stream = AccessoryStream {
        reader,
        writer,
        ended: true,
        released: Some(released),
    };
    Ok(Opened {
        carrier: Box::new(stream),
        released: on_released,
        device,
    })
}

fn bulk_endpoints(interface: &Interface) -> Option<(u8, u8)> {
    let (mut incoming, mut outgoing) = (None, None);
    let descriptor = interface.descriptor()?;
    for endpoint in descriptor
        .endpoints()
        .filter(|endpoint| endpoint.transfer_type() == TransferType::Bulk)
    {
        match endpoint.direction() {
            Direction::In => incoming = incoming.or(Some(endpoint.address())),
            Direction::Out => outgoing = outgoing.or(Some(endpoint.address())),
        }
    }
    Some((incoming?, outgoing?))
}

struct AccessoryStream {
    reader: EndpointRead<Bulk>,
    writer: EndpointWrite<Bulk>,
    ended: bool,
    released: Option<oneshot::Sender<()>>,
}

impl Drop for AccessoryStream {
    fn drop(&mut self) {
        if let Some(released) = self.released.take() {
            released.send(()).ok();
        }
    }
}

impl AsyncRead for AccessoryStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.reader).poll_read(context, buffer)
    }
}

impl AsyncWrite for AccessoryStream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let written = Pin::new(&mut self.writer).poll_write(context, bytes);
        if matches!(written, Poll::Ready(Ok(length)) if length > 0) {
            self.ended = false;
        }
        written
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        if !self.ended {
            self.writer.submit_end();
            self.ended = true;
        }
        Pin::new(&mut self.writer).poll_flush(context)
    }

    fn poll_shutdown(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.poll_flush(context)
    }
}
