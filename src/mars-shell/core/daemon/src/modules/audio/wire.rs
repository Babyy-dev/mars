use std::io;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};

use super::pod::{self, Arg, Pod};

const MESSAGE_HEADER_SIZE: usize = 16;
const READ_CHUNK: usize = 64 * 1024;
const SIZE_MASK: u32 = 0x00ff_ffff;

pub(super) struct Message {
    pub target: u32,
    pub opcode: u32,
    pub fields: Vec<Pod>,
}

impl Message {
    pub(super) fn int(&self, index: usize) -> Option<i32> {
        self.fields.get(index).and_then(Pod::int)
    }

    pub(super) fn global_id(&self, index: usize) -> Option<u32> {
        self.int(index).and_then(|id| u32::try_from(id).ok())
    }

    pub(super) fn change_mask(&self, index: usize) -> u64 {
        match self.fields.get(index) {
            Some(Pod::Long(mask)) => mask.cast_unsigned(),
            _ => 0,
        }
    }
}

pub(super) struct Wire {
    socket_read: OwnedReadHalf,
    socket_write: OwnedWriteHalf,
    received: Vec<u8>,
    unsent: Vec<u8>,
    message_seq: u32,
}

impl Wire {
    pub(super) fn new(socket: UnixStream) -> Wire {
        let (socket_read, socket_write) = socket.into_split();
        Wire {
            socket_read,
            socket_write,
            received: Vec::new(),
            unsent: Vec::new(),
            message_seq: 0,
        }
    }

    pub(super) fn send(&mut self, target: u32, opcode: u32, args: &[Arg<'_>]) {
        let body = pod::encode(args);
        let size = u32::try_from(body.len()).expect("a request is far below 16 MiB");
        self.unsent.extend(target.to_le_bytes());
        self.unsent.extend(((opcode << 24) | size).to_le_bytes());
        self.unsent.extend(self.message_seq.to_le_bytes());
        self.unsent.extend(0u32.to_le_bytes());
        self.unsent.extend(body);
        self.message_seq = self.message_seq.wrapping_add(1);
    }

    pub(super) async fn flush_and_receive(&mut self) -> io::Result<()> {
        while !self.unsent.is_empty() {
            let written = self.socket_write.write(&self.unsent).await?;
            self.unsent.drain(..written);
        }
        self.received.reserve(READ_CHUNK);
        if self.socket_read.read_buf(&mut self.received).await? == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "PipeWire closed the connection",
            ));
        }
        Ok(())
    }

    pub(super) fn take_message(&mut self) -> Option<Message> {
        if self.received.len() < MESSAGE_HEADER_SIZE {
            return None;
        }
        let target = u32::from_le_bytes(self.received[0..4].try_into().ok()?);
        let opcode_and_size = u32::from_le_bytes(self.received[4..8].try_into().ok()?);
        let opcode = opcode_and_size >> 24;
        let size = usize::try_from(opcode_and_size & SIZE_MASK).ok()?;
        let end = MESSAGE_HEADER_SIZE + size;
        if self.received.len() < end {
            return None;
        }
        let first_pod = pod::decode_sequence(&self.received[MESSAGE_HEADER_SIZE..end])
            .into_iter()
            .next();
        let fields = match first_pod {
            Some(Pod::Struct(fields)) => fields,
            _ => Vec::new(),
        };
        self.received.drain(..end);
        Some(Message {
            target,
            opcode,
            fields,
        })
    }
}
