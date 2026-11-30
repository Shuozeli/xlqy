use super::local_run_speed;
use crate::ui::WorldSnapshot;

fn state_update(speed: u8, mounted: bool) -> xlqy_wire::S2cKind {
    xlqy_wire::S2cKind::StateUpdate {
        life: 100,
        life_max: 100,
        mana: 100,
        mana_max: 100,
        thew: 100,
        thew_max: 100,
        dander: 0,
        dander_max: 100,
        level: 80,
        exp: 0,
        speed,
        mounted,
        dead: false,
        item_locked: false,
        asc_class: xlqy_core::world::AscensionClass::Third,
        asc_path: 0,
        profession: "道家".into(),
        on_sale: false,
        sale_ad: String::new(),
        status_effects: Vec::new(),
        control: Default::default(),
        manage_time_seconds: 0,
    }
}

#[test]
fn run_claims_the_speed_from_the_latest_server_state_update() {
    // Arrange: the client last held a stale slowed speed of 1.
    let mut world = WorldSnapshot::default();
    world.char.speed = 1;

    // Act: the server's 速度 correction (StateUpdate) restores speed 4.
    xlqy_wire::apply_s2c_to_world(&mut world, &state_update(4, false));

    // Assert
    assert_eq!(local_run_speed(Some(&world)), 4);
}

#[test]
fn run_claims_the_mounted_server_speed_not_a_local_default() {
    // Arrange
    let mut world = WorldSnapshot::default();

    // Act
    xlqy_wire::apply_s2c_to_world(&mut world, &state_update(9, true));

    // Assert
    assert_eq!(local_run_speed(Some(&world)), 9);
}

#[test]
fn run_before_any_world_uses_the_source_base_speed() {
    // Arrange
    let world: Option<&WorldSnapshot> = None;

    // Act
    let speed = local_run_speed(world);

    // Assert
    assert_eq!(speed, xlqy_core::SOURCE_BASE_SPEED);
}
