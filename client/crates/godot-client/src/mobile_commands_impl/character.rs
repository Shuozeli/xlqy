//! Attribute points, portrait and gestures.

use super::{Context, MobileCmd};
use crate::{bag_shop_commands, ui};

pub(super) fn run(cmd: MobileCmd, context: &mut Context) -> Option<MobileCmd> {
    let world = context.world;
    let model = &mut *context.model;
    let ui_events = &mut *context.ui_events;
    match cmd.verb.as_str() {
        "alloc_stat" => {
            let stat = match cmd.arg.as_str() {
                "Str" => Some(ui::Stat::Str),
                "Cel" => Some(ui::Stat::Cel),
                "Body" => Some(ui::Stat::Body),
                "Soul" => Some(ui::Stat::Soul),
                _ => None,
            };
            if let Some(stat) = stat {
                let count = bag_shop_commands::stageable_points(world, model, cmd.a);
                for _ in 0..count {
                    ui_events.push(ui::UiEvent::AllocStat(stat));
                }
            }
        }
        "confirm_alloc" => ui_events.push(ui::UiEvent::ConfirmAlloc),
        "cancel_alloc" => ui_events.push(ui::UiEvent::CancelAlloc),
        "set_portrait" => ui_events.push(ui::UiEvent::SetPortrait(i64::from(cmd.a))),
        "emote_action" => {
            if let Ok(idx) = u8::try_from(cmd.a) {
                ui_events.push(ui::UiEvent::SelectHudAction(idx.min(9)));
            }
        }
        _ => return Some(cmd),
    }
    None
}
