use std::mem;
use std::sync::Arc;

use snow::StatelessTransportState;

use crate::records::MAX_RECORD_LEN;
use crate::records::frame_record;

const TAG_LEN: usize = 16;
const MAX_PLAINTEXT_LEN: usize = MAX_RECORD_LEN - TAG_LEN;
const MAX_CHUNK_LEN: usize = MAX_PLAINTEXT_LEN - 1;
const MORE_FOLLOWS: u8 = 0;
const LAST_CHUNK: u8 = 1;

#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    #[error("a record that this session did not seal")]
    Forged,
    #[error("a record with no chunk marker")]
    Malformed,
}

pub struct Session {
    pub sealer: Sealer,
    pub opener: Opener,
}

impl Session {
    pub(crate) fn new(transport: StatelessTransportState) -> Self {
        let transport = Arc::new(transport);
        Self {
            sealer: Sealer {
                transport: Arc::clone(&transport),
                next_nonce: 0,
            },
            opener: Opener {
                transport,
                next_nonce: 0,
                partial: Vec::new(),
            },
        }
    }
}

pub struct Sealer {
    transport: Arc<StatelessTransportState>,
    next_nonce: u64,
}

impl Sealer {
    #[must_use]
    pub fn seal(&mut self, message: &[u8]) -> Vec<u8> {
        let mut framed = Vec::with_capacity(message.len() + TAG_LEN + 3);
        let mut rest = message;
        loop {
            let (chunk, after) = rest.split_at(rest.len().min(MAX_CHUNK_LEN));
            let marker = if after.is_empty() {
                LAST_CHUNK
            } else {
                MORE_FOLLOWS
            };
            framed.extend(frame_record(&self.seal_chunk(marker, chunk)));
            if after.is_empty() {
                return framed;
            }
            rest = after;
        }
    }

    fn seal_chunk(&mut self, marker: u8, chunk: &[u8]) -> Vec<u8> {
        let mut plaintext = Vec::with_capacity(chunk.len() + 1);
        plaintext.push(marker);
        plaintext.extend_from_slice(chunk);
        let mut record = vec![0; plaintext.len() + TAG_LEN];
        self.transport
            .write_message(self.next_nonce, &plaintext, &mut record)
            .expect("a chunk plus its marker and tag fits in one record");
        self.next_nonce += 1;
        record
    }
}

pub struct Opener {
    transport: Arc<StatelessTransportState>,
    next_nonce: u64,
    partial: Vec<u8>,
}

impl Opener {
    pub fn open(&mut self, record: &[u8]) -> Result<Option<Vec<u8>>, SessionError> {
        let mut plaintext = vec![0; record.len()];
        let length = self
            .transport
            .read_message(self.next_nonce, record, &mut plaintext)
            .map_err(|_| SessionError::Forged)?;
        self.next_nonce += 1;
        let Some((&marker, chunk)) = plaintext[..length].split_first() else {
            return Err(SessionError::Malformed);
        };
        self.partial.extend_from_slice(chunk);
        match marker {
            LAST_CHUNK => Ok(Some(mem::take(&mut self.partial))),
            MORE_FOLLOWS => Ok(None),
            _ => Err(SessionError::Malformed),
        }
    }
}
