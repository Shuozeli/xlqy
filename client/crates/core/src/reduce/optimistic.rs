//! Optimistic world predictions applied before the server answers.
use super::{UiEvent, WorldSnapshot};

/// Apply source-client predictions that must be visible before the server
/// persists a command. These mutations are deliberately narrow: most world
/// state remains server-authored, while portrait selection mirrors State.cpp
/// because its server command has no response.
pub fn apply_optimistic_world_event(world: &mut WorldSnapshot, event: &UiEvent) {
    match event {
        UiEvent::SetPortrait(index @ 0..=50) => world.char.portrait = *index,
        UiEvent::ChatClearConfirmed => crate::chat_route::clear_chat_and_system_lines(
            std::sync::Arc::make_mut(&mut world.chat_log),
        ),
        UiEvent::EquipmentUpgrade(event) => {
            world.equipment_upgrade.apply_ui(event);
            // Closing the 欧冶子 window also leaves the 洗练 view.
            if *event == crate::equipment_upgrade::EquipmentUpgradeUiEvent::Close {
                world.equipment_refine = Default::default();
            }
        }
        UiEvent::EquipmentRefine(event) => world.equipment_refine.apply_ui(*event),
        UiEvent::EquipmentInlay(event) => world.equipment_inlay.apply_ui(*event),
        UiEvent::EquipmentRecycle(event) => world.equipment_recycle.apply_ui(*event),
        UiEvent::AutoEnhance(crate::auto_enhance::AutoEnhanceUiEvent::Stop) => {
            if let Some(line) = world.auto_enhance.stop() {
                crate::action_feedback::push_system_line(world, line);
            }
        }
        UiEvent::AutoEnhance(crate::auto_enhance::AutoEnhanceUiEvent::Close) => {
            if let Some(line) = world.auto_enhance.close() {
                crate::action_feedback::push_system_line(world, line);
            }
        }
        UiEvent::AutoEnhance(event) => world.auto_enhance.apply_ui(*event, &world.craft, 0),
        _ => {}
    }
}
