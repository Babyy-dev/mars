use std::io;
use std::time::Duration;

use mars_link_proto::RecordReader;
use mars_link_proto::frame_record;
use tokio::io::AsyncRead;
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWrite;
use tokio::io::AsyncWriteExt;
use tokio::time;

pub(crate) const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
pub(crate) const READ_CHUNK_LEN: usize = 16_384;

pub(crate) async fn read_record<R: AsyncRead + Unpin>(
    reader: &mut R,
    records: &mut RecordReader,
) -> io::Result<Vec<u8>> {
    let mut buffer = vec![0; READ_CHUNK_LEN];
    loop {
        if let Some(record) = records.next_record() {
            return Ok(record);
        }
        let read = reader.read(&mut buffer).await?;
        if read == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        records.push(&buffer[..read]);
    }
}

pub(crate) async fn read_record_in_time<R: AsyncRead + Unpin>(
    reader: &mut R,
    records: &mut RecordReader,
) -> io::Result<Vec<u8>> {
    time::timeout(HANDSHAKE_TIMEOUT, read_record(reader, records))
        .await
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
}

pub(crate) async fn write_record<W: AsyncWrite + Unpin>(
    writer: &mut W,
    record: &[u8],
) -> io::Result<()> {
    writer.write_all(&frame_record(record)).await
}
