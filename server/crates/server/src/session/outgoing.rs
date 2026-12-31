//! What session handlers queue for their client.
//!
//! Handlers push typed [`Outgoing`] values into an [`Out`] (the engine's
//! [`engine_session::Outbox`]); the session driver encodes each one into a
//! frame after the handler returns. One value is one transport write, which
//! the WebSocket transport sends as one message after localizing it.

use std::sync::Arc;

use super::v3_state::V3State;
use crate::world::MapEvent;
use xlqy3_shared::encode::{decode_s2c, encode_s2c, is_world_snapshot_frame};
use xlqy3_shared::models::S2cMsg;

/// The client-bound queue of one handler call.
pub(crate) type Out = engine_session::Outbox<Outgoing>;

/// One transport write for the client.
#[derive(Debug, Clone)]
pub(crate) enum Outgoing {
    /// A game message; the driver encodes it.
    Message(S2cMsg),
    /// A map event others are told too; it is encoded once for all.
    MapEvent(Arc<MapEvent>),
    /// Frames encoded elsewhere: world snapshots, pongs, resource responses
    /// and reward status frames.
    Encoded(Vec<u8>),
    /// Several writes sent together as one transport message, the way a
    /// command's buffered transactional response always went out.
    Batch(Vec<Outgoing>),
    /// The place of 3.0's state. The link puts the state itself at the end of
    /// the turn (`v3_state::StateLink`); no bytes of its own.
    V3State(V3State),
}

impl From<S2cMsg> for Outgoing {
    fn from(message: S2cMsg) -> Self {
        Self::Message(message)
    }
}

impl engine_session::Encode for Outgoing {
    fn encode(self) -> Vec<u8> {
        let mut frame = Vec::new();
        self.encode_into(&mut frame);
        frame
    }
}

impl Outgoing {
    fn encode_into(self, frame: &mut Vec<u8>) {
        match self {
            Self::Message(message) => frame.extend_from_slice(&encode_s2c(&message)),
            Self::MapEvent(event) => frame.extend_from_slice(event.frame()),
            Self::Encoded(bytes) => frame.extend_from_slice(&bytes),
            Self::Batch(parts) => {
                for part in parts {
                    part.encode_into(frame);
                }
            }
            Self::V3State(_) => {}
        }
    }
}

/// Queue everything `buffered` holds as one transport message (nothing when
/// it is empty), leaving it empty.
pub(crate) fn push_batch(out: &mut Out, buffered: &mut Out) {
    let parts = buffered.take();
    if !parts.is_empty() {
        out.push(Outgoing::Batch(parts));
    }
}

/// The bytes a byte-stream transport would receive for `out`: every
/// queued write encoded, back to back. For tests that read frames of other
/// families (world snapshots, AFK and welfare status, pongs).
#[cfg(test)]
pub(crate) fn wire_bytes(out: &Out) -> Vec<u8> {
    let mut bytes = Vec::new();
    for outgoing in out.messages() {
        outgoing.clone().encode_into(&mut bytes);
    }
    bytes
}

/// Every game message in `out` as the client receives it, in order:
/// batches flattened and encoded frames decoded; frames that are not game
/// messages (world snapshots, pongs) are skipped.
pub(crate) fn game_messages(out: &Out) -> Vec<S2cMsg> {
    let mut messages = Vec::new();
    for outgoing in out.messages() {
        collect_game_messages(outgoing, &mut messages);
    }
    messages
}

/// Every message in `out` as the client receives it when all of it is game
/// messages; `None` when an encoded frame is malformed or is not a game
/// message.
pub(crate) fn strict_game_messages(out: &Out) -> Option<Vec<S2cMsg>> {
    let mut messages = Vec::new();
    for outgoing in out.messages() {
        collect_strict(outgoing, &mut messages)?;
    }
    Some(messages)
}

/// `message` as encoding sends it: `encode_s2c` replaces instance map keys
/// (`小比武场@tower:1`) with the base map name the client knows.
fn as_sent(message: &S2cMsg) -> S2cMsg {
    let mut message = message.clone();
    xlqy3_shared::map_key::strip_instance_keys(&mut message);
    message
}

fn collect_strict(outgoing: &Outgoing, messages: &mut Vec<S2cMsg>) -> Option<()> {
    match outgoing {
        Outgoing::Message(message) => messages.push(as_sent(message)),
        Outgoing::MapEvent(event) => messages.push(as_sent(event)),
        Outgoing::Encoded(bytes) => {
            let frames = size_prefixed_frames(bytes);
            if frames.iter().map(|frame| frame.len()).sum::<usize>() != bytes.len() {
                return None;
            }
            for frame in frames {
                messages.push(decode_s2c(frame).ok()?);
            }
        }
        Outgoing::Batch(parts) => {
            for part in parts {
                collect_strict(part, messages)?;
            }
        }
        // Not a game message: a client reads it apart.
        Outgoing::V3State(_) => return None,
    }
    Some(())
}

fn collect_game_messages(outgoing: &Outgoing, messages: &mut Vec<S2cMsg>) {
    match outgoing {
        Outgoing::Message(message) => messages.push(as_sent(message)),
        Outgoing::MapEvent(event) => messages.push(as_sent(event)),
        Outgoing::Encoded(bytes) => {
            for frame in size_prefixed_frames(bytes) {
                if is_world_snapshot_frame(frame) {
                    continue;
                }
                if let Ok(message) = decode_s2c(frame) {
                    messages.push(message);
                }
            }
        }
        Outgoing::Batch(parts) => {
            for part in parts {
                collect_game_messages(part, messages);
            }
        }
        Outgoing::V3State(_) => {}
    }
}

/// The FlatBuffers size-prefixed frames in `bytes`; a truncated tail is
/// ignored.
fn size_prefixed_frames(bytes: &[u8]) -> Vec<&[u8]> {
    let mut frames = Vec::new();
    let mut cursor = 0usize;
    while bytes.len() - cursor >= 4 {
        let body =
            u32::from_le_bytes(bytes[cursor..cursor + 4].try_into().expect("four bytes")) as usize;
        let end = cursor + 4 + body;
        if end > bytes.len() {
            break;
        }
        frames.push(&bytes[cursor..end]);
        cursor = end;
    }
    frames
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_session::Encode;

    fn chat(text: &str) -> S2cMsg {
        S2cMsg::Chat {
            channel: xlqy3_shared::chat_channel::SYSTEM,
            from: String::new(),
            to: String::new(),
            text: text.into(),
        }
    }

    #[test]
    fn a_batch_encodes_to_its_parts_back_to_back() {
        // Arrange
        let batch = Outgoing::Batch(vec![
            Outgoing::Message(chat("a")),
            Outgoing::Encoded(encode_s2c(&chat("b"))),
        ]);

        // Act
        let frame = batch.encode();

        // Assert
        let expected = [encode_s2c(&chat("a")), encode_s2c(&chat("b"))].concat();
        assert_eq!(frame, expected);
    }

    #[test]
    fn game_messages_show_the_base_map_name_the_client_receives() {
        // Arrange
        let mut out = Out::new();
        out.push(Outgoing::Message(S2cMsg::MapPkMode {
            map_id: "小比武场@tower:1".into(),
            pk_mode: 1,
        }));

        // Act
        let messages = game_messages(&out);

        // Assert
        let decoded = decode_s2c(&encode_s2c(&S2cMsg::MapPkMode {
            map_id: "小比武场@tower:1".into(),
            pk_mode: 1,
        }))
        .unwrap();
        assert!(matches!(&messages[0], S2cMsg::MapPkMode { map_id, .. } if map_id == "小比武场"));
        assert!(matches!(decoded, S2cMsg::MapPkMode { map_id, .. } if map_id == "小比武场"));
    }

    #[test]
    fn an_empty_buffer_queues_no_batch() {
        // Arrange
        let mut out = Out::new();
        let mut buffered = Out::new();

        // Act
        push_batch(&mut out, &mut buffered);

        // Assert
        assert!(out.is_empty());
    }

    #[test]
    fn game_messages_flatten_batches_and_decode_encoded_frames() {
        // Arrange
        let mut out = Out::new();
        out.push(Outgoing::Message(chat("a")));
        out.push(Outgoing::Batch(vec![
            Outgoing::Encoded([encode_s2c(&chat("b")), encode_s2c(&chat("c"))].concat()),
            Outgoing::Message(chat("d")),
        ]));

        // Act
        let texts: Vec<String> = game_messages(&out)
            .into_iter()
            .map(|message| match message {
                S2cMsg::Chat { text, .. } => text,
                other => panic!("unexpected {other:?}"),
            })
            .collect();

        // Assert
        assert_eq!(texts, ["a", "b", "c", "d"]);
    }
}
