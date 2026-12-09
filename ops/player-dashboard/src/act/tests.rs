use super::*;

fn line(message: &str) -> String {
    format!("\u{1b}[2m2026-12-08T22:35:09.691207Z\u{1b}[0m \u{1b}[32m INFO\u{1b}[0m xlqy3_server::activity_log: {message}")
}

#[test]
fn presence_lines_carry_place_vitals_and_commands() {
    // Arrange
    let text = line(r#"[act] "甲\"侠" presence map="花雨洞 二层" x=11726 y=4656 level=120 life=800/1000 mana=5/50 dead=0 cmds="Attack:4,Move:10""#);
    // Act
    let parsed = parse_act(&text);
    // Assert
    let Some(Act::Presence(p)) = parsed else { panic!("{parsed:?}") };
    assert_eq!((p.character.as_str(), p.map.as_str()), ("甲\"侠", "花雨洞 二层"));
    assert_eq!((p.x, p.y, p.level), (Some(11726), Some(4656), Some(120)));
    assert_eq!((p.life, p.life_max, p.mana, p.mana_max), (Some(800), Some(1000), Some(5), Some(50)));
    assert_eq!((p.dead, p.end, p.commands.as_str()), (false, false, "Attack:4,Move:10"));
    assert_eq!(p.ts_ms, crate::activity::ts_ms("2026-12-08T22:35:09.691").unwrap());
}

#[test]
fn the_last_presence_of_a_session_is_marked() {
    // Act
    let parsed = parse_act(&line(r#"[act] "甲" presence map="杭州城" x=1 y=2 level=3 life=0/10 mana=0/0 dead=1 cmds="" end=1"#));
    // Assert
    let Some(Act::Presence(p)) = parsed else { panic!("{parsed:?}") };
    assert!(p.dead && p.end && p.commands.is_empty());
}

#[test]
fn chat_lines_unescape_their_text() {
    // Act
    let parsed = parse_act(&line(r#"[act] "甲" chat channel=5 to="乙 \"丙\"" muted=0 text="你好 x=1\n\u{1f600}""#));
    // Assert
    let Some(Act::Chat(c)) = parsed else { panic!("{parsed:?}") };
    assert_eq!((c.channel, c.to.as_str(), c.muted), (5, "乙 \"丙\"", false));
    assert_eq!(c.text, "你好 x=1\n😀");
}

#[test]
fn other_lines_and_broken_quotes_are_not_operator_lines() {
    // Act
    let results = [
        parse_act(&line("[ws] '甲' in '杭州城'")),
        parse_act(&line(r#"[act] "甲 presence map="x""#)),
        parse_act(&line(r#"[act] "甲" chat to="乙" text="hi""#)),
        parse_act(&line(r#"[act] "甲" dance style="waltz""#)),
    ];
    // Assert
    assert!(results.iter().all(Option::is_none), "{results:?}");
}

#[test]
fn commands_are_counted_by_name() {
    // Act
    let counts = commands("Attack:4,Move:10,Attack:1,,bad");
    // Assert
    assert_eq!(counts.into_iter().collect::<Vec<_>>(), vec![("Attack".to_string(), 5), ("Move".to_string(), 10)]);
}
