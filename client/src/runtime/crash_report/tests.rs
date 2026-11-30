use super::format::{captured_backtrace, character_tag, panic_text, payload_message};

#[test]
fn panic_text_has_location_message_and_backtrace() {
    // Arrange
    let location = Some(("src/main.rs", 42, 7));

    // Act
    let text = panic_text(
        "index out of bounds",
        location,
        Some("  0: xlqy_bevy::main\n"),
    );

    // Assert
    assert_eq!(
        text,
        "panicked at src/main.rs:42:7:\nindex out of bounds\nbacktrace:\n0: xlqy_bevy::main"
    );
}

#[test]
fn panic_text_without_location_or_backtrace_stays_two_lines() {
    // Arrange
    let message = "wgpu: no suitable adapter";

    // Act
    let text = panic_text(message, None, Some("   "));

    // Assert
    assert_eq!(
        text,
        "panicked at an unknown location:\nwgpu: no suitable adapter"
    );
}

#[test]
fn panic_text_names_a_payload_without_message() {
    // Arrange
    let message = "";

    // Act
    let text = panic_text(message, Some(("a.rs", 1, 1)), None);

    // Assert
    assert_eq!(text, "panicked at a.rs:1:1:\nBox<dyn Any>");
}

#[test]
fn payload_message_reads_str_and_string_payloads() {
    // Arrange
    let literal: Box<dyn std::any::Any + Send> = Box::new("static text");
    let owned: Box<dyn std::any::Any + Send> = Box::new(String::from("owned text"));
    let other: Box<dyn std::any::Any + Send> = Box::new(7_u32);

    // Act
    let messages = [
        payload_message(literal.as_ref()),
        payload_message(owned.as_ref()),
        payload_message(other.as_ref()),
    ];

    // Assert
    assert_eq!(messages, ["static text", "owned text", ""]);
}

#[test]
fn a_disabled_backtrace_is_left_out() {
    // Arrange
    let backtrace = std::backtrace::Backtrace::disabled();

    // Act
    let text = captured_backtrace(&backtrace);

    // Assert
    assert_eq!(text, None);
}

#[test]
fn character_tag_is_a_stable_hash_never_the_name() {
    // Arrange
    let name = "小明";

    // Act
    let tag = character_tag(name).expect("tag");
    let again = character_tag(" 小明 ").expect("tag");
    let other = character_tag("小红").expect("tag");

    // Assert
    assert_eq!(tag.len(), 16);
    assert!(tag.chars().all(|c| c.is_ascii_hexdigit()));
    assert!(!tag.contains(name));
    assert_eq!(tag, again);
    assert_ne!(tag, other);
}

#[test]
fn no_character_has_no_tag() {
    // Arrange
    let name = "  ";

    // Act
    let tag = character_tag(name);

    // Assert
    assert_eq!(tag, None);
}
