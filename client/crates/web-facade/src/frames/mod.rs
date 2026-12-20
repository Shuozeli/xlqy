//! The game socket's engine link (`engine_wire::link`): reassembly of the
//! server's size-prefixed `rk1` frames.

use engine_wire::link::{ClientLink, LinkError, Received};
use engine_wire::protocol::Protocol;

/// Largest accepted game frame body; anything bigger fails closed.
pub const MAX_FRAME_BYTES: usize = 4 * 1024 * 1024;

/// The engine's client link with the facade's frame limit.
#[derive(Debug, Clone)]
pub struct SocketLink {
    pub inner: ClientLink,
    /// Unit tests of game logic that never call `on_open` feed bare
    /// size-prefixed game frames; `SocketLink::new` always speaks `rk1`.
    #[cfg(test)]
    bare_test_frames: bool,
}

impl SocketLink {
    pub fn new(protocol: Protocol) -> Self {
        Self {
            inner: ClientLink::new(protocol, MAX_FRAME_BYTES),
            #[cfg(test)]
            bare_test_frames: false,
        }
    }

    pub fn send(&self, frame: Vec<u8>) -> Vec<u8> {
        #[cfg(test)]
        if self.bare_test_frames {
            return frame;
        }
        self.inner.send(frame)
    }

    pub fn receive(&mut self, bytes: &[u8]) -> Result<Vec<Received>, LinkError> {
        #[cfg(test)]
        if self.bare_test_frames {
            let wrapped = engine_wire::envelope::wrap_game(bytes.to_vec());
            return self.inner.receive(&wrapped);
        }
        self.inner.receive(bytes)
    }
}

impl Default for SocketLink {
    fn default() -> Self {
        Self {
            inner: ClientLink::new(Protocol::Engine, MAX_FRAME_BYTES),
            #[cfg(test)]
            bare_test_frames: true,
        }
    }
}
