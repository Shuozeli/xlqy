//! Equipment progression windows (装备回收, 宝石镶嵌, 装备洗练, 装备升级)
//! and the 合成栏 moves the touch panels use. The window states live in the
//! shared world (`WorldSnapshot::equipment_*`, filled by the server's
//! snapshots); a button applies the graphical client's optimistic local
//! half (`apply_optimistic_world_event`) and sends the same typed command.

use xlqy_app::ClientCommand;
use xlqy_core::equipment_inlay::EquipmentInlayUiEvent;
use xlqy_core::equipment_progression::InlayStat;
use xlqy_core::equipment_recycle::EquipmentRecycleUiEvent;
use xlqy_core::equipment_refine::EquipmentRefineUiEvent;
use xlqy_core::equipment_upgrade::{EquipmentUpgradeMode, EquipmentUpgradeUiEvent};
use xlqy_core::{ServerAction, SlotRef, UiEvent};

use crate::WebClient;

/// 背包 <-> 合成栏 (`SlotRef::LifeSkill`) through the shared typed conversion.
fn move_item(from: SlotRef, to: SlotRef) -> Option<ClientCommand> {
    ClientCommand::try_from(ServerAction::MoveItem { from, to }).ok()
}

/// The operation the 升级 ⇄ 锻造神器 switch asks for (the desktop window's
/// mode button).
pub(crate) fn other_upgrade_mode(mode: EquipmentUpgradeMode) -> EquipmentUpgradeMode {
    match mode {
        EquipmentUpgradeMode::Upgrade => EquipmentUpgradeMode::ForgeArtifact,
        EquipmentUpgradeMode::ForgeArtifact => EquipmentUpgradeMode::Upgrade,
    }
}

/// One equipment-window button.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EquipmentAction {
    Recycle(EquipmentRecycleUiEvent),
    Inlay(EquipmentInlayUiEvent),
    Refine(EquipmentRefineUiEvent),
    /// 确定 with the target the open preview shows.
    UpgradeConfirm,
    /// 升级 ⇄ 锻造神器: ask for the other operation's preview.
    UpgradeSwitchMode,
    UpgradeClose,
    /// 背包 slot -> 合成栏 slot.
    BagToCraft {
        bag_slot: u16,
        craft_slot: u8,
    },
    /// 合成栏 slot -> 背包 slot.
    CraftToBag {
        craft_slot: u8,
        bag_slot: u16,
    },
}

impl EquipmentAction {
    /// 宝石镶嵌 by the stat's wire code; `None` for an unknown code.
    pub fn inlay_stat(stat_wire: u8) -> Option<Self> {
        InlayStat::from_wire(stat_wire).map(|stat| Self::Inlay(EquipmentInlayUiEvent::Inlay(stat)))
    }
}

impl WebClient {
    pub fn equipment_action(&mut self, action: EquipmentAction) {
        let Some(world) = self.world() else {
            return;
        };
        let (event, command) = match action {
            EquipmentAction::Recycle(ev) => (
                Some(UiEvent::EquipmentRecycle(ev)),
                ClientCommand::EquipmentRecycle(ev.request()),
            ),
            EquipmentAction::Inlay(ev) => (
                Some(UiEvent::EquipmentInlay(ev)),
                ClientCommand::EquipmentInlay(ev.request()),
            ),
            EquipmentAction::Refine(ev) => (
                Some(UiEvent::EquipmentRefine(ev)),
                ClientCommand::EquipmentRefine(ev.request()),
            ),
            EquipmentAction::UpgradeConfirm => {
                let state = &world.equipment_upgrade;
                let Some(target) = state.preview.as_ref().and_then(|p| p.target.as_ref()) else {
                    self.game.notice(xlqy_core::tr!("请先放入装备或坐骑"));
                    self.revision = self.revision.wrapping_add(1);
                    return;
                };
                let ev = EquipmentUpgradeUiEvent::Confirm {
                    target_template_id: target.template_id.clone(),
                    mode: state.mode,
                };
                let command = ClientCommand::EquipmentUpgrade(ev.request());
                (Some(UiEvent::EquipmentUpgrade(ev)), command)
            }
            EquipmentAction::UpgradeSwitchMode => {
                let state = &world.equipment_upgrade;
                if !state.open {
                    return;
                }
                let ev = EquipmentUpgradeUiEvent::SwitchMode(other_upgrade_mode(state.mode));
                let command = ClientCommand::EquipmentUpgrade(ev.request());
                (Some(UiEvent::EquipmentUpgrade(ev)), command)
            }
            EquipmentAction::UpgradeClose => {
                let ev = EquipmentUpgradeUiEvent::Close;
                let command = ClientCommand::EquipmentUpgrade(ev.request());
                (Some(UiEvent::EquipmentUpgrade(ev)), command)
            }
            EquipmentAction::BagToCraft {
                bag_slot,
                craft_slot,
            } => match move_item(
                SlotRef::Bag(u32::from(bag_slot)),
                SlotRef::LifeSkill(u32::from(craft_slot)),
            ) {
                Some(command) => (None, command),
                None => return,
            },
            EquipmentAction::CraftToBag {
                craft_slot,
                bag_slot,
            } => match move_item(
                SlotRef::LifeSkill(u32::from(craft_slot)),
                SlotRef::Bag(u32::from(bag_slot)),
            ) {
                Some(command) => (None, command),
                None => return,
            },
        };
        if let Some(event) = event {
            self.store.apply_optimistic(&event);
        }
        self.send_command(&command);
        self.revision = self.revision.wrapping_add(1);
    }
}
