use super::encode_command;
use xlqy_core::WorldSnapshot;

fn ready_world() -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.name = "甲".into();
    world.char.map = "杭州城".into();
    world.char.x = 8142;
    world.char.y = 7777;
    world.char.speed = 6;
    world
}

#[test]
fn debug_repeat_run_uses_the_real_flatbuffers_packet() {
    // Arrange
    let world = ready_world();

    // Act
    let packet = encode_command("repeatrun 8256 7872", true, &world);

    // Assert
    assert_eq!(
        packet,
        Some(xlqy_wire::encode_run(8142, 7777, 8256, 7872, 6))
    );
}

#[test]
fn production_mode_cannot_encode_the_repeat_run_probe() {
    // Arrange
    let world = ready_world();

    // Act
    let packet = encode_command("repeatrun 8256 7872", false, &world);

    // Assert
    assert!(packet.is_none());
}

#[test]
fn malformed_or_unready_probe_never_invents_a_packet() {
    // Arrange
    let ready = ready_world();
    let mut unready = ready_world();
    unready.char.speed = 0;

    // Act
    let malformed = [
        "repeatrun 8256",
        "repeatrun -1 7872",
        "repeatrun 70000 7872",
        "repeatrun 8256 7872 extra",
        "walk 8256 7872",
    ]
    .map(|command| encode_command(command, true, &ready));
    let invalid_speed = encode_command("repeatrun 8256 7872", true, &unready);

    // Assert
    assert!(malformed.iter().all(Option::is_none));
    assert!(invalid_speed.is_none());
}
