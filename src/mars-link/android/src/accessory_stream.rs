use std::fs::File;
use std::io;
use std::os::fd::OwnedFd;
use std::pin::Pin;
use std::task::Context;
use std::task::Poll;
use std::task::ready;

use mars_link_core::Carrier;
use tokio::io::AsyncRead;
use tokio::io::AsyncWrite;
use tokio::io::ReadBuf;

const MOST_EMPTY_READS: u32 = 64;

pub(crate) struct AccessoryStream {
    reader: tokio::fs::File,
    writer: tokio::fs::File,
    empty_reads: u32,
}

impl AccessoryStream {
    pub(crate) fn carrier(accessory: OwnedFd) -> io::Result<Carrier> {
        let writer = accessory.try_clone()?;
        Ok(Box::new(Self {
            reader: tokio::fs::File::from_std(File::from(accessory)),
            writer: tokio::fs::File::from_std(File::from(writer)),
            empty_reads: 0,
        }))
    }
}

impl AsyncRead for AccessoryStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        loop {
            let before = buffer.filled().len();
            ready!(Pin::new(&mut self.reader).poll_read(context, buffer))?;
            if buffer.filled().len() > before || buffer.remaining() == 0 {
                self.empty_reads = 0;
                return Poll::Ready(Ok(()));
            }
            self.empty_reads += 1;
            if self.empty_reads >= MOST_EMPTY_READS {
                return Poll::Ready(Ok(()));
            }
        }
    }
}

impl AsyncWrite for AccessoryStream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.writer).poll_write(context, bytes)
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.writer).poll_flush(context)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.writer).poll_shutdown(context)
    }
}
