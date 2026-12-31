//! The world-aware entry every client sends its UI events through.

use super::{apply_optimistic_world_event, portrait, reduce_with_world};
use crate::activity_hub::ActivityHubEvent;
use crate::daily_panel::{CardAction, DailyEvent, DailyTab};
use crate::event::{ServerAction, UiEvent};
use crate::model::{UiModel, WindowId};
use crate::world::WorldSnapshot;

/// One UI event against a mutable world: the optimistic prediction, the
/// world-aware reducer, then the reducer's notice into the system log.
pub fn dispatch_with_world(
    model: &mut UiModel,
    ev: UiEvent,
    world: &mut WorldSnapshot,
) -> Vec<ServerAction> {
    if !portrait::click_passed(model, world.char.portrait, &ev) {
        return Vec::new();
    }
    if let UiEvent::Pk(crate::pk_mode::PkUiEvent::ShowExit { .. }) = &ev {
        if let Some(out) = crate::show_exit::close_world_windows(model, world) {
            return out;
        }
    }
    if let Some(out) = crate::player_sheet::dispatch(model, &ev, world) {
        crate::action_feedback::log_chat_notice(model, world);
        return out;
    }
    if let UiEvent::EquipmentWorkshop(event) = ev {
        return crate::equipment_workshop::dispatch_workshop(model, event, world);
    }
    if let UiEvent::CraftBox(event) = ev {
        return crate::craft_box::dispatch_craft_box(model, event, world);
    }
    if let UiEvent::DailyPanel(event) = ev {
        return crate::daily_panel::dispatch(model, event, world);
    }
    match &ev {
        UiEvent::ActivityHub(ActivityHubEvent::ChooseDailyTasks) => {
            return crate::daily_panel::dispatch(model, DailyEvent::Open(DailyTab::Tasks), world);
        }
        // The open panel is what waits for the 活动大使's answer.
        UiEvent::ActivityHub(ActivityHubEvent::AcceptActivityOffer(key)) => {
            let mut out =
                crate::daily_panel::reduce_event(model, DailyEvent::Open(DailyTab::Today));
            let accept = DailyEvent::Act(CardAction::Accept(key.clone()));
            out.extend(crate::daily_panel::dispatch(model, accept, world));
            return out;
        }
        _ => {}
    }
    apply_optimistic_world_event(world, &ev);
    let refused = crate::daily_panel::is_refusal(&ev);
    let out = reduce_with_world(model, ev, world);
    crate::daily_panel::settle(model, refused, world);
    crate::action_feedback::log_chat_notice(model, world);
    let host_open = model.is_open(WindowId::LifeSkill) || world.equipment_upgrade.open;
    crate::auto_enhance::AutoEnhanceState::close_with_life_skill(host_open, world);
    crate::equipment_inlay::close_with_life_skill(host_open, world, out)
}
