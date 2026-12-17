//! What a finger on the world does, in the words of the desktop's mouse
//! (`game_render/input/pointer`). A tap is the left click. Ctrl, Shift, Alt and
//! the right button are the keys 攻击, 指挥, 跳跃 and the skills: hold one, then
//! point ([`Aim`], `AimPad.gd`).

use glam::Vec2;
use xlqy_app::companions::{combat_object_command, has_living_companion, pointer_command};
use xlqy_app::ClientCommand;
use xlqy_core::jump::{
    check_jump, source_distance, JumpPose, JumpRefusal, JumpRequest, JUMP_MAX_DISTANCE,
};
use xlqy_core::pk_mode::PkUiEvent;

use crate::mobile_commands_impl::MobileCmd;
use crate::{jump, right_click, ui, Actions, MapGrid, Walker};

/// How far a tap on 跳跃 jumps ahead: the first of these with room to land.
const HOPS: [i32; 4] = [320, 256, 192, 128];

/// A held key waiting for a place in the world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aim {
    /// Ctrl+click: 强制攻击.
    Attack,
    /// Right click with this quick slot.
    Skill(u8),
    /// Alt+click.
    Jump,
    /// Shift+click: an order to the pet or summon.
    Companion,
}

impl Aim {
    pub fn parse(kind: &str, slot: i32) -> Option<Self> {
        match kind {
            "attack" => Some(Self::Attack),
            "skill" => u8::try_from(slot)
                .ok()
                .filter(|slot| *slot < 10)
                .map(Self::Skill),
            "jump" => Some(Self::Jump),
            "companion" => Some(Self::Companion),
            _ => None,
        }
    }
}

/// Source GameMain.cpp:663-664: a ground click is the centre of its cell.
fn cell(point: Vec2) -> Vec2 {
    Vec2::new(
        (point.x / 64.0).floor() * 64.0 + 32.0,
        (point.y / 32.0).floor() * 32.0 + 16.0,
    )
    .max(Vec2::ZERO)
}

/// Source `KmGame::CancelLogout`: a click on the world stops the countdown of
/// leaving in PK mode.
pub fn cancel_exit(model: &mut ui::UiModel) {
    if model.pk.logout_countdown.is_some() {
        ui::reduce(model, ui::UiEvent::Pk(PkUiEvent::CancelLogout));
    }
}

/// The stick and the action keys stand for clicks on the world too.
pub fn cancel_exit_on(cmds: &[MobileCmd], model: &mut ui::UiModel) {
    let acts = |cmd: &MobileCmd| {
        matches!(
            cmd.verb.as_str(),
            "stick" | "walk_to" | "attack" | "interact" | "jump"
        )
    };
    if cmds.iter().any(acts) {
        cancel_exit(model);
    }
}

/// 自动寻路 ends when the player acts in the world.
pub fn stop_guide(guide: &mut crate::guide::Guide, model: &mut ui::UiModel) {
    for step in guide.interrupt() {
        match step {
            crate::guide::Step::Command { verb, arg, a } => {
                crate::enqueue_mobile_cmd(verb.to_owned(), arg, a, 0);
            }
            crate::guide::Step::Notice(text) => model.chat_notice = Some(text),
            _ => {}
        }
    }
}

/// Walk to `entity` and do what a click on it does: fight, talk, gather, pick
/// up, skin or open. False when it has no use.
pub fn use_entity(
    world: &ui::WorldSnapshot,
    entity: &ui::Entity,
    walker: &mut Walker,
    actions: &mut Actions,
) -> bool {
    let Some(action) = crate::world_entity_interaction(world, entity) else {
        return false;
    };
    if action == "pickup" {
        crate::play_sound("assets/ui/items/pick.wav");
    }
    crate::interact_or_request_approach(
        walker,
        actions,
        action,
        &entity.id,
        Vec2::new(entity.x as f32, entity.y as f32),
    );
    true
}

fn edit_world(edit: impl FnOnce(&mut ui::WorldSnapshot)) {
    if let Some(world) = crate::FBS_WORLD.lock().unwrap().as_mut() {
        edit(world);
        crate::FBS_WORLD_REVISION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

/// A living entity becomes the target; a fallen one never does.
fn lock(model: &mut ui::UiModel, entity: &ui::Entity) {
    if !crate::corpse_peeling::is_dead_enemy(entity) && entity.state != 8 {
        model.locked_target_id = Some(entity.id.clone());
    }
}

/// The left click on `entity`. False when it only became the target.
pub fn click_entity(
    world: &ui::WorldSnapshot,
    entity: &ui::Entity,
    model: &mut ui::UiModel,
    walker: &mut Walker,
    actions: &mut Actions,
) -> bool {
    lock(model, entity);
    crate::world_scene::publish_combat_object(world, entity, actions);
    use_entity(world, entity, walker, actions)
}

fn assistant_runs(world: &ui::WorldSnapshot) -> bool {
    world.autoplay
        || crate::runtime::inbox::ASSISTANT_SERVER_VIEW
            .lock()
            .unwrap()
            .can_stop()
}

/// The left click on empty ground, without its walk: the stick does that. The
/// desktop's walk also ends the fight, so a fighting hero stands down. False
/// when there was nothing to let go of.
pub fn click_ground(
    world: &ui::WorldSnapshot,
    model: &mut ui::UiModel,
    walker: &mut Walker,
    actions: &mut Actions,
) -> bool {
    let fought = world.combat.as_ref().is_some_and(|combat| {
        let in_view = |entity: &ui::Entity| entity.id == combat.target_id && entity.state != 8;
        world.entities.iter().any(in_view)
    });
    let chasing = walker.pending.is_some();
    if model.locked_target_id.take().is_none() && !fought && !chasing {
        return false;
    }
    walker.pending = None;
    walker.pending_target = None;
    let companion = has_living_companion(world);
    if let Some(command) = combat_object_command(false, companion, &world.char.map, None) {
        actions.push_typed(ClientCommand::Companion(command));
    }
    // 仙侣助手 chooses its own targets.
    if (fought || chasing) && !assistant_runs(world) {
        actions.push_disengage();
    }
    if fought {
        edit_world(|world| world.combat = None);
    }
    true
}

/// The held key's action at `point`, where `entity` stands if the finger is on
/// one.
pub fn fire(
    aim: Aim,
    point: Vec2,
    entity: Option<&ui::Entity>,
    world: &ui::WorldSnapshot,
    model: &mut ui::UiModel,
    walker: &mut Walker,
    actions: &mut Actions,
) {
    match (aim, entity) {
        (Aim::Attack, Some(entity)) => {
            click_entity(world, entity, model, walker, actions);
        }
        (Aim::Attack, None) => {
            let aim = cell(point);
            walker.pending = None;
            walker.pending_target = None;
            crate::movement_sync::stop_for_action(walker);
            actions.push_typed(ClientCommand::ForcedAttack {
                x: aim.x.min(f32::from(u16::MAX)) as u16,
                y: aim.y.min(f32::from(u16::MAX)) as u16,
            });
        }
        (Aim::Skill(slot), entity) => {
            if let Some(entity) = entity {
                lock(model, entity);
            }
            ui::reduce(model, ui::UiEvent::SelectQuickSkill(u32::from(slot)));
            if let Some(command) = right_click::skill_command(slot, world, point, entity) {
                crate::movement_sync::stop_for_action(walker);
                actions.push_typed(command);
            }
        }
        (Aim::Jump, _) => walker.requested_jump = Some(cell(within_reach(walker.pos, point))),
        (Aim::Companion, entity) => {
            let map = &world.char.map;
            match pointer_command(true, map, entity, (point.x, point.y)) {
                Some(command) => {
                    walker.pending = None;
                    actions.push_typed(ClientCommand::Companion(command));
                }
                // Shift changes nothing on an NPC, an herb or an item.
                None => {
                    if let Some(entity) = entity {
                        click_entity(world, entity, model, walker, actions);
                    }
                }
            }
        }
    }
}

/// `point`, or the farthest point towards it that a jump can reach. A finger
/// cannot see the 500 units; the source refuses a longer jump without a word.
fn within_reach(from: Vec2, point: Vec2) -> Vec2 {
    let way = point - from;
    let distance = source_distance(way.x as i32, way.y as i32);
    // Half a cell less: the landing point moves to the centre of its cell.
    let reach = JUMP_MAX_DISTANCE - 50;
    if distance <= reach {
        return point;
    }
    from + way * (reach as f32 / distance as f32)
}

/// A tap on 跳跃: jump ahead, as far as there is room.
pub fn jump_ahead(walker: &mut Walker, grid: &MapGrid) {
    let ahead = walker.facing.normalize_or_zero();
    let unit = Vec2::new(ahead.x, ahead.y * 2.0).length();
    if unit <= 0.0 {
        return;
    }
    let from = walker.pos;
    let hops = HOPS.map(|reach| cell(from + ahead * (reach as f32 / unit)));
    let free = |dest: &Vec2| {
        let request = JumpRequest {
            from: (from.x as i32, from.y as i32),
            dest: (dest.x as i32, dest.y as i32),
            pose: JumpPose::StandOrRun,
            cooling_down: false,
            mounted: false,
            rooted: false,
            stunned: false,
            thew: i64::MAX,
        };
        check_jump(&request, |x, y| grid.obstacle_class(x, y)).is_ok()
    };
    walker.requested_jump = hops.into_iter().find(free).or(Some(hops[0]));
}

/// Take off on a requested point, then fly: `OnJump` owns the hero until it
/// lands. Returns whether it is in the air.
pub fn step_jump(walker: &mut Walker, grid: &MapGrid, now: f64, delta: f32) -> bool {
    if let Some(dest) = walker.requested_jump.take() {
        let world = crate::FBS_WORLD.lock().unwrap().clone().unwrap_or_default();
        let sent = jump::update::start(walker, &world, grid, dest, now, &mut |bytes| {
            crate::net::send_bytes(&bytes);
        });
        if let Some(text) = sent.err().and_then(refusal_text) {
            edit_world(|world| {
                xlqy_core::action_feedback::push_system_line(world, text.to_owned());
            });
        }
    }
    for (x, y) in jump::update::advance(walker, delta) {
        crate::net::send_move(x, y);
    }
    walker.jump.is_some()
}

/// The source only says 体力不足. A key that does nothing looks broken, so the
/// phone also says what else is in the way.
fn refusal_text(refusal: JumpRefusal) -> Option<&'static str> {
    match refusal {
        JumpRefusal::Mounted => Some(xlqy_core::tr!("下马以后才能跳跃")),
        JumpRefusal::Blocked => Some(xlqy_core::tr!("无法到达目标位置")),
        other => other.system_text(),
    }
}

#[cfg(test)]
#[path = "world_click_tests.rs"]
mod tests;
