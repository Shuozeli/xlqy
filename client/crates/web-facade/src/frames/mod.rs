//! The game socket's engine link (`engine_wire::link`): reassembly of the
//! server's size-prefixed frames and the wire protocol agreed at the
//! upgrade (the engine envelope or plain).

use engine_wire::link::ClientLink;
use engine_wire::protocol::Protocol;

/// Largest accepted game frame body; anything bigger fails closed.
pub const MAX_FRAME_BYTES: usize = 4 * 1024 * 1024;

/// The engine's client link with the facade's frame limit: plain until a
/// socket opens and agrees to the envelope.
#[derive(Debug, Clone)]
pub struct SocketLink(pub ClientLink);

impl SocketLink {
    pub fn new(protocol: Protocol) -> Self {
        Self(ClientLink::new(protocol, MAX_FRAME_BYTES))
    }
}

impl Default for SocketLink {
    /// The engine envelope. Unit tests of the game logic exchange bare
    /// frames (the envelope has its own tests in `client::envelope_tests`).
    fn default() -> Self {
        Self::new(if cfg!(test) {
            Protocol::Plain
        } else {
            Protocol::Engine
        })
    }
}
