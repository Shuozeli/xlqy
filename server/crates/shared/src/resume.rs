//! Automatic reconnect without the password (`resume.fbs`).
//!
//! `S2cResumeToken` follows `S2cLoginOk` after a password login; the client
//! keeps the token only in memory and logs in again with `C2sResume` when
//! its link drops. `S2cResumeToken` is a frame outside `S2cMsg`, skipped by
//! `S2cMsg` consumers like the heartbeat (`is_world_snapshot_frame`).

use crate::{models::C2sMsg, proto::wrapper::xlqy3::proto as p};
use anyhow::{anyhow, Result};
use flatbuffers::{FlatBufferBuilder, UnionWIPOffset, WIPOffset};

pub(crate) fn encode_c2s<'a>(
    b: &mut FlatBufferBuilder<'a>,
    token: &str,
    version: u32,
    client_kind: crate::models::ClientKind,
    locale: crate::i18n::RequestedLocale,
    catalogue_hash: u64,
) -> (p::AnyC2s, WIPOffset<UnionWIPOffset>) {
    let token = b.create_string(token);
    let resume = p::C2sResume::create(
        b,
        &p::C2sResumeArgs {
            inventory_deltas: false,
            token: Some(token),
            version,
            client_kind: p::ClientKind(client_kind as u8),
            locale: p::Locale(locale.0),
            catalogue_hash,
        },
    );
    (p::AnyC2s::C2sResume, resume.as_union_value())
}

pub(crate) fn decode_c2s(wrapper: p::C2sWrapper<'_>) -> Result<C2sMsg> {
    let resume = wrapper
        .msg_as_c2s_resume()
        .ok_or_else(|| anyhow!("missing C2sResume"))?;
    Ok(C2sMsg::Resume {
        token: resume.token().unwrap_or("").to_string(),
        version: resume.version(),
        client_kind: crate::models::ClientKind::from_u8(resume.client_kind().0),
        locale: crate::i18n::RequestedLocale(resume.locale().0),
    })
}

pub(crate) fn encode_revoke<'a>(
    b: &mut FlatBufferBuilder<'a>,
    token: &str,
) -> (p::AnyC2s, WIPOffset<UnionWIPOffset>) {
    let token = b.create_string(token);
    let revoke = p::C2sRevokeResume::create(b, &p::C2sRevokeResumeArgs { token: Some(token) });
    (p::AnyC2s::C2sRevokeResume, revoke.as_union_value())
}

pub(crate) fn decode_revoke(wrapper: p::C2sWrapper<'_>) -> Result<C2sMsg> {
    let revoke = wrapper
        .msg_as_c2s_revoke_resume()
        .ok_or_else(|| anyhow!("missing C2sRevokeResume"))?;
    Ok(C2sMsg::RevokeResume {
        token: revoke.token().unwrap_or("").to_string(),
    })
}

/// Size-prefixed `S2cWrapper { S2cResumeToken }` frame.
pub fn token_frame(token: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::with_capacity(128);
    let token = b.create_string(token);
    let message = p::S2cResumeToken::create(&mut b, &p::S2cResumeTokenArgs { token: Some(token) });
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

/// The token when `frame` is a size-prefixed `S2cResumeToken`.
pub fn frame_token(frame: &[u8]) -> Option<String> {
    flatbuffers::size_prefixed_root::<p::S2cWrapper>(frame)
        .ok()?
        .msg_as_s2c_resume_token()
        .and_then(|message| message.token())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encode::{decode_c2s as decode, encode_c2s as encode, is_world_snapshot_frame};

    #[test]
    fn resume_round_trips_through_the_c2s_wrapper() {
        // Arrange
        let resume = C2sMsg::Resume {
            token: "0f".repeat(32),
            version: crate::LOGIN_VERSION,
            client_kind: crate::models::ClientKind::Web,
            locale: crate::i18n::RequestedLocale(0),
        };

        // Act
        let decoded = decode(&encode(&resume)).expect("decode resume");

        // Assert
        assert!(matches!(
            decoded,
            C2sMsg::Resume { ref token, version, client_kind: crate::models::ClientKind::Web, .. }
                if *token == "0f".repeat(32) && version == crate::LOGIN_VERSION
        ));
    }

    #[test]
    fn revoke_round_trips_through_the_c2s_wrapper() {
        // Arrange
        let revoke = C2sMsg::RevokeResume { token: "ab".into() };

        // Act
        let decoded = decode(&encode(&revoke)).expect("decode revoke");

        // Assert
        assert!(matches!(decoded, C2sMsg::RevokeResume { ref token } if token == "ab"));
    }

    #[test]
    fn token_frame_carries_the_token_and_is_skipped_by_s2c_msg_consumers() {
        // Arrange
        let token = "a1b2";

        // Act
        let frame = token_frame(token);

        // Assert
        assert_eq!(frame_token(&frame).as_deref(), Some("a1b2"));
        assert!(is_world_snapshot_frame(&frame));
    }
}
