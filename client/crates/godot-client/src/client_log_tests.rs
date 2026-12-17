use super::*;

#[test]
fn a_copied_log_holds_no_password_token_account_or_server() {
    // Arrange
    let secrets = [
        "wss://game.example.com:7443/ws",
        "game.example.com:7443",
        "game.example.com",
        "tok-7f3a",
        "zhang",
        "pa ss",
    ]
    .map(String::from);
    let log = "12:00:01 ws closed: wss://game.example.com:7443/ws\n\
               12:00:02 lookup of game.example.com failed\n\
               12:00:03 login zhang with pa ss, token=tok-7f3a;\n\
               12:00:04 connect 203.0.113.9:7443 refused ([2001:db8::7]:7443)\n\
               12:00:05 see https://mirror.example.org/a?b=1";
    // Act
    let shown = redact(log, &secrets);
    // Assert
    for private in ["game.example.com", "tok-7f3a", "zhang", "pa ss", "203.0.113.9", "2001:db8", "mirror.example.org"] {
        assert!(!shown.contains(private), "{private} in {shown}");
    }
    assert!(shown.contains("12:00:04 connect *** refused"), "{shown}");
}

#[test]
fn the_rest_of_a_line_stays_readable() {
    // Arrange
    let log = "08:15:30 res://scripts/Main.gd:120 at std::io::Error 0.8.41 (os error 61)";
    // Act
    let shown = redact(log, &[]);
    // Assert
    assert_eq!(shown, log);
}

#[test]
fn an_address_is_hidden_with_its_host() {
    // Arrange
    let url = "wss://play-host.example.net:9443/ws";
    // Act
    hide_address(url);
    let shown = redact("to play-host.example.net now", &SECRETS.lock().unwrap());
    // Assert
    assert_eq!(shown, "to *** now");
}

#[test]
fn the_log_keeps_the_newest_lines() {
    // Arrange
    let mut log = VecDeque::new();
    // Act
    for n in 0..LINES + 3 {
        push(&mut log, clock(0), &n.to_string());
    }
    // Assert
    assert_eq!(log.len(), LINES);
    assert_eq!(log.front().unwrap(), "08:00:00 3");
}
