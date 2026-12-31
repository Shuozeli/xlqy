use crate::activity_hub::ActivityHubEvent;
use crate::craft_start::ENHANCE_ACTION;
use crate::event::ServerAction;
use crate::model::{SlotRef, UiModel};
use crate::world::WorldSnapshot;

use super::staging::{close_workshop, first_free_bag_slot, restore_actions, tab_request};
use super::EquipmentWorkshopUiEvent;

/// Apply an `EquipmentUpgrade` server reply and sync unified workshop open/close state.
pub fn receive_upgrade_reply(
    world: &mut WorldSnapshot,
    reply: crate::equipment_upgrade::EquipmentUpgradeReply,
) -> bool {
    let was_open = world.equipment_upgrade.open;
    let changed = world.equipment_upgrade.receive(reply);
    if !was_open && world.equipment_upgrade.open {
        world.equipment_workshop.on_opened(world.craft.is_empty());
        world.auto_enhance.available = true;
    } else if was_open && !world.equipment_upgrade.open {
        world.equipment_workshop.close();
    }
    changed
}

/// One silent dialogue answer used to skip 欧冶子's legacy multi-step menu
/// directly into the unified 5-in-1 workshop without requiring server changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OuyeziDialogueStep {
    pub interaction_id: String,
    pub node_id: String,
    /// `None` means `Continue`; `Some(choice_id)` means `Choose`.
    pub choice_id: Option<String>,
}

/// If `world.convo` is 欧冶子's legacy menu (`强化装备` / `升级装备` → intro line →
/// `我要升级装备`), consume it silently and return the next dialogue response so
/// clicking 欧冶子 opens the 5-in-1「神兵工坊」in a single click.
pub fn take_ouyezi_shortcut(world: &mut WorldSnapshot) -> Option<OuyeziDialogueStep> {
    let convo = world.convo.as_ref()?;
    if !convo.requires_response {
        return None;
    }
    let has_enhance = convo
        .choices
        .iter()
        .any(|c| c.label.contains("强化装备") || c.label.contains("Enhance Equipment"));
    let upgrade_choice = convo.choices.iter().find(|c| {
        (c.label.contains("升级装备") && !c.label.contains("了解"))
            || c.label == "Level Up Equipment"
    });
    let want_upgrade = convo.choices.iter().find(|c| {
        c.label.contains("我要升级装备") || c.label.contains("I want to Level Up Equipment")
    });

    let step = if let Some(choice) = upgrade_choice.filter(|_| has_enhance) {
        world.equipment_workshop.ouyezi_shortcut_steps = 1;
        Some(OuyeziDialogueStep {
            interaction_id: convo.interaction_id.clone(),
            node_id: convo.node_id.clone(),
            choice_id: Some(choice.id.clone()),
        })
    } else if world.equipment_workshop.ouyezi_shortcut_steps > 0
        && world.equipment_workshop.ouyezi_shortcut_steps < 3
    {
        if let Some(choice) = want_upgrade {
            world.equipment_workshop.ouyezi_shortcut_steps = 0;
            Some(OuyeziDialogueStep {
                interaction_id: convo.interaction_id.clone(),
                node_id: convo.node_id.clone(),
                choice_id: Some(choice.id.clone()),
            })
        } else if convo.kind == crate::DialogueNodeKind::Line
            && (convo.speaker == "欧冶子" || convo.speaker == "Ou Yezi")
        {
            world.equipment_workshop.ouyezi_shortcut_steps += 1;
            Some(OuyeziDialogueStep {
                interaction_id: convo.interaction_id.clone(),
                node_id: convo.node_id.clone(),
                choice_id: None,
            })
        } else {
            world.equipment_workshop.ouyezi_shortcut_steps = 0;
            None
        }
    } else {
        None
    };

    if step.is_some() {
        world.convo = None;
    }
    step
}

/// Dispatch one `EquipmentWorkshopUiEvent` against `model` and `world`.
pub fn dispatch_workshop(
    model: &mut UiModel,
    event: EquipmentWorkshopUiEvent,
    world: &mut WorldSnapshot,
) -> Vec<ServerAction> {
    match event {
        EquipmentWorkshopUiEvent::SelectTab(tab) => {
            if let Some(line) = world.auto_enhance.stop() {
                crate::action_feedback::push_system_line(world, line);
            }
            world.equipment_workshop.active_tab = tab;
            world.equipment_workshop.show_help = false;
            tab_request(world, tab)
        }
        EquipmentWorkshopUiEvent::SelectSource(source) => {
            world.equipment_workshop.source = source;
            Vec::new()
        }
        EquipmentWorkshopUiEvent::SelectItem(slot) => {
            if world.equipment_workshop.staged_origin == Some(slot)
                || matches!(slot, SlotRef::LifeSkill(_))
            {
                return Vec::new();
            }
            if world.craft.len() > 1 {
                return Vec::new();
            }
            if let Some(line) = world.auto_enhance.stop() {
                crate::action_feedback::push_system_line(world, line);
            }
            world.equipment_workshop.last_enhance_notice = None;
            let mut actions = restore_actions(world);
            // If an unstaged item was sitting in LifeSkill(0), move it to a free bag slot first.
            if world.equipment_workshop.staged_origin.is_none() {
                if let Some(existing) = world.craft.first() {
                    if let (Ok(from_i), Some(free)) =
                        (u32::try_from(existing.i), first_free_bag_slot(world, &[]))
                    {
                        actions.push(ServerAction::MoveItem {
                            from: SlotRef::LifeSkill(from_i),
                            to: free,
                        });
                    }
                }
            }
            world.equipment_workshop.staged_origin = Some(slot);
            actions.push(ServerAction::MoveItem {
                from: slot,
                to: SlotRef::LifeSkill(0),
            });
            actions
        }
        EquipmentWorkshopUiEvent::EnhanceOnce => {
            world.equipment_workshop.last_enhance_notice = None;
            vec![ServerAction::Craft {
                action: ENHANCE_ACTION,
                recipe: String::new(),
                quantity: 1,
            }]
        }
        EquipmentWorkshopUiEvent::ToggleOnlyOwnedGems => {
            world.equipment_workshop.only_owned_gems = !world.equipment_workshop.only_owned_gems;
            Vec::new()
        }
        EquipmentWorkshopUiEvent::ToggleHelp => {
            world.equipment_workshop.show_help = !world.equipment_workshop.show_help;
            Vec::new()
        }
        EquipmentWorkshopUiEvent::ClearCraftToBag => {
            let mut reserved = Vec::new();
            let mut actions = Vec::new();
            for item in &world.craft {
                if let (Ok(from_i), Some(SlotRef::Bag(dst))) =
                    (u32::try_from(item.i), first_free_bag_slot(world, &reserved))
                {
                    reserved.push(dst);
                    actions.push(ServerAction::MoveItem {
                        from: SlotRef::LifeSkill(from_i),
                        to: SlotRef::Bag(dst),
                    });
                }
            }
            world.equipment_workshop.staged_origin = None;
            actions
        }
        EquipmentWorkshopUiEvent::JumpMaterialSource(tab) => {
            let mut actions = close_workshop(world);
            actions.extend(crate::activity_hub::reduce_event(
                model,
                ActivityHubEvent::SelectTab(tab),
            ));
            actions
        }
        EquipmentWorkshopUiEvent::Close => close_workshop(world),
    }
}
