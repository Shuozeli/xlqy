//! Header 活动 shortcuts: `OpenAmbassador` goes out as a welfare request
//! with the page and never holds the 福利 claim buttons.

use super::*;
use crate::game::WelfareIntent;
use crate::GameEvent;

fn welfare_request(frame: &[u8]) -> (p::WelfareAction, String) {
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(frame).unwrap();
    let request = wrapper
        .msg_as_c2s_welfare_request()
        .expect("welfare request");
    (
        request.action(),
        request.key().unwrap_or_default().to_owned(),
    )
}

#[test]
fn a_shortcut_sends_open_ambassador_with_its_page() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    game(
        &mut client,
        GameEvent::Welfare(WelfareIntent::OpenAmbassador("tower".into())),
    );

    // Assert
    let frames = drain(&mut client);
    assert_eq!(frames.len(), 1);
    assert_eq!(
        welfare_request(&frames[0]),
        (p::WelfareAction::OpenAmbassador, "tower".to_owned())
    );
    assert!(!client.game().welfare().pending());
}

#[test]
fn a_shortcut_still_goes_out_while_a_claim_is_pending() {
    // Arrange
    let mut client = in_world(&[], &[]);
    game(&mut client, GameEvent::Welfare(WelfareIntent::SignIn));
    drain(&mut client);

    // Act
    game(
        &mut client,
        GameEvent::Welfare(WelfareIntent::OpenAmbassador("welfare".into())),
    );

    // Assert
    let frames = drain(&mut client);
    assert_eq!(frames.len(), 1);
    assert_eq!(
        welfare_request(&frames[0]).0,
        p::WelfareAction::OpenAmbassador
    );
    assert!(client.game().welfare().pending());
}
