//! Skills and the quick slots.

use bevy::prelude::Vec2;

use super::{movement::resolve_mobile_attack_target, Context, MobileCmd};
use crate::ui;

pub(super) fn run(cmd: MobileCmd, context: &mut Context) -> Option<MobileCmd> {
    let state = &mut *context.state;
    let world = context.world;
    let model = &mut *context.model;
    let walker = &mut *context.walker;
    let actions = &mut *context.actions;
    let ui_events = &mut *context.ui_events;
    match cmd.verb.as_str() {
        "quick_skill" => {
            if !world.char.dead {
                let slot = u32::try_from(cmd.a).unwrap_or(0).min(9);
                let hero_pos = if walker.have_pos {
                    walker.pos
                } else {
                    Vec2::new(world.char.x as f32, world.char.y as f32)
                };
                model.current_quick_skill = slot as u8;
                if let Some(target) =
                    resolve_mobile_attack_target(world, model.locked_target_id.as_deref(), hero_pos)
                {
                    model.locked_target_id = Some(target.id.clone());
                }
                if walker.moving || walker.run_active {
                    xlqy_movement::cast::stop_at_next_point(walker);
                    state.queued_quick_skill = Some(slot);
                } else {
                    ui_events.push(ui::UiEvent::QuickSkill(slot));
                }
            }
        }
        "clear_quick_skill" => {
            if !cmd.arg.is_empty() {
                actions.push_typed(xlqy_app::ClientCommand::ClearQuickSkill { skill_id: cmd.arg });
            }
        }
        "upgrade_skill" => {
            if !cmd.arg.is_empty() {
                ui_events.push(ui::UiEvent::UpgradeSkill(cmd.arg));
            }
        }
        "cast_skill" => {
            if !cmd.arg.is_empty() && !world.char.dead {
                ui_events.push(ui::UiEvent::Cast(cmd.arg));
            }
        }
        "quick_item" => {
            let slot = u32::try_from(cmd.a).unwrap_or(0).min(4);
            crate::play_sound("assets/ui/items/place.wav");
            ui_events.push(ui::UiEvent::QuickItem(slot));
        }
        _ => return Some(cmd),
    }
    None
}
