use super::*;

fn frame(body: &[u8]) -> Vec<u8> {
    let mut bytes = (body.len() as u32).to_le_bytes().to_vec();
    bytes.extend_from_slice(body);
    bytes
}

#[test]
fn one_message_with_two_frames_yields_both() {
    // Arrange
    let mut buffer = FrameBuffer::default();
    let mut message = frame(b"abc");
    message.extend(frame(b"de"));

    // Act
    let frames = buffer.push(&message).expect("frames");

    // Assert
    assert_eq!(frames, vec![frame(b"abc"), frame(b"de")]);
}

#[test]
fn a_frame_split_across_messages_is_reassembled() {
    // Arrange
    let mut buffer = FrameBuffer::default();
    let whole = frame(b"split-body");
    let first = buffer.push(&whole[..6]).expect("partial");

    // Act
    let second = buffer.push(&whole[6..]).expect("rest");

    // Assert
    assert!(first.is_empty());
    assert_eq!(second, vec![whole]);
}

#[test]
fn an_oversized_prefix_fails_closed_and_drops_the_stream() {
    // Arrange
    let mut buffer = FrameBuffer::default();
    let prefix = ((MAX_FRAME_BYTES + 1) as u32).to_le_bytes();

    // Act
    let result = buffer.push(&prefix);

    // Assert
    assert_eq!(result, Err(FrameError::TooLarge(MAX_FRAME_BYTES + 1)));
    assert_eq!(buffer.push(&frame(b"x")).expect("fresh"), vec![frame(b"x")]);
}
