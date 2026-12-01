//! The hero the server repaired into a pocket of 杭州城 (found on the Pixel
//! 10a): (6496,8432) is passable, but its only on-foot exit is the cell of a
//! standing actor (铁铺掌柜 at (6587,8428)), so the source FindPath finds no
//! way out. The stick and taps used to send nothing and say nothing; now
//! the HUD is told 无法到达. Real 杭州城 obstacle grid.

use xlqy_wire::proto::wrapper::xlqy3::proto as p;

use super::*;
use crate::testing::Combat;

const POCKET: (i32, i32) = (6_496, 8_432);
const EXIT_ACTOR: (&str, i32, i32) = ("铁铺掌柜", 6_587, 8_428);

/// The real 杭州城 obstacle grid, from the original map frame in `assets/`;
/// `None` when the open-source tree has no `assets/` (the tests then skip),
/// unless `XLQY_REQUIRE_PRIVATE_INPUTS=1`.
fn hangzhou_digest() -> Option<Vec<u8>> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../assets/maps/67aa247b.fbs"
    );
    if !std::path::Path::new(path).exists()
        && std::env::var("XLQY_REQUIRE_PRIVATE_INPUTS").as_deref() != Ok("1")
    {
        eprintln!("skipped: assets/maps/67aa247b.fbs (杭州城) is not checked out");
        return None;
    }
    let frame = std::fs::read(path).expect("杭州城 map frame");
    let xlqy_wire::S2cKind::MapResource(resource) = xlqy_wire::decode_s2c(&frame) else {
        panic!("67aa247b.fbs is not a map resource");
    };
    assert_eq!(resource.map, "杭州城");
    let digest = xlqy_core::MapNavDigest::from_resource(&resource).expect("digest");
    Some(xlqy_wire::encode_map_nav_digest(&digest))
}

fn hero_in_the_pocket(actors: &[(&'static str, i32, i32)]) -> Option<crate::WebClient> {
    let digest = hangzhou_digest()?;
    let world = Combat {
        at: POCKET,
        monsters: actors,
        ..combat(&[], &[])
    };
    let mut client = hero_world(&world);
    client.on_map_digest(&digest);
    Some(client)
}

fn no_path_notices(client: &crate::WebClient) -> usize {
    client
        .game()
        .hero()
        .notices()
        .filter(|notice| notice.reason == "no-path")
        .count()
}

#[test]
fn a_sealed_in_stick_says_it_cannot_get_out() {
    // Arrange
    let Some(mut client) = hero_in_the_pocket(&[EXIT_ACTOR]) else {
        return;
    };

    // Act: hold the stick east (toward the occupied exit) for 1.5 s.
    let frames = hold(&mut client, 1_500, |_| (1.0, 0.0));

    // Assert: no Run (the source FindPath has no way), one 无法到达.
    let kinds = kinds(&frames);
    assert!(!kinds.contains(&p::AnyC2s::C2sRun), "{kinds:?}");
    assert_eq!(no_path_notices(&client), 1);
}

#[test]
fn a_sealed_in_tap_says_it_cannot_get_out() {
    // Arrange
    let Some(mut client) = hero_in_the_pocket(&[EXIT_ACTOR]) else {
        return;
    };

    // Act
    client.tap_world(6_900.0, 8_432.0);
    let frames = run(&mut client, 0, 300);

    // Assert
    assert!(!kinds(&frames).contains(&p::AnyC2s::C2sRun));
    assert_eq!(no_path_notices(&client), 1);
}

#[test]
fn the_same_spot_with_the_exit_free_walks_out() {
    // Arrange
    let Some(mut client) = hero_in_the_pocket(&[]) else {
        return;
    };

    // Act
    let frames = hold(&mut client, 1_000, |_| (1.0, 0.0));

    // Assert
    assert!(kinds(&frames).contains(&p::AnyC2s::C2sRun));
    assert_eq!(no_path_notices(&client), 0);
}
