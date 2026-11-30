//! codec.rs — FlatBuffers size-prefixed TCP framing for xlqy3.
//!
//! Wire format (per message):
//!   [u32 LE: FlatBuffer byte length]  ← native flatbuffers size prefix
//!   [FlatBuffer bytes]                 ← C2sWrapper or S2cWrapper table
//!
//! Type discrimination is handled by the FlatBuffers union inside the wrapper
//! (AnyC2s / AnyS2c) — no manual msg_type byte needed on the wire.
//!
//! Usage:
//!   // Encode
//!   let bytes = encode_s2c(&msg);        // returns Vec<u8> size-prefixed blob
//!   write_frame(&mut writer, &bytes).await?;
//!
//!   // Decode
//!   let buf = read_frame(&mut reader).await?;
//!   let msg = decode_c2s(&buf)?;

use anyhow::{Context, Result};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// Own an authenticated transport reader for its full lifetime and publish
/// complete frames through a cancellation-safe channel.
///
/// `read_frame` consumes the length prefix before awaiting the body, so it
/// must never be placed directly in `tokio::select!`: cancellation between
/// those reads would permanently desynchronize the byte stream.
pub fn spawn_frame_reader<R>(
    mut reader: R,
) -> (
    tokio::sync::mpsc::Receiver<std::result::Result<Vec<u8>, String>>,
    tokio::task::JoinHandle<()>,
)
where
    R: AsyncRead + Unpin + Send + 'static,
{
    let (sender, receiver) = tokio::sync::mpsc::channel(32);
    let task = tokio::spawn(async move {
        loop {
            match read_frame(&mut reader).await {
                Ok(frame) => {
                    if sender.send(Ok(frame)).await.is_err() {
                        break;
                    }
                }
                Err(error) => {
                    let _ = sender.send(Err(format!("{error:#}"))).await;
                    break;
                }
            }
        }
    });
    (receiver, task)
}

/// Write a single size-prefixed FlatBuffers frame over TCP.
///
/// `payload` is the output of `fbb.finished_data()` after calling
/// `fbb.finish_size_prefixed(root_offset, None)`.
pub async fn write_frame<W>(writer: &mut W, payload: &[u8]) -> Result<()>
where
    W: AsyncWrite + Unpin,
{
    // The first 4 bytes of a size-prefixed buffer ARE the length (LE u32).
    // We send the entire blob as-is; the reader will re-read those 4 bytes
    // to know how many more bytes to consume.
    writer
        .write_all(payload)
        .await
        .context("write_frame: write")?;
    // Flush immediately so BufWriter doesn't hold bytes — this is critical
    // when the writer is a BufWriter<TcpStream>.
    writer.flush().await.context("write_frame: flush")?;
    Ok(())
}

/// Read a single size-prefixed FlatBuffers frame from TCP.
///
/// Returns the full size-prefixed blob, suitable for
/// `size_prefixed_root_as_C2sWrapper(&buf)` or similar.
pub async fn read_frame<R>(reader: &mut R) -> Result<Vec<u8>>
where
    R: AsyncRead + Unpin,
{
    // Read the 4-byte size prefix.
    let mut len_buf = [0u8; 4];
    reader
        .read_exact(&mut len_buf)
        .await
        .context("read_frame: size prefix")?;
    let body_len = u32::from_le_bytes(len_buf) as usize;

    anyhow::ensure!(
        body_len <= 4 * 1024 * 1024,
        "FlatBuffer frame too large: {body_len}"
    );

    // Reconstruct the full size-prefixed blob: [4 bytes prefix] + [body]
    let mut buf = Vec::with_capacity(4 + body_len);
    buf.extend_from_slice(&len_buf);
    buf.resize(4 + body_len, 0);
    reader
        .read_exact(&mut buf[4..])
        .await
        .context("read_frame: body")?;

    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncWriteExt;

    fn frame(body: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(4 + body.len());
        bytes.extend_from_slice(&(body.len() as u32).to_le_bytes());
        bytes.extend_from_slice(body);
        bytes
    }

    #[tokio::test]
    async fn owned_reader_preserves_fragmented_frames_across_scheduler_yields() {
        let (reader, mut writer) = tokio::io::duplex(64);
        let (mut frames, task) = spawn_frame_reader(reader);
        let first = frame(b"first-frame");
        let second = frame(b"second-frame");

        for byte in first.iter().chain(second.iter()) {
            writer.write_all(std::slice::from_ref(byte)).await.unwrap();
            tokio::task::yield_now().await;
        }

        assert_eq!(frames.recv().await.unwrap().unwrap(), first);
        assert_eq!(frames.recv().await.unwrap().unwrap(), second);
        drop(writer);
        task.await.unwrap();
    }
}
