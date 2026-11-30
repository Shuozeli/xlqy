//! Lobby replies for the 注册 / 创建角色 tests.

use flatbuffers::FlatBufferBuilder;
use xlqy_wire::proto::wrapper::xlqy3::proto as p;

use super::frames::finish;

pub(crate) fn login_fail(reason: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let reason = b.create_string(reason);
    let msg = p::S2cLoginFail::create(
        &mut b,
        &p::S2cLoginFailArgs {
            reason: Some(reason),
        },
    );
    finish(b, p::AnyS2c::S2cLoginFail, msg.as_union_value())
}

/// A created 道家 female character, or a refusal with `reason`.
pub(crate) fn create_char_result(name: Option<&str>, reason: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let character = name.map(|name| {
        let name = b.create_string(name);
        let map = b.create_string("杭州城");
        p::CharBrief::create(
            &mut b,
            &p::CharBriefArgs {
                name: Some(name),
                level: 1,
                profession: p::Profession::Taoist,
                gender: p::Gender::Female,
                map: Some(map),
                portrait: 0,
            },
        )
    });
    let reason = b.create_string(reason);
    let msg = p::S2cCreateCharResult::create(
        &mut b,
        &p::S2cCreateCharResultArgs {
            ok: character.is_some(),
            reason: Some(reason),
            character,
        },
    );
    finish(b, p::AnyS2c::S2cCreateCharResult, msg.as_union_value())
}
