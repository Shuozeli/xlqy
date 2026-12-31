//! Where `map_policy.json` puts who travels to a map.

use super::near_refresh_traffic_tests::production_world;

/// Most maps are entered through a door at their edge, beside the portal
/// back; here the portal down lies on the way to everything.
#[test]
fn who_arrives_at_洞庭湖_does_not_fall_to_its_bottom() {
    // Arrange: a screen in every direction.
    const MAP: &str = "洞庭湖";
    let world = production_world(&[]);
    let [at_x, at_y] = crate::v3_config::current().policy_for_map(MAP).entrance;
    let around = (-15..=15).flat_map(|x| (-17..=17).map(move |y| (x * 64, y * 32)));

    // Act
    let portal = around.filter_map(|(x, y)| {
        let x = u16::try_from(at_x + x).ok()?;
        let y = u16::try_from(at_y + y).ok()?;
        world.data.passability.client_trap_script_at(MAP, x, y)
    });

    // Assert
    assert_eq!(portal.collect::<Vec<_>>(), Vec::<&str>::new());
}
