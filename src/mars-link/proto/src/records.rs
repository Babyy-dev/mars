pub(crate) const MAX_RECORD_LEN: usize = u16::MAX as usize;
const LENGTH_PREFIX_LEN: usize = 2;

#[must_use]
pub fn frame_record(record: &[u8]) -> Vec<u8> {
    let length = u16::try_from(record.len()).expect("records are at most 65535 bytes");
    let mut framed = Vec::with_capacity(LENGTH_PREFIX_LEN + record.len());
    framed.extend_from_slice(&length.to_be_bytes());
    framed.extend_from_slice(record);
    framed
}

#[derive(Default)]
pub struct RecordReader {
    buffered: Vec<u8>,
    start: usize,
}

impl RecordReader {
    pub fn push(&mut self, bytes: &[u8]) {
        if self.start > 0 {
            self.buffered.drain(..self.start);
            self.start = 0;
        }
        self.buffered.extend_from_slice(bytes);
    }

    pub fn next_record(&mut self) -> Option<Vec<u8>> {
        let unread = &self.buffered[self.start..];
        let prefix = unread.get(..LENGTH_PREFIX_LEN)?;
        let length = usize::from(u16::from_be_bytes([prefix[0], prefix[1]]));
        let end = LENGTH_PREFIX_LEN + length;
        let record = unread.get(LENGTH_PREFIX_LEN..end)?.to_vec();
        self.start += end;
        Some(record)
    }
}
