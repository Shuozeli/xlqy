use super::text;

#[test]
fn source_life_number_is_hidden_when_the_assistant_option_is_off() {
    // Arrange / Act / Assert
    assert_eq!(text(false, 321, 654), None);
}

#[test]
fn source_life_number_uses_current_slash_maximum_when_enabled() {
    // Arrange / Act / Assert
    assert_eq!(text(true, 321, 654).as_deref(), Some("321/654"));
}

#[test]
fn source_life_number_rejects_an_invalid_maximum() {
    // Arrange / Act / Assert
    assert_eq!(text(true, 321, 0), None);
}
