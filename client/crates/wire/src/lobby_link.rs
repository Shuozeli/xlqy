//! Account registration (`C2sRegister`) and the map-exit markers carried by
//! `S2cEnterMap` (kept out of the size-pinned `decode.rs`).

use flatbuffers::FlatBufferBuilder;
use xlqy_core::world::Portal;

use crate::decode::finish_c2s;
use crate::proto::wrapper::xlqy3::proto as p;

/// C2s `Register`: create a new account from `client`. The server answers
/// `S2cLoginOk` (no characters) or `S2cLoginFail` (e.g. 该帐号已经存在).
pub fn encode_register(
    account: &str,
    password: &str,
    version: u32,
    client: xlqy_core::OnlineClient,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let acc = b.create_string(account);
    let pw = b.create_string(password);
    let m = p::C2sRegister::create(
        &mut b,
        &p::C2sRegisterArgs {
            inventory_deltas: true,
            account: Some(acc),
            password: Some(pw),
            version,
            client_kind: p::ClientKind(client.wire_value()),
            // Locale absent = Chinese; `i18n_link` sends a chosen one.
            ..Default::default()
        },
    );
    finish_c2s(b, p::AnyC2s::C2sRegister, m.as_union_value())
}

/// C2s `SelectChar` by name.
pub fn encode_select_char(name: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let nm = b.create_string(name);
    let m = p::C2sSelectChar::create(&mut b, &p::C2sSelectCharArgs { name: Some(nm) });
    finish_c2s(b, p::AnyC2s::C2sSelectChar, m.as_union_value())
}

/// C2s `CreateChar` (name + gender/portrait/profession indices).
pub fn encode_create_char(name: &str, gender: u16, portrait: u16, profession: u16) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let nm = b.create_string(name);
    let m = p::C2sCreateChar::create(
        &mut b,
        &p::C2sCreateCharArgs {
            name: Some(nm),
            gender,
            portrait,
            profession,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sCreateChar, m.as_union_value())
}

/// C2s `DeleteChar`: 删除角色 in the character lobby (CharSelect.cpp:305-311).
pub fn encode_delete_char(name: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let nm = b.create_string(name);
    let m = p::C2sDeleteChar::create(&mut b, &p::C2sDeleteCharArgs { name: Some(nm) });
    finish_c2s(b, p::AnyC2s::C2sDeleteChar, m.as_union_value())
}

/// `S2cDeleteCharResult`: the outcome of 删除角色.
pub(crate) fn delete_char_result(w: &p::S2cWrapper<'_>) -> crate::S2cKind {
    match w.msg_as_s2c_delete_char_result() {
        Some(result) => crate::S2cKind::DeleteCharResult {
            ok: result.ok(),
            reason: result.reason().unwrap_or("").to_string(),
            name: result.name().unwrap_or("").to_string(),
        },
        None => crate::S2cKind::Invalid("missing character deletion result".into()),
    }
}

/// The new map's exit markers; empty from legacy servers.
pub(crate) fn enter_map_portals(enter: &p::S2cEnterMap<'_>) -> Vec<Portal> {
    enter
        .portals()
        .map(|portals| {
            portals
                .iter()
                .map(|marker| Portal {
                    x: i64::from(marker.x()),
                    y: i64::from(marker.y()),
                    to: marker.to().unwrap_or("").to_owned(),
                })
                .collect()
        })
        .unwrap_or_default()
}
