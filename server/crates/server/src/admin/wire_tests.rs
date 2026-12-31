//! Bad input on the admin socket.

use super::wire::{read_answer, read_command, send_answer, send_command, Answer, Command};

const HELLO: &[u8] = b"XLQYADM1";

fn command(words: &[&str]) -> Command {
    Command {
        sudo_user: "keeper".into(),
        words: words.iter().map(|word| word.to_string()).collect(),
    }
}

/// `hello`, a length, and a body that may not have that length.
fn raw(length: u32, body: &[u8]) -> Vec<u8> {
    [HELLO, &length.to_le_bytes(), body].concat()
}

#[tokio::test]
async fn a_command_and_its_answer_arrive_as_they_were_sent() {
    // Arrange
    let sent = command(&["give", "馒头", "--reason", "补发 两个", ""]);
    let answered = Answer {
        worked: false,
        text: "没有".repeat(10_000),
    };
    let (mut to, mut from) = (Vec::new(), Vec::new());

    // Act
    send_command(&mut to, &sent).await.unwrap();
    send_answer(&mut from, &answered).await.unwrap();

    // Assert
    assert_eq!(read_command(&mut to.as_slice()).await.unwrap(), sent);
    assert_eq!(read_answer(&mut from.as_slice()).await.unwrap(), answered);
}

#[tokio::test]
async fn bad_commands_are_errors_and_not_panics() {
    // Arrange
    let word = |length: u32, text: &[u8]| [&length.to_le_bytes(), text].concat();
    let many = word(0, b"").repeat(100);
    let bad = [
        Vec::new(),
        b"GET / HTTP/1.1\r\n\r\n".to_vec(),
        HELLO.to_vec(),
        raw(u32::MAX, b""),
        raw(1_000_000, &[0; 64]),
        raw(0, b""),
        raw(3, b"abc"),
        raw(6, &word(100, b"ab")),
        raw(6, &word(u32::MAX, b"ab")),
        raw(6, &word(2, &[0xff, 0xfe])),
        raw(400, &many),
    ];

    for bytes in bad {
        // Act
        let read = read_command(&mut bytes.as_slice()).await;

        // Assert
        assert!(read.is_err(), "{bytes:?}: {read:?}");
    }
}

#[tokio::test]
async fn a_command_that_is_too_long_is_not_sent() {
    // Arrange
    let long = "长".repeat(10_000);
    let mut sent = Vec::new();

    // Act
    let result = send_command(&mut sent, &command(&["give", &long])).await;

    // Assert
    assert!(result.is_err());
    assert!(sent.is_empty());
}
