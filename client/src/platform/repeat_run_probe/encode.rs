use xlqy_core::WorldSnapshot;

/// A debug-only way to send a second real C2sRun without ending the current
/// local walker route. The server still decides whether to accept and relay it.
pub(crate) fn encode_command(
    command: &str,
    debug_simulation: bool,
    world: &WorldSnapshot,
) -> Option<Vec<u8>> {
    if !debug_simulation || world.char.name.is_empty() || world.char.map.is_empty() {
        return None;
    }
    let mut parts = command.split_whitespace();
    if parts.next()? != "repeatrun" {
        return None;
    }
    let dest_x = parts.next()?.parse::<u16>().ok()?;
    let dest_y = parts.next()?.parse::<u16>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    let x = u16::try_from(world.char.x).ok()?;
    let y = u16::try_from(world.char.y).ok()?;
    let speed = u8::try_from(world.char.speed).ok()?;
    if !(1..=10).contains(&speed) {
        return None;
    }
    Some(xlqy_wire::encode_run(x, y, dest_x, dest_y, speed))
}
