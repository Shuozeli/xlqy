//! Pages with commands of their own, 自动寻路 and 自动任务.

use bevy::prelude::Vec2;

use super::{
    assistant::{assistant_conflict, assistant_saving},
    Context, MobileCmd,
};

/// The commands still to run, after these took theirs and added new ones.
pub(super) fn run(mut cmds: Vec<MobileCmd>, context: &mut Context) -> Vec<MobileCmd> {
    let state = &mut *context.state;
    let world = context.world;
    let model = &mut *context.model;
    let walker = &mut *context.walker;
    let grid = context.grid;
    let actions = &mut *context.actions;
    let ui_events = &mut *context.ui_events;
    let now_seconds = context.now_seconds;
    let now_ms = (now_seconds * 1_000.0).max(0.0) as u64;
    cmds.retain(
        |cmd| match state.v3_pages.command(cmd, world, now_seconds) {
            Some(events) => {
                ui_events.extend(events);
                false
            }
            None => true,
        },
    );
    crate::world_click::cancel_exit_on(&cmds, model);
    let mut steps =
        crate::guide::commands::take(&mut state.guide, &mut cmds, world, walker.pos, now_ms);
    let passable = |point: Vec2, mounted: bool| match &grid.obstacles {
        Some(cells) => cells.is_passable(point.x as u16, point.y as u16, mounted),
        None => !grid.is_blocked(point.x, point.y),
    };
    let scene = crate::guide::commands::scene(world, walker, grid, now_ms, &passable);
    steps.extend(state.guide.tick(&scene));
    for step in steps {
        match step {
            crate::guide::Step::Walk(point) => {
                walker.pending = None;
                walker.pending_target = None;
                crate::request_walk_path(walker, point);
            }
            crate::guide::Step::Jump(point) => walker.requested_jump = Some(point),
            crate::guide::Step::Stand => {
                xlqy_movement::get_up(walker);
                actions.push_disengage();
            }
            crate::guide::Step::Catch { id, at } => {
                crate::movement_sync::stop_for_action(walker);
                actions.push_typed(xlqy_app::ClientCommand::UseSkill {
                    skill_id: crate::guide::CATCH_SKILL.into(),
                    target_id: id,
                    target_x: at.x as u16,
                    target_y: at.y as u16,
                    client_action_id: 0,
                });
            }
            crate::guide::Step::Command { verb, arg, a } => {
                cmds.push(MobileCmd {
                    verb: verb.to_owned(),
                    arg,
                    a,
                    b: 0,
                });
            }
            crate::guide::Step::Notice(text) => model.chat_notice = Some(text),
        }
    }
    let mut held = state
        .assistant_held
        .release(assistant_saving(), assistant_conflict());
    if !held.is_empty() {
        held.append(&mut cmds);
        cmds = held;
    }
    cmds
}
