//! Wire & map-asset roundtrip tests for 「灵材秘境」 and timed secret-realm tickets.

use std::path::PathBuf;

use xlqy_core::v3_ui::V3ActionRequest;
use xlqy_wire::{decode_map_nav_digest, decode_v3_frame, encode_v3_action};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .expect("repo root")
}

#[test]
fn spirit_realm_nav_digest_decodes_and_entrance_is_passable() {
    let nav_dir = repo_root().join("data/maps/nav_digests");
    let mut found = None;
    for entry in std::fs::read_dir(&nav_dir).expect("read nav_digests") {
        let path = entry.expect("entry").path();
        if path.extension().and_then(|e| e.to_str()) != Some("fbs") {
            continue;
        }
        let bytes = std::fs::read(&path).expect("read fbs");
        let digest = decode_map_nav_digest(&bytes)
            .unwrap_or_else(|| panic!("invalid nav digest {}", path.display()));
        if digest.map == "灵材秘境" {
            found = Some((path, digest));
        }
    }
    let (_path, digest) = found.expect("灵材秘境 nav digest must exist in data/maps/nav_digests");
    assert_eq!((digest.columns, digest.rows), (200, 300));
    let grid = digest.obstacles.as_ref().expect("2-bit source obstacle grid");
    assert_eq!((grid.cols(), grid.rows()), (200, 300));
    assert!(grid.is_passable(6400, 4800, false), "entrance (6400,4800) must be passable");
}

#[test]
fn timed_secret_realm_action_encodes_param_u64_and_state_decodes() {
    use xlqy_wire::proto::wrapper::xlqy3::proto as p;

    let frame = encode_v3_action(&V3ActionRequest::SecretRealmTravelTimed {
        id: "spirit_material_realm".into(),
        minutes: 120,
    });
    let wrap = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frame).expect("C2sWrapper");
    let act = wrap.msg_as_c2s_v3_action().expect("C2sV3Action");
    assert_eq!(act.action(), p::V3ActionKind::SecretRealmTravel);
    assert_eq!(act.param_str(), Some("spirit_material_realm"));
    assert_eq!(act.param_u64(), 120);

    // Build a synthetic S2cV3State with timed_tiers & active_timed_realm HUD fields.
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let t_lbl = b.create_string("1小时");
    let tier = p::V3TimedRealmTier::create(
        &mut b,
        &p::V3TimedRealmTierArgs {
            minutes: 60,
            fee: 50_000,
            label: Some(t_lbl),
        },
    );
    let tiers = b.create_vector(&[tier]);
    let oid = b.create_string("spirit_material_realm");
    let olbl = b.create_string("灵材秘境（全系采集·允许PK）");
    let omap = b.create_string("灵材秘境");
    let opt = p::V3RealmOption::create(
        &mut b,
        &p::V3RealmOptionArgs {
            id: Some(oid),
            label: Some(olbl),
            map_name: Some(omap),
            entry_fee: 30_000,
            timed_tiers: Some(tiers),
            active_remaining_secs: 3_540,
        },
    );
    let opts = b.create_vector(&[opt]);
    let active_map = b.create_string("灵材秘境");
    let body = p::S2cV3State::create(
        &mut b,
        &p::S2cV3StateArgs {
            ok: true,
            realm_options: Some(opts),
            active_timed_realm_map: Some(active_map),
            active_timed_realm_remaining_secs: 3_540,
            ..Default::default()
        },
    );
    let s2c = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cV3State,
            msg: Some(body.as_union_value()),
        },
    );
    b.finish_size_prefixed(s2c, None);
    let decoded = decode_v3_frame(b.finished_data()).expect("decode_v3_frame");
    assert_eq!(decoded.active_timed_realm_map, "灵材秘境");
    assert_eq!(decoded.active_timed_realm_remaining_secs, 3_540);
    assert_eq!(decoded.realm_options.len(), 1);
    assert_eq!(decoded.realm_options[0].timed_tiers.len(), 1);
    assert_eq!(decoded.realm_options[0].timed_tiers[0].minutes, 60);
    assert_eq!(decoded.realm_options[0].active_remaining_secs, 3_540);
}
