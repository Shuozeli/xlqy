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
