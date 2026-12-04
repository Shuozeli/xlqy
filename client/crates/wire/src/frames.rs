//! The game's framing inside one server write.
//!
//! The server writes size-prefixed FlatBuffers frames, sometimes several at
//! once (a transactional batch that must arrive together). On the plain
//! protocol the client's stream reassembly splits them; inside the engine
//! envelope one `GameMessage` carries the whole write, so its payload is
//! split here.

/// The complete size-prefixed frames of one write, prefixes included (the
/// form the decoders expect). `None` when `bytes` does not split exactly
/// into complete, non-empty frames: the write is malformed.
pub fn split_frames(bytes: &[u8]) -> Option<Vec<&[u8]>> {
    let mut frames = Vec::new();
    let mut rest = bytes;
    while !rest.is_empty() {
        let prefix: [u8; 4] = rest.get(..4)?.try_into().ok()?;
        let length = u32::from_le_bytes(prefix) as usize;
        if length == 0 {
            return None;
        }
        let end = length.checked_add(4)?;
        frames.push(rest.get(..end)?);
        rest = &rest[end..];
    }
    (!frames.is_empty()).then_some(frames)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(body: &[u8]) -> Vec<u8> {
        let mut frame = (body.len() as u32).to_le_bytes().to_vec();
        frame.extend_from_slice(body);
        frame
    }

    #[test]
    fn one_frame_is_returned_whole() {
        // Arrange
        let single = frame(&[1, 2, 3]);

        // Act
        let frames = split_frames(&single);

        // Assert
        assert_eq!(frames, Some(vec![single.as_slice()]));
    }

    #[test]
    fn a_batch_splits_into_its_frames_in_order() {
        // Arrange
        let (first, second) = (frame(&[1]), frame(&[2, 3, 4, 5]));
        let batch = [first.as_slice(), second.as_slice()].concat();

        // Act
        let frames = split_frames(&batch);

        // Assert
        assert_eq!(frames, Some(vec![first.as_slice(), second.as_slice()]));
    }

    #[test]
    fn a_truncated_or_empty_write_is_malformed() {
        // Arrange
        let mut truncated = frame(&[1, 2, 3]);
        truncated.pop();

        // Act
        let results = (
            split_frames(&truncated),
            split_frames(&[]),
            split_frames(&[0, 0, 0, 0]),
            split_frames(&[1, 0]),
        );

        // Assert
        assert_eq!(results, (None, None, None, None));
    }
}
