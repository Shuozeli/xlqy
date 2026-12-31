//! One event of a map, shared by everyone who is told it.

use std::ops::Deref;
use std::sync::OnceLock;

use xlqy3_shared::models::S2cMsg;

/// An event a map broadcast. Every player on the map gets the same one, and
/// it is encoded once, for the first client that is told it as it is.
#[derive(Debug)]
pub(crate) struct MapEvent {
    message: S2cMsg,
    /// Sessions run on the game thread, so nobody ever waits for this.
    frame: OnceLock<Vec<u8>>,
}

impl MapEvent {
    pub(crate) fn new(message: S2cMsg) -> Self {
        Self {
            message,
            frame: OnceLock::new(),
        }
    }

    /// The event as clients receive it.
    pub(crate) fn frame(&self) -> &[u8] {
        self.frame
            .get_or_init(|| xlqy3_shared::encode::encode_s2c(&self.message))
    }
}

impl Deref for MapEvent {
    type Target = S2cMsg;

    fn deref(&self) -> &S2cMsg {
        &self.message
    }
}
