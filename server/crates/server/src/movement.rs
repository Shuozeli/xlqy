//! Source-style player movement checkpoint pacing.
//!
//! The Windows client emits `NM_SPC_POS` when it reaches a path waypoint.
//! The server accepts at most the authoritative character speed's worth of
//! those checkpoints between its one-second timer resets. The selected
//! `GameServer.inc` adds no tolerance (`最小移动速度=0`).

use std::time::{Duration, Instant};

use xlqy3_shared::models::{EntityState, PlayerState, RunAllowance, StoppedRouteCheckpoint};

pub const SOURCE_MOVE_WINDOW: Duration = Duration::from_secs(1);
pub const SOURCE_CHECKPOINT_MAX_X: u16 = 128;
pub const SOURCE_CHECKPOINT_MAX_Y: u16 = 64;
pub const SOURCE_MAX_SPEED: u8 = 10;

/// Current source movement allowance, including a transient skill speed state
/// without mutating the durable equipment-derived base speed.
pub fn authoritative_speed(player: &PlayerState) -> u8 {
    crate::effects::effective_player_speed(player)
}

/// Source `RecvSpcPos` result before the server's additional collision check.
/// Inactive positions are silently ignored; both rollback variants require
/// sending the latest Run start back to the owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceCheckpointDecision {
    Ignored,
    RollbackTooFar,
    RollbackTooFast,
    Accepted,
}

/// Validate one position checkpoint without mutating the player or the world.
/// `move_checkpoints` must already reflect the current shared one-second timer
/// interval; the caller owns timer advancement, rollback, passability, and
/// incrementing the counter only after an accepted checkpoint is applied.
#[cfg(test)]
#[must_use]
pub fn source_checkpoint_decision(
    player: &PlayerState,
    dest_x: u16,
    dest_y: u16,
) -> SourceCheckpointDecision {
    source_checkpoint_decision_from(player, (player.x, player.y), dest_x, dest_y)
}

/// Variant for Assistant-owned routes: the Web actor can be between source
/// Pos packets, so its rendered coordinate is not the server's prior Pos.
#[must_use]
pub fn source_checkpoint_decision_from(
    player: &PlayerState,
    origin: (u16, u16),
    dest_x: u16,
    dest_y: u16,
) -> SourceCheckpointDecision {
    if player.dead || player.entity_state == EntityState::Dead {
        return SourceCheckpointDecision::Ignored;
    }
    let running = matches!(
        player.entity_state,
        EntityState::Run | EntityState::MountedRun
    );
    if !running && player.entity_state != EntityState::Jump {
        return SourceCheckpointDecision::Ignored;
    }
    if origin.0.abs_diff(dest_x) > SOURCE_CHECKPOINT_MAX_X
        || origin.1.abs_diff(dest_y) > SOURCE_CHECKPOINT_MAX_Y
    {
        return SourceCheckpointDecision::RollbackTooFar;
    }
    if running && player.move_checkpoints >= authoritative_speed(player) {
        return SourceCheckpointDecision::RollbackTooFast;
    }
    SourceCheckpointDecision::Accepted
}

/// A run's allowance is saved up for at most this long. A connection that
/// stalled for that time still delivers every step it made meanwhile.
const RUN_ALLOWANCE_SECS: f32 = 10.0;
/// What even a rooted player may use: the steps already on their way.
const MIN_RUN_ALLOWANCE_CELLS: f32 = 2.0;

/// A step's length in 64x32 map cells.
fn cells_between(from: (u16, u16), to: (u16, u16)) -> f32 {
    let x = f32::from(from.0.abs_diff(to.0)) / 64.0;
    let y = f32::from(from.1.abs_diff(to.1)) / 32.0;
    x.max(y)
}

/// The cells `player` may still run at `now`. The original server accepts as
/// many cells a second as the character's speed, about a third more than it
/// really walks. Counting distance over time instead of packets in a second
/// keeps that limit without pulling back a player whose packets come late.
fn run_allowance(player: &PlayerState, now: Instant) -> f32 {
    let speed = f32::from(authoritative_speed(player));
    let most = (speed * RUN_ALLOWANCE_SECS).max(MIN_RUN_ALLOWANCE_CELLS);
    let Some(at) = player.run_allowance.at else {
        return most;
    };
    let elapsed = now.saturating_duration_since(at).as_secs_f32();
    (player.run_allowance.cells + elapsed * speed).min(most)
}

/// Judge a position a client reports, against `origin`, the last one the
/// server accepted.
#[must_use]
pub fn client_position_decision(
    player: &PlayerState,
    origin: (u16, u16),
    dest: (u16, u16),
    now: Instant,
) -> SourceCheckpointDecision {
    let source = source_checkpoint_decision_from(player, origin, dest.0, dest.1);
    if source == SourceCheckpointDecision::Ignored || player.entity_state == EntityState::Jump {
        return source;
    }
    if cells_between(origin, dest) > run_allowance(player, now) {
        return SourceCheckpointDecision::RollbackTooFast;
    }
    SourceCheckpointDecision::Accepted
}

/// Spend the allowance of an accepted step.
pub fn spend_run_allowance(
    player: &mut PlayerState,
    origin: (u16, u16),
    dest: (u16, u16),
    now: Instant,
) {
    let left = run_allowance(player, now) - cells_between(origin, dest);
    player.run_allowance = RunAllowance {
        cells: left.max(0.0),
        at: Some(now),
    };
}

/// Original eight-way direction thresholds (`0=south`, then clockwise).
pub fn source_direction_from_vector(dx: i32, dy: i32) -> u8 {
    if dx == 0 {
        return if dy >= 0 { 0 } else { 4 };
    }
    if dy == 0 {
        return if dx >= 0 { 6 } else { 2 };
    }
    let tangent = ((i64::from(dy) * 1_000) / i64::from(dx)).unsigned_abs();
    if tangent >= 1_207 {
        return if dy > 0 { 0 } else { 4 };
    }
    if tangent >= 207 {
        return if dx > 0 {
            if dy > 0 {
                7
            } else {
                5
            }
        } else if dy > 0 {
            1
        } else {
            3
        };
    }
    if dx > 0 {
        6
    } else {
        2
    }
}

/// Outcome of a client Run, following source `RecvSpcRun`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunStart {
    /// The run began; the server is in Run state with a rollback origin.
    Started,
    /// A stall owner cannot move. Source returns without any reply.
    OnSale,
    /// The run began, at the server's speed: the client claimed another one,
    /// usually because its speed just changed, and must be told. The source
    /// server refused such a Run. The client ran on all the same, and every
    /// position it sent was ignored until it was pulled back.
    StartedAtServerSpeed,
    /// Inside a released skill's final frames. The source client ignores
    /// ground clicks then (施法最后一秒不能取消), so it never sends this Run.
    Casting,
}

/// Accept a Windows-style Run intent and record the server-owned rollback
/// origin. The client-reported x/y remain presentation data and are never
/// trusted as movement authority. A Run during skill preparation is
/// accepted and cancels the cast; callers expire a finished release tail
/// first, so only the real release window reports `Casting`.
pub fn begin_run(player: &mut PlayerState, claimed_speed: u8) -> RunStart {
    if player.on_sale {
        return RunStart::OnSale;
    }
    if player.entity_state == xlqy3_shared::models::EntityState::Magic
        && player.pending_skill_cast.is_none()
    {
        return RunStart::Casting;
    }

    let (start_x, start_y) = source_server_position(player);
    player.move_stopped_route_checkpoint = None;
    player.move_running = true;
    player.move_run_start_x = start_x;
    player.move_run_start_y = start_y;
    if claimed_speed == authoritative_speed(player) && claimed_speed <= SOURCE_MAX_SPEED {
        RunStart::Started
    } else {
        RunStart::StartedAtServerSpeed
    }
}

/// Server m_X/Y after an Assistant route has stopped but before another Run.
/// A relocation or map change invalidates the carried source position.
pub fn source_server_position(player: &PlayerState) -> (u16, u16) {
    player
        .move_stopped_route_checkpoint
        .as_ref()
        .filter(|checkpoint| {
            checkpoint.map_id == player.map && checkpoint.presented_position == (player.x, player.y)
        })
        .map(|checkpoint| checkpoint.accepted_position)
        .unwrap_or((player.x, player.y))
}

/// Preserve m_X/Y when a route is removed before its next waypoint Pos.
pub fn retain_stopped_route_checkpoint(
    player: &mut PlayerState,
    route_map_id: &str,
    accepted_position: (u16, u16),
) {
    player.move_stopped_route_checkpoint = (player.map == route_map_id
        && accepted_position != (player.x, player.y))
        .then(|| StoppedRouteCheckpoint {
            map_id: player.map.clone(),
            presented_position: (player.x, player.y),
            accepted_position,
        });
}

/// End the current run in the source Stand state.
pub fn stand(player: &mut PlayerState, direction: u8) {
    player.move_running = false;
    player.move_direction = direction % 8;
}

/// Restore the authoritative position recorded by the latest accepted Run.
pub fn rollback_to_run_start(player: &mut PlayerState) -> (u16, u16) {
    player.move_stopped_route_checkpoint = None;
    player.x = player.move_run_start_x;
    player.y = player.move_run_start_y;
    (player.x, player.y)
}

/// Advance the connection-local counter to the current server-global periodic
/// interval. Connection setup anchors `move_window_started` to the shared
/// world epoch; an idle player does not acquire a private first-move window.
pub fn refresh_checkpoint_window(player: &mut PlayerState, now: Instant) {
    match player.move_window_started {
        None => {
            // Production sessions initialize against World's global epoch.
            // This fallback keeps isolated callers safe and deterministic.
            player.move_window_started = Some(now);
            player.move_checkpoints = 0;
        }
        Some(started) => match now.checked_duration_since(started) {
            None => {
                player.move_window_started = Some(now);
                player.move_checkpoints = 0;
            }
            Some(elapsed) if elapsed >= SOURCE_MOVE_WINDOW => {
                // Advance by whole periodic ticks instead of anchoring the
                // next interval to this checkpoint's arrival time.
                let elapsed_ticks = elapsed.as_secs();
                player.move_window_started = started
                    .checked_add(Duration::from_secs(elapsed_ticks))
                    .or(Some(now));
                player.move_checkpoints = 0;
            }
            Some(_) => {}
        },
    }
}

/// Is another source Run checkpoint within the current one-second budget?
#[cfg(test)]
pub fn allows_checkpoint(player: &mut PlayerState, now: Instant) -> bool {
    refresh_checkpoint_window(player, now);
    player.move_checkpoints < authoritative_speed(player)
}

/// Count only checkpoints that also passed the server collision traversal.
pub fn record_checkpoint(player: &mut PlayerState) {
    player.move_stopped_route_checkpoint = None;
    player.move_checkpoints = player.move_checkpoints.saturating_add(1);
}

fn global_window_start(epoch: Instant, now: Instant) -> Instant {
    let Some(elapsed) = now.checked_duration_since(epoch) else {
        return now;
    };
    epoch
        .checked_add(Duration::from_secs(elapsed.as_secs()))
        .unwrap_or(now)
}

/// Next boundary of the source server's shared one-second periodic timer.
/// Player effects and movement counters are advanced by the same global timer,
/// rather than by one private interval starting at each connection time.
pub fn next_global_timer_boundary(epoch: Instant, now: Instant) -> Instant {
    let Some(elapsed) = now.checked_duration_since(epoch) else {
        return now.checked_add(SOURCE_MOVE_WINDOW).unwrap_or(now);
    };
    epoch
        .checked_add(Duration::from_secs(elapsed.as_secs().saturating_add(1)))
        .or_else(|| now.checked_add(SOURCE_MOVE_WINDOW))
        .unwrap_or(now)
}

/// Initialize a new connection's counter inside the current server-global
/// periodic interval. A newly connected source player starts with zero checks
/// even if the next global tick is less than one second away.
pub fn reset_checkpoint_window(player: &mut PlayerState, global_epoch: Instant, now: Instant) {
    player.move_window_started = Some(global_window_start(global_epoch, now));
    player.move_checkpoints = 0;
}

/// End run authority without changing the global-tick checkpoint count.
/// Source portal transitions keep the same `m_Check[7]` until the next tick.
pub fn reset_run(player: &mut PlayerState) {
    player.move_stopped_route_checkpoint = None;
    player.move_running = false;
    player.move_run_start_x = player.x;
    player.move_run_start_y = player.y;
}

/// A new connection cannot inherit movement counters or an active Run.
pub fn reset_runtime(player: &mut PlayerState, global_epoch: Instant, now: Instant) {
    reset_checkpoint_window(player, global_epoch, now);
    reset_run(player);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn accept(player: &mut PlayerState, now: Instant) -> bool {
        let accepted = allows_checkpoint(player, now);
        if accepted {
            record_checkpoint(player);
        }
        accepted
    }

    fn runner(speed: u8) -> PlayerState {
        PlayerState {
            x: 6_400,
            y: 8_400,
            speed,
            entity_state: EntityState::Run,
            ..PlayerState::default()
        }
    }

    /// Report `dest`, `ms` after `start`; the server moves the player there
    /// when it accepts it.
    fn report(player: &mut PlayerState, dest: (u16, u16), start: Instant, ms: u64) -> bool {
        let now = start + Duration::from_millis(ms);
        let origin = (player.x, player.y);
        let accepted = client_position_decision(player, origin, dest, now)
            == SourceCheckpointDecision::Accepted;
        if accepted {
            spend_run_allowance(player, origin, dest, now);
            (player.x, player.y) = dest;
        }
        accepted
    }

    #[test]
    fn a_long_run_at_the_real_pace_is_never_refused() {
        for speed in 1..=SOURCE_MAX_SPEED {
            // Arrange: a character walks speed x 50 pixels a second.
            let mut player = runner(speed);
            let start = Instant::now();
            let cell_ms = 64_000 / (u64::from(speed) * 50);

            // Act
            let refused = (1..=500u64)
                .filter(|step| {
                    let x = 6_400 + (*step as u16) * 64;
                    !report(&mut player, (x, 8_400), start, step * cell_ms)
                })
                .count();

            // Assert
            assert_eq!(refused, 0, "speed {speed}");
        }
    }

    #[test]
    fn steps_that_arrive_together_after_a_stall_are_accepted() {
        // Arrange: a run, then eight seconds without a packet.
        let mut player = runner(4);
        let start = Instant::now();
        for step in 1..=100u16 {
            assert!(report(
                &mut player,
                (6_400 + step * 64, 8_400),
                start,
                u64::from(step) * 320
            ));
        }

        // Act: the 25 steps made meanwhile arrive at once.
        let refused = (101..=125u16)
            .filter(|step| !report(&mut player, (6_400 + step * 64, 8_400), start, 40_000))
            .count();

        // Assert
        assert_eq!(refused, 0);
    }

    #[test]
    fn a_jump_across_the_map_is_refused_and_running_goes_on() {
        // Arrange
        let mut player = runner(4);
        let start = Instant::now();

        // Act
        let jump = report(&mut player, (16_400, 8_400), start, 0);
        let step = report(&mut player, (6_464, 8_400), start, 320);

        // Assert
        assert!(!jump);
        assert!(step);
        assert_eq!((player.x, player.y), (6_464, 8_400));
    }

    #[test]
    fn running_three_times_too_fast_is_refused() {
        // Arrange
        let mut player = runner(4);
        let start = Instant::now();

        // Act: 12 cells a second for a minute.
        let accepted = (1..=720u64)
            .filter(|step| {
                let dest = (player.x + 64, player.y);
                report(&mut player, dest, start, step * 1_000 / 12)
            })
            .count();

        // Assert: the saved allowance and the speed's four cells a second.
        assert!(accepted <= 40 + 60 * 4, "{accepted} steps");
    }

    #[test]
    fn base_speed_accepts_four_normal_checkpoints_per_window() {
        let now = Instant::now();
        let mut player = PlayerState::default();
        player.speed = 4;

        for offset_ms in [0, 250, 500, 750] {
            assert!(accept(&mut player, now + Duration::from_millis(offset_ms),));
        }
        assert_eq!(player.move_checkpoints, 4);
    }

    #[test]
    fn burst_is_rejected_until_the_next_one_second_window() {
        let now = Instant::now();
        let mut player = PlayerState::default();
        player.speed = 4;

        for _ in 0..4 {
            assert!(accept(&mut player, now));
        }
        assert!(!accept(&mut player, now + Duration::from_millis(999),));
        assert!(accept(&mut player, now + SOURCE_MOVE_WINDOW));
        assert_eq!(player.move_checkpoints, 1);
    }

    #[test]
    fn authoritative_mount_speed_expands_the_same_window_budget() {
        let now = Instant::now();
        let mut player = PlayerState::default();
        player.speed = 4;

        for _ in 0..4 {
            assert!(accept(&mut player, now));
        }
        assert!(!allows_checkpoint(&mut player, now));

        // MountCatalogue synchronizes the authoritative speed before movement.
        player.speed = 5;
        assert!(accept(&mut player, now));
        assert!(!accept(&mut player, now));
    }

    #[test]
    fn movement_budget_is_not_persisted_while_facing_survives_reconnects() {
        let mut player = PlayerState::default();
        player.move_window_started = Some(Instant::now());
        player.move_checkpoints = player.speed;
        player.move_running = true;
        player.move_run_start_x = 6_400;
        player.move_run_start_y = 8_400;
        player.move_direction = 3;

        let encoded = serde_json::to_string(&player).expect("serialize player");
        assert!(!encoded.contains("move_window_started"));
        assert!(!encoded.contains("move_checkpoints"));
        assert!(!encoded.contains("move_running"));
        assert!(!encoded.contains("move_run_start"));
        assert!(encoded.contains("\"move_direction\":3"));

        let mut restored: PlayerState = serde_json::from_str(&encoded).expect("restore player");
        assert_eq!(restored.move_window_started, None);
        assert_eq!(restored.move_checkpoints, 0);
        assert!(!restored.move_running);
        assert_eq!(
            (restored.move_run_start_x, restored.move_run_start_y),
            (0, 0),
        );
        assert_eq!(restored.move_direction, 3);
        let epoch = Instant::now();
        reset_runtime(&mut restored, epoch, epoch + Duration::from_millis(500));
        assert_eq!(restored.move_window_started, Some(epoch));
        assert!(accept(&mut restored, epoch + Duration::from_millis(500),));
    }

    #[test]
    fn vending_blocks_run_but_body_transformation_does_not() {
        let mut player = PlayerState::default();
        let speed = authoritative_speed(&player);
        player.on_sale = true;
        assert_eq!(begin_run(&mut player, speed), RunStart::OnSale);
        assert!(!player.move_running);

        player.on_sale = false;
        player.cloth_appearance = (7 << 8) | 2;
        assert!(player.is_body_transformed());
        assert_eq!(begin_run(&mut player, speed), RunStart::Started);
    }

    #[test]
    fn reset_clears_a_consumed_window() {
        let now = Instant::now();
        let mut player = PlayerState::default();
        for _ in 0..player.speed {
            assert!(accept(&mut player, now));
        }

        reset_checkpoint_window(&mut player, now, now);
        assert_eq!(player.move_window_started, Some(now));
        assert_eq!(player.move_checkpoints, 0);
        assert!(accept(&mut player, now));
    }

    #[test]
    fn run_during_a_released_cast_reports_casting_without_entering_run() {
        // Arrange
        let mut player = PlayerState::default();
        player.entity_state = xlqy3_shared::models::EntityState::Magic;
        let speed = authoritative_speed(&player);

        // Act
        let result = begin_run(&mut player, speed);

        // Assert
        assert_eq!(result, RunStart::Casting);
        assert!(!player.move_running);
    }

    #[test]
    fn wrong_speed_runs_at_the_servers_speed_without_moving_the_player() {
        // Arrange
        let mut player = PlayerState::default();
        player.x = 6_400;
        player.y = 8_400;
        let speed = authoritative_speed(&player);

        // Act
        let result = begin_run(&mut player, speed + 1);

        // Assert
        assert_eq!(result, RunStart::StartedAtServerSpeed);
        assert_eq!((player.x, player.y), (6_400, 8_400));
        assert!(player.move_running);
        assert_eq!(authoritative_speed(&player), speed);
    }

    #[test]
    fn run_uses_authoritative_speed_and_server_position() {
        let mut player = PlayerState::default();
        player.x = 6_400;
        player.y = 8_400;
        let speed = player.speed;

        assert_eq!(begin_run(&mut player, speed), RunStart::Started);
        assert!(player.move_running);
        assert_eq!(
            (player.move_run_start_x, player.move_run_start_y),
            (6_400, 8_400),
        );
    }

    #[test]
    fn invalid_checkpoint_rolls_back_to_latest_run_start() {
        let mut player = PlayerState::default();
        player.x = 6_400;
        player.y = 8_400;
        let speed = player.speed;
        assert_eq!(begin_run(&mut player, speed), RunStart::Started);

        player.x = 6_464;
        player.y = 8_432;
        assert_eq!(rollback_to_run_start(&mut player), (6_400, 8_400));
        assert!(
            player.move_running,
            "source server awaits the client's Stand"
        );
    }

    #[test]
    fn stand_and_authority_reset_end_a_run() {
        let mut player = PlayerState::default();
        let speed = player.speed;
        assert_eq!(begin_run(&mut player, speed), RunStart::Started);
        stand(&mut player, 11);
        assert!(!player.move_running);
        assert_eq!(player.move_direction, 3);

        assert_eq!(begin_run(&mut player, speed), RunStart::Started);
        player.move_window_started = Some(Instant::now());
        player.move_checkpoints = 2;
        let now = Instant::now();
        reset_runtime(&mut player, now, now);
        assert!(!player.move_running);
        assert_eq!(player.move_window_started, Some(now));
        assert_eq!(player.move_checkpoints, 0);
    }

    #[test]
    fn global_periodic_tick_resets_all_players_at_the_same_boundary() {
        let epoch = Instant::now();
        let connected = epoch + Duration::from_millis(900);
        let mut first = PlayerState::default();
        let mut second = PlayerState::default();
        reset_runtime(&mut first, epoch, connected);
        reset_runtime(&mut second, epoch, epoch + Duration::from_millis(990));

        for _ in 0..first.speed {
            assert!(accept(&mut first, connected));
            assert!(accept(&mut second, epoch + Duration::from_millis(990)));
        }
        assert!(!accept(&mut first, epoch + Duration::from_millis(999),));
        assert!(!accept(&mut second, epoch + Duration::from_millis(999),));

        assert!(accept(&mut first, epoch + SOURCE_MOVE_WINDOW));
        assert!(accept(&mut second, epoch + SOURCE_MOVE_WINDOW));
        assert_eq!(first.move_window_started, Some(epoch + SOURCE_MOVE_WINDOW),);
        assert_eq!(first.move_window_started, second.move_window_started);
    }

    #[test]
    fn effect_deadline_uses_the_next_shared_periodic_boundary() {
        let epoch = Instant::now();
        assert_eq!(
            next_global_timer_boundary(epoch, epoch + Duration::from_millis(250)),
            epoch + SOURCE_MOVE_WINDOW,
        );
        assert_eq!(
            next_global_timer_boundary(epoch, epoch + SOURCE_MOVE_WINDOW),
            epoch + SOURCE_MOVE_WINDOW * 2,
        );
    }

    #[test]
    fn idle_windows_advance_without_reanchoring_to_the_next_checkpoint() {
        let epoch = Instant::now();
        let mut player = PlayerState::default();
        reset_runtime(&mut player, epoch, epoch + Duration::from_millis(100));
        for _ in 0..player.speed {
            assert!(accept(&mut player, epoch + Duration::from_millis(100),));
        }

        let after_three_ticks = epoch + Duration::from_millis(3_200);
        assert!(accept(&mut player, after_three_ticks));
        assert_eq!(
            player.move_window_started,
            Some(epoch + Duration::from_secs(3)),
        );
        for _ in 1..player.speed {
            assert!(accept(&mut player, after_three_ticks));
        }
        assert!(!accept(&mut player, epoch + Duration::from_millis(3_999),));
        assert!(accept(&mut player, epoch + Duration::from_secs(4),));
    }

    #[test]
    fn portal_run_reset_preserves_budget_until_the_global_tick() {
        let epoch = Instant::now();
        let inside_window = epoch + Duration::from_millis(250);
        let mut player = PlayerState::default();
        reset_runtime(&mut player, epoch, inside_window);
        let speed = player.speed;
        assert_eq!(begin_run(&mut player, speed), RunStart::Started);
        for _ in 0..speed {
            assert!(accept(&mut player, inside_window));
        }

        // Source map transitions stop Run but never write m_Check[7].
        reset_run(&mut player);
        assert!(!player.move_running);
        assert_eq!(player.move_checkpoints, speed);
        assert_eq!(begin_run(&mut player, speed), RunStart::Started);
        assert!(!allows_checkpoint(
            &mut player,
            epoch + Duration::from_millis(999),
        ));
        assert!(allows_checkpoint(&mut player, epoch + SOURCE_MOVE_WINDOW,));
    }

    #[test]
    fn reconnect_starts_with_zero_checks_in_the_current_global_interval() {
        let epoch = Instant::now();
        let mut player = PlayerState::default();
        reset_runtime(&mut player, epoch, epoch + Duration::from_millis(100));
        for _ in 0..player.speed {
            assert!(accept(&mut player, epoch + Duration::from_millis(100),));
        }

        reset_runtime(&mut player, epoch, epoch + Duration::from_millis(500));
        assert_eq!(player.move_checkpoints, 0);
        assert_eq!(player.move_window_started, Some(epoch));
        for _ in 0..player.speed {
            assert!(accept(&mut player, epoch + Duration::from_millis(500),));
        }
    }

    #[test]
    fn source_direction_thresholds_match_the_browser_pathfinder() {
        assert_eq!(source_direction_from_vector(0, 32), 0);
        assert_eq!(source_direction_from_vector(-64, 32), 1);
        assert_eq!(source_direction_from_vector(-64, 0), 2);
        assert_eq!(source_direction_from_vector(-64, -32), 3);
        assert_eq!(source_direction_from_vector(0, -32), 4);
        assert_eq!(source_direction_from_vector(64, -32), 5);
        assert_eq!(source_direction_from_vector(64, 0), 6);
        assert_eq!(source_direction_from_vector(64, 32), 7);
    }

    #[test]
    fn checkpoint_ignores_nonmovement_state_even_if_run_flag_is_stale() {
        // Arrange
        let player = PlayerState {
            entity_state: EntityState::Stand,
            move_running: true,
            ..PlayerState::default()
        };

        // Act
        let decision = source_checkpoint_decision(&player, player.x, player.y);

        // Assert
        assert_eq!(decision, SourceCheckpointDecision::Ignored);
    }

    #[test]
    fn checkpoint_ignores_dead_player_even_if_run_state_is_stale() {
        // Arrange
        let player = PlayerState {
            dead: true,
            entity_state: EntityState::Run,
            ..PlayerState::default()
        };

        // Act
        let decision = source_checkpoint_decision(&player, player.x, player.y);

        // Assert
        assert_eq!(decision, SourceCheckpointDecision::Ignored);
    }

    #[test]
    fn checkpoint_accepts_exact_source_distance_boundaries_without_mutating_player() {
        // Arrange
        let player = PlayerState {
            x: 6_400,
            y: 8_400,
            entity_state: EntityState::Run,
            move_checkpoints: 3,
            ..PlayerState::default()
        };

        // Act
        let decision = source_checkpoint_decision(&player, 6_528, 8_464);

        // Assert
        assert_eq!(decision, SourceCheckpointDecision::Accepted);
        assert_eq!(
            (player.x, player.y, player.move_checkpoints),
            (6_400, 8_400, 3)
        );
    }

    #[test]
    fn checkpoint_rolls_back_when_horizontal_delta_exceeds_source_limit() {
        // Arrange
        let player = PlayerState {
            x: 6_400,
            y: 8_400,
            entity_state: EntityState::Run,
            ..PlayerState::default()
        };

        // Act
        let decision = source_checkpoint_decision(&player, 6_529, 8_400);

        // Assert
        assert_eq!(decision, SourceCheckpointDecision::RollbackTooFar);
    }

    #[test]
    fn checkpoint_rolls_back_when_vertical_delta_exceeds_source_limit() {
        // Arrange
        let player = PlayerState {
            x: 6_400,
            y: 8_400,
            entity_state: EntityState::Jump,
            ..PlayerState::default()
        };

        // Act
        let decision = source_checkpoint_decision(&player, 6_400, 8_465);

        // Assert
        assert_eq!(decision, SourceCheckpointDecision::RollbackTooFar);
    }

    #[test]
    fn checkpoint_tests_teleport_distance_before_run_speed_budget() {
        // Arrange
        let player = PlayerState {
            x: 6_400,
            y: 8_400,
            entity_state: EntityState::Run,
            move_checkpoints: 4,
            ..PlayerState::default()
        };

        // Act
        let decision = source_checkpoint_decision(&player, 6_529, 8_400);

        // Assert
        assert_eq!(decision, SourceCheckpointDecision::RollbackTooFar);
    }

    #[test]
    fn checkpoint_rate_limits_mounted_run_at_authoritative_speed() {
        // Arrange
        let player = PlayerState {
            entity_state: EntityState::MountedRun,
            move_checkpoints: 4,
            ..PlayerState::default()
        };

        // Act
        let decision = source_checkpoint_decision(&player, player.x, player.y);

        // Assert
        assert_eq!(decision, SourceCheckpointDecision::RollbackTooFast);
    }

    #[test]
    fn checkpoint_jump_bypasses_run_speed_budget_but_does_not_change_counter() {
        // Arrange
        let player = PlayerState {
            entity_state: EntityState::Jump,
            move_checkpoints: 4,
            ..PlayerState::default()
        };

        // Act
        let decision = source_checkpoint_decision(&player, player.x, player.y);

        // Assert
        assert_eq!(decision, SourceCheckpointDecision::Accepted);
        assert_eq!(player.move_checkpoints, 4);
    }
}
