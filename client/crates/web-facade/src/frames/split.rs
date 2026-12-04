/// Largest accepted frame body (a 4 MiB game frame, plus the engine
/// envelope's few bytes when the socket speaks it); anything bigger fails
/// closed.
pub const MAX_FRAME_BYTES: usize = 4 * 1024 * 1024 + engine_wire::envelope::MAX_OVERHEAD;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrameError {
    /// The length prefix exceeds [`MAX_FRAME_BYTES`]; the stream is unusable.
    TooLarge(usize),
}

/// Reassembles complete size-prefixed frames from received bytes.
#[derive(Clone, Debug, Default)]
pub struct FrameBuffer {
    pending: Vec<u8>,
}

impl FrameBuffer {
    pub fn clear(&mut self) {
        self.pending.clear();
    }

    /// Append `bytes` and return every complete frame, prefix included (the
    /// form the shared decoder expects).
    pub fn push(&mut self, bytes: &[u8]) -> Result<Vec<Vec<u8>>, FrameError> {
        self.pending.extend_from_slice(bytes);
        let mut frames = Vec::new();
        loop {
            let Some(prefix) = self.pending.get(..4) else {
                return Ok(frames);
            };
            let body = u32::from_le_bytes(prefix.try_into().expect("four bytes")) as usize;
            if body > MAX_FRAME_BYTES {
                self.pending.clear();
                return Err(FrameError::TooLarge(body));
            }
            if self.pending.len() < 4 + body {
                return Ok(frames);
            }
            frames.push(self.pending.drain(..4 + body).collect());
        }
    }
}
