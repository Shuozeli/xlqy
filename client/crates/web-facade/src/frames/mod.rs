//! Size-prefixed FlatBuffers frames inside WebSocket messages. The server may
//! batch several frames into one binary message.

mod split;

pub use split::{FrameBuffer, FrameError, MAX_FRAME_BYTES};

#[cfg(test)]
mod tests;
