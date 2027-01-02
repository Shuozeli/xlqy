//! Automatic reconnect without the password on the wire (`resume.fbs`):
//! `C2sResume` logs in with the in-memory token, and `S2cResumeToken`
//! (outside the size-pinned `decode.rs`; it decodes as `S2cKind::Other`)
//! hands the client that token after a password login.

use flatbuffers::FlatBufferBuilder;
use xlqy_core::i18n::Locale;

use crate::decode::finish_c2s;
use crate::proto::wrapper::xlqy3::proto as p;

/// C2s `Resume` with the token from `S2cResumeToken`.
pub fn encode_resume(
    token: &str,
    version: u32,
    client: xlqy_core::OnlineClient,
    locale: Locale,
) -> Vec<u8> {
    encode_resume_with_catalogue(token, version, client, locale, 0)
}

/// [`encode_resume`] with the hash of the installed catalogue asset.
pub fn encode_resume_with_catalogue(
    token: &str,
    version: u32,
    client: xlqy_core::OnlineClient,
    locale: Locale,
    catalogue_hash: u64,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let token = b.create_string(token);
    let m = p::C2sResume::create(
        &mut b,
        &p::C2sResumeArgs {
            inventory_deltas: true,
            token: Some(token),
            version,
            client_kind: p::ClientKind(client.wire_value()),
            locale: p::Locale(locale.wire_value()),
            catalogue_hash,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sResume, m.as_union_value())
}

/// C2s `RevokeResume`: the server forgets exactly this token.
pub fn encode_revoke(token: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let token = b.create_string(token);
    let m = p::C2sRevokeResume::create(&mut b, &p::C2sRevokeResumeArgs { token: Some(token) });
    finish_c2s(b, p::AnyC2s::C2sRevokeResume, m.as_union_value())
}

/// The issued token when `frame` is a size-prefixed `S2cResumeToken`.
pub fn token_of_frame(frame: &[u8]) -> Option<xlqy_app::ResumeToken> {
    flatbuffers::size_prefixed_root::<p::S2cWrapper>(frame)
        .ok()?
        .msg_as_s2c_resume_token()
        .and_then(|message| message.token())
        .filter(|token| !token.is_empty())
        .map(|token| xlqy_app::ResumeToken(token.to_owned()))
}

/// The session event a decoded-as-`Other` frame carries, if it is a token.
pub fn session_event_of_frame(frame: &[u8]) -> Option<xlqy_app::SessionEvent> {
    token_of_frame(frame).map(xlqy_app::SessionEvent::ResumeTokenIssued)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token_frame(token: &str) -> Vec<u8> {
        let mut b = FlatBufferBuilder::new();
        let token = b.create_string(token);
        let message =
            p::S2cResumeToken::create(&mut b, &p::S2cResumeTokenArgs { token: Some(token) });
        let wrapper = p::S2cWrapper::create(
            &mut b,
            &p::S2cWrapperArgs {
                msg_type: p::AnyS2c::S2cResumeToken,
                msg: Some(message.as_union_value()),
            },
        );
        b.finish_size_prefixed(wrapper, None);
        b.finished_data().to_vec()
    }

    #[test]
    fn a_token_frame_becomes_a_session_event() {
        // Arrange
        let frame = token_frame("abc");

        // Act
        let event = session_event_of_frame(&frame);

        // Assert
        assert_eq!(
            event,
            Some(xlqy_app::SessionEvent::ResumeTokenIssued(xlqy_app::ResumeToken(
                "abc".into()
            )))
        );
    }

    #[test]
    fn the_resume_login_carries_the_token_and_the_client_kind() {
        // Arrange
        let token = "f".repeat(64);

        // Act
        let frame = encode_resume(
            &token,
            crate::LOGIN_VERSION,
            xlqy_core::OnlineClient::Web,
            Locale::ZhCn,
        );

        // Assert
        let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frame).unwrap();
        let resume = wrapper.msg_as_c2s_resume().expect("C2sResume");
        assert_eq!(resume.token(), Some(token.as_str()));
        assert_eq!(resume.version(), crate::LOGIN_VERSION);
        assert_eq!(resume.client_kind().0, xlqy_core::OnlineClient::Web.wire_value());
    }

    #[test]
    fn other_frames_carry_no_token() {
        // Arrange
        let frame = [4u8, 0, 0, 0, 1, 2, 3, 4];

        // Act
        let token = token_of_frame(&frame);

        // Assert
        assert_eq!(token, None);
    }
}
