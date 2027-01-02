//! Alt+left-click jump (`NM_SPC_JUMP`).
//!
//! Source rules, client `KmNpc::DoJump` (blade2 KmNpc.cpp:416-475): no jump
//! while transformed or mounted (`m_Cloth/m_Mount > 255`), rooted
//! (`EFFECT_FIXUP`) or stunned (`EFFECT_FAINT`); only from Stand/Run; the
//! landing point and the straight path (`CheckObst`, every 8 units: map
//! obstacle or trap) must be clear; `sqrt(dx² + 4·dy²) <= 500`; 体力 must
//! cover `dist / 10`. Server `RecvSpcJump` (GameMain.cpp:1806-1833) repeats
//! the distance and stamina checks, deducts the stamina, enters NPC_JUMP and
//! rebroadcasts. It does not teleport and grants no invulnerability: the
//! position only moves through the following `NM_SPC_POS` checkpoints, so a
//! queued monster hit whose snapshot the jumper has left misses.
//!
//! The source client alone enforced the 3 s repeat timer (`m_JumpTimer = 75`
//! ticks). This server also enforces it, and bounds the flight: checkpoints
//! must lie on the `from -> to` line, never pass the landing point and arrive
//! before a two-second deadline, after which the jumper stands. Both are
//! intentional anti-cheat additions.

use crate::session::{Out, Outgoing};
use std::time::{Duration, Instant};

use anyhow::Result;
use xlqy3_shared::{
    jump::{source_distance, JumpFlight},
    models::{EntityState, PlayerState, S2cMsg},
};

use crate::effects::{TIMER_FAINT, TIMER_FIXUP};
use crate::passability::CollisionClass;
use crate::world::{SharedWorld, World};

/// `DoJump`/`RecvSpcJump`: `if (Dt > 500) return`.
pub(crate) const MAX_DISTANCE: i32 = 500;
/// `GpSpc->m_JumpTimer = 75` ticks of 40 ms (`间隔 3秒`).
pub(crate) const COOLDOWN: Duration = Duration::from_secs(3);
/// The source flight is 10 frames of 80 ms. A slow frame or a late packet
/// must not cancel a jump half way, so checkpoints may arrive for two seconds.
pub(crate) const FLIGHT_DEADLINE: Duration = Duration::from_secs(2);
/// A flight whose landing has been reported stands this much earlier.
const LANDED_EARLY: Duration = Duration::from_secs(1);
/// Rounding of the source `Frame * (Dt / 8) * Cos / 1000` arc positions.
const LINE_TOLERANCE: f64 = 8.0;
/// `CheckObst` samples the straight path every 8 units.
const PATH_STEP: i32 = 8;

/// Why a jump request was refused. Only `Stamina` has source text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rejection {
    Dead,
    State,
    Mounted,
    Transformed,
    Rooted,
    Stunned,
    Cooldown,
    TooFar,
    StartTooFar,
    Stamina,
    Blocked,
}

impl Rejection {
    /// `GpSpc->SendSysMsg("体力不足")`; the other refusals are silent.
    pub(crate) fn system_text(self) -> Option<&'static str> {
        (self == Self::Stamina).then_some(xlqy3_shared::tr!("体力不足"))
    }
}

fn blocks_path(world: &World, map: &str, x: i32, y: i32) -> bool {
    let (Ok(x), Ok(y)) = (u16::try_from(x), u16::try_from(y)) else {
        return true;
    };
    // An unknown map reports MapObstacle: fail closed.
    let obstacle = world.data.passability.collision_at(map, x, y) == CollisionClass::MapObstacle;
    obstacle || world.data.source_portals.trap_at(map, x, y).is_some()
}

/// `GpMap->m_MapObst.GetObst(X, Y)` plus `CheckObst(Dt)` from `start`.
fn path_blocked(world: &World, map: &str, start: (u16, u16), dest: (u16, u16)) -> bool {
    if world.data.passability.collision_at(map, dest.0, dest.1) != CollisionClass::Passable {
        return true;
    }
    // OnJump stops short of the cursor. Require an on-foot exit at the
    // actual landing, but keep jumps out of isolated cells possible.
    let (x, y) = xlqy3_shared::jump::source_landing(start, dest);
    if !world.data.passability.is_open_point(map, x, y, false, 2)
        || world.data.source_portals.trap_at(map, x, y).is_some()
    {
        return true;
    }
    let dx = i32::from(dest.0) - i32::from(start.0);
    let dy = i32::from(dest.1) - i32::from(start.1);
    let distance = source_distance(dx, dy).max(1);
    let (cos_x, cos_y) = (dx * 1000 / distance, dy * 1000 / distance);
    (0..distance).step_by(PATH_STEP as usize).any(|i| {
        let x = i32::from(start.0) + i * cos_x / 1000;
        let y = i32::from(start.1) + i * cos_y / 1000;
        blocks_path(world, map, x, y)
    })
}

/// Validate a jump request against the source rules plus the server
/// cooldown. `start` is the client's frame position, accepted only within
/// one checkpoint step of the authoritative position.
pub(crate) fn validate(
    player: &PlayerState,
    world: &World,
    start: (u16, u16),
    dest: (u16, u16),
    now: Instant,
) -> std::result::Result<i32, Rejection> {
    if player.dead || player.entity_state == EntityState::Dead {
        return Err(Rejection::Dead);
    }
    if !matches!(
        player.entity_state,
        EntityState::Stand | EntityState::Run | EntityState::Unspecified
    ) {
        return Err(Rejection::State);
    }
    if player.is_body_transformed() {
        return Err(Rejection::Transformed);
    }
    if player.is_mounted() {
        return Err(Rejection::Mounted);
    }
    if player.effects.timers[TIMER_FIXUP] > 0 {
        return Err(Rejection::Rooted);
    }
    if player.effects.timers[TIMER_FAINT] > 0 {
        return Err(Rejection::Stunned);
    }
    if player.jump.cooldown_until.is_some_and(|until| now < until) {
        return Err(Rejection::Cooldown);
    }
    if player.x.abs_diff(start.0) > crate::movement::SOURCE_CHECKPOINT_MAX_X
        || player.y.abs_diff(start.1) > crate::movement::SOURCE_CHECKPOINT_MAX_Y
    {
        return Err(Rejection::StartTooFar);
    }
    // RecvSpcJump measures from the server's own m_X/m_Y.
    let distance = source_distance(
        i32::from(player.x) - i32::from(dest.0),
        i32::from(player.y) - i32::from(dest.1),
    );
    let client_distance = source_distance(
        i32::from(start.0) - i32::from(dest.0),
        i32::from(start.1) - i32::from(dest.1),
    );
    if distance > MAX_DISTANCE || client_distance > MAX_DISTANCE || client_distance <= 0 {
        return Err(Rejection::TooFar);
    }
    if distance / 10 > player.thew {
        return Err(Rejection::Stamina);
    }
    if path_blocked(world, &player.map, start, dest) {
        return Err(Rejection::Blocked);
    }
    Ok(distance)
}

/// Enter NPC_JUMP after a successful [`validate`]: deduct 体力, clear the
/// 准备使用 item timer, start the cooldown and the flight deadline. The
/// position is unchanged (`//Spc->m_X = p->DestX;` is commented out).
pub(crate) fn begin(
    player: &mut PlayerState,
    start: (u16, u16),
    dest: (u16, u16),
    distance: i32,
    now: Instant,
) {
    super::clear_basic_attack(player);
    player.thew = (player.thew - distance / 10).max(0);
    player.pending_item_use = None;
    player.entity_state = EntityState::Jump;
    player.appearance_action = 0;
    player.move_running = false;
    player.move_stopped_route_checkpoint = None;
    // A rejected flight checkpoint returns to the take-off position.
    player.move_run_start_x = player.x;
    player.move_run_start_y = player.y;
    player.move_direction = crate::movement::source_direction_from_vector(
        i32::from(dest.0) - i32::from(start.0),
        i32::from(dest.1) - i32::from(start.1),
    );
    player.jump.cooldown_until = now.checked_add(COOLDOWN);
    player.jump.flight = Some(JumpFlight {
        from: start,
        to: dest,
        distance,
        progress: 0,
        deadline: now.checked_add(FLIGHT_DEADLINE).unwrap_or(now),
    });
}

/// Straight-line length of the flight, raw units.
fn flight_length(flight: &JumpFlight) -> f64 {
    (f64::from(flight.to.0) - f64::from(flight.from.0))
        .hypot(f64::from(flight.to.1) - f64::from(flight.from.1))
}

/// Projection of `point` on the flight line: (along, across), raw units.
fn line_offsets(flight: &JumpFlight, point: (u16, u16)) -> (f64, f64) {
    let tx = f64::from(flight.to.0) - f64::from(flight.from.0);
    let ty = f64::from(flight.to.1) - f64::from(flight.from.1);
    let px = f64::from(point.0) - f64::from(flight.from.0);
    let py = f64::from(point.1) - f64::from(flight.from.1);
    let length = flight_length(flight).max(1.0);
    (
        (px * tx + py * ty) / length,
        (px * ty - py * tx).abs() / length,
    )
}

/// Why an in-flight checkpoint was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CheckpointRejection {
    TooFar,
    Late,
    OffLine,
    Backwards,
    PastLanding,
}

/// Validate one `NM_SPC_POS` while in NPC_JUMP and record its progress.
pub(crate) fn accept_checkpoint(
    player: &mut PlayerState,
    point: (u16, u16),
    now: Instant,
) -> std::result::Result<(), CheckpointRejection> {
    let Some(flight) = player.jump.flight.as_mut() else {
        return Err(CheckpointRejection::Late);
    };
    if now > flight.deadline {
        return Err(CheckpointRejection::Late);
    }
    // RecvSpcPos 瞬移检测 still applies to every jump checkpoint.
    if player.x.abs_diff(point.0) > crate::movement::SOURCE_CHECKPOINT_MAX_X
        || player.y.abs_diff(point.1) > crate::movement::SOURCE_CHECKPOINT_MAX_Y
    {
        return Err(CheckpointRejection::TooFar);
    }
    let (along, across) = line_offsets(flight, point);
    if across > LINE_TOLERANCE {
        return Err(CheckpointRejection::OffLine);
    }
    if along > flight_length(flight) + LINE_TOLERANCE {
        return Err(CheckpointRejection::PastLanding);
    }
    if along + LINE_TOLERANCE < f64::from(flight.progress) {
        return Err(CheckpointRejection::Backwards);
    }
    flight.progress = flight.progress.max(along.max(0.0) as i32);
    Ok(())
}

/// Leave NPC_JUMP once the flight deadline has passed (source `OnJump`
/// frame 0 → `ChangeState(NPC_STAND)`, which sends nothing). Returns the
/// owner correction when the server never saw the landing checkpoint.
fn expire(
    player: &mut PlayerState,
    now: Instant,
    map: &crate::passability::PassabilityMap,
) -> Option<S2cMsg> {
    if player.entity_state != EntityState::Jump {
        player.jump.flight = None;
        return None;
    }
    let flight = player.jump.flight?;
    let landing = xlqy3_shared::jump::source_landing(flight.from, flight.to);
    let landed = line_offsets(&flight, (player.x, player.y)).0
        >= line_offsets(&flight, landing).0 - LINE_TOLERANCE;
    let overdue = now > flight.deadline || (landed && now + LANDED_EARLY > flight.deadline);
    if !overdue {
        return None;
    }
    let restored = restore_interrupted_jump(player, map);
    player.jump.flight = None;
    player.entity_state = EntityState::Stand;
    crate::movement::stand(player, player.move_direction);
    (restored || !landed).then(|| S2cMsg::MoveResult {
        x: player.x,
        y: player.y,
        accepted: false,
    })
}

fn sync_online(player: &PlayerState, world: &mut World) {
    if let Some(online) = world.online.get_mut(&player.name) {
        online.x = player.x;
        online.y = player.y;
        online.thew = player.thew;
        online.entity_state = player.entity_state;
        online.appearance_action = player.appearance_action;
        online.pending_item_use = player.pending_item_use.clone();
        online.move_running = player.move_running;
        online.move_direction = player.move_direction;
        online.move_run_start_x = player.move_run_start_x;
        online.move_run_start_y = player.move_run_start_y;
        online.jump = player.jump.clone();
    }
}

/// `RecvSpcJump`: validate, enter NPC_JUMP and broadcast to nearby players.
/// A refusal sends the owner back to the authoritative position so its
/// predicted arc stops (and the source text where the client has one).
pub(crate) fn handle_request_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    writer: &mut Out,
    start: (u16, u16),
    dest: (u16, u16),
    now: Instant,
) -> Result<()> {
    let w = &mut *world;
    let decision = validate(player, &w, start, dest, now);
    let distance = match decision {
        Ok(distance) => distance,
        Err(rejection) => {
            tracing::info!(
                player = %player.name,
                map = %player.map,
                ?rejection,
                ?start,
                ?dest,
                held = ?(player.x, player.y),
                state = ?player.entity_state,
                "Refused jump"
            );
            if let Some(text) = rejection.system_text() {
                send_frame(writer, &system_chat(text))?;
            }
            // The owner predicted the take-off and now stands where the
            // server is (parity M1): a running jumper must not keep running.
            if player.entity_state == EntityState::Run {
                stand_and_broadcast_in(player, world);
            }
            return send_frame(
                writer,
                &S2cMsg::MoveResult {
                    x: player.x,
                    y: player.y,
                    accepted: false,
                },
            );
        }
    };
    begin(player, start, dest, distance, now);
    sync_online(player, &mut *w);
    if let Some(map) = w.maps.get(&player.map) {
        map.broadcast(S2cMsg::PlayerJump {
            entity_id: crate::world::player_entity_id(&player.name),
            from_x: start.0,
            from_y: start.1,
            to_x: dest.0,
            to_y: dest.1,
        });
    }
    let update = super::state_update_with(player, &world.data);
    send_frame(writer, &update)
}

/// Refuse an in-flight checkpoint like a source correction followed by the
/// client's DoStand (parity M1): return to the last accepted position, stand,
/// broadcast the Stand and tell the owner.
pub(crate) async fn reject_checkpoint(
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    point: (u16, u16),
    rejection: CheckpointRejection,
) -> Result<()> {
    let mut job_out = Out::new();
    let result = crate::session::world_job::run(world, player, |job_world, job_player| {
        crate::session::world_job::with_player(job_world, job_player, |job_world, player| {
            let writer = &mut job_out;
            reject_checkpoint_in(player, job_world, writer, point, rejection)
        })
    })
    .await;
    writer.append(&mut job_out);
    result
}

/// [`reject_checkpoint`] on the world itself (inside a world job).
pub(crate) fn reject_checkpoint_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    writer: &mut Out,
    point: (u16, u16),
    rejection: CheckpointRejection,
) -> Result<()> {
    tracing::info!(player = %player.name, map = %player.map, ?point, ?rejection, "Rejected jump checkpoint");
    stand_and_broadcast_in(player, world);
    send_frame(
        writer,
        &S2cMsg::MoveResult {
            x: player.x,
            y: player.y,
            accepted: false,
        },
    )
}

// The last acknowledged checkpoint may still be mid-air over water.
// On interruption fall back to takeoff, never advance to an unreported point.
pub(super) fn restore_interrupted_jump(
    player: &mut PlayerState,
    map: &crate::passability::PassabilityMap,
) -> bool {
    if player.jump.flight.is_none() || map.is_open_point(&player.map, player.x, player.y, false, 2) {
        return false;
    }
    crate::movement::rollback_to_run_start(player);
    true
}

/// Stand at the authoritative position and tell the map, like the source
/// client's DoStand after a correction.
fn stand_and_broadcast_in(player: &mut PlayerState, world: &mut crate::world::World) {
    restore_interrupted_jump(player, &world.data.passability);
    player.jump.flight = None;
    super::enter_stand_state_in(player, world, player.move_direction);
    let w = &mut *world;
    sync_online(player, &mut *w);
    if let Some(map) = w.maps.get(&player.map) {
        map.broadcast(S2cMsg::PlayerStand {
            id: crate::world::player_entity_id(&player.name),
            x: player.x,
            y: player.y,
            direction: player.move_direction,
            appearance_action: 0,
            contact_name: String::new(),
        });
    }
}

/// Loop hook: end an overdue flight and mirror it to the online record.
pub(crate) async fn expire_overdue(
    player: &mut PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
) -> Result<()> {
    if player.jump.flight.is_none() {
        return Ok(());
    }
    let mut job_out = Out::new();
    let result = crate::session::world_job::run(world, player, |job_world, job_player| {
        crate::session::world_job::with_player(job_world, job_player, |job_world, player| {
            let writer = &mut job_out;
            expire_overdue_in(player, job_world, writer)
        })
    })
    .await;
    writer.append(&mut job_out);
    result
}

/// [`expire_overdue`] on the world itself (inside a world job).
pub(crate) fn expire_overdue_in(
    player: &mut PlayerState,
    world: &mut crate::world::World,
    writer: &mut Out,
) -> Result<()> {
    if player.jump.flight.is_none() {
        return Ok(());
    }
    let now = world.simulation_clock.now();
    let was_jumping = player.entity_state == EntityState::Jump;
    let correction = expire(player, now, &world.data.passability);
    if was_jumping && player.entity_state != EntityState::Jump {
        sync_online(player, &mut *world);
    }
    match correction {
        Some(message) => send_frame(writer, &message),
        None => Ok(()),
    }
}

fn system_chat(text: &str) -> S2cMsg {
    xlqy3_shared::chat_channel::refusal(text)
}

fn send_frame(writer: &mut Out, message: &S2cMsg) -> Result<()> {
    writer.push(Outgoing::Message(message.clone()));
    Ok(())
}

#[cfg(test)]
mod tests;
