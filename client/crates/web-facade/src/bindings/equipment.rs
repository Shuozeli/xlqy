//! Equipment progression windows for the touch panels (装备回收, 宝石镶嵌,
//! 装备洗练, 装备升级) and the 背包 <-> 合成栏 moves. Thin wrappers over the
//! shared window states and typed commands (`game::equipment`); the views
//! are `scene_view().recycle` / `.inlay` / `.refine` / `.upgrade` / `.craft`.

use wasm_bindgen::prelude::wasm_bindgen;
use xlqy_core::equipment_inlay::EquipmentInlayUiEvent;
use xlqy_core::equipment_recycle::EquipmentRecycleUiEvent;
use xlqy_core::equipment_refine::EquipmentRefineUiEvent;

use super::WebFacade;
use crate::game::EquipmentAction;

#[wasm_bindgen]
impl WebFacade {
    /// 背包 `bag_slot` -> 合成栏 `craft_slot`.
    pub fn move_bag_to_craft(&mut self, bag_slot: u16, craft_slot: u8) {
        self.client.equipment_action(EquipmentAction::BagToCraft {
            bag_slot,
            craft_slot,
        });
    }

    /// 合成栏 `craft_slot` -> 背包 `bag_slot`.
    pub fn move_craft_to_bag(&mut self, craft_slot: u8, bag_slot: u16) {
        self.client.equipment_action(EquipmentAction::CraftToBag {
            craft_slot,
            bag_slot,
        });
    }

    /// 装备回收: open with the default class mask (preview).
    pub fn recycle_open(&mut self) {
        self.recycle(EquipmentRecycleUiEvent::Open);
    }

    /// 装备回收: preview another class mask (bit 0 = 法器 … bit 3).
    pub fn recycle_set_mask(&mut self, mask: u8) {
        self.recycle(EquipmentRecycleUiEvent::SetMask(mask));
    }

    /// 装备回收: recycle every item of the mask.
    pub fn recycle_confirm(&mut self, mask: u8) {
        self.recycle(EquipmentRecycleUiEvent::Recycle(mask));
    }

    pub fn recycle_close(&mut self) {
        self.recycle(EquipmentRecycleUiEvent::Close);
    }

    /// 宝石镶嵌 on the item in the 合成栏.
    pub fn inlay_open(&mut self) {
        self.inlay(EquipmentInlayUiEvent::Open);
    }

    /// 镶嵌 one gem of the stat with wire code `stat_wire`.
    pub fn inlay_confirm(&mut self, stat_wire: u8) {
        if let Some(action) = EquipmentAction::inlay_stat(stat_wire) {
            self.client.equipment_action(action);
        }
    }

    pub fn inlay_close(&mut self) {
        self.inlay(EquipmentInlayUiEvent::Close);
    }

    /// 装备洗练 on the item in the 合成栏.
    pub fn refine_open(&mut self) {
        self.refine(EquipmentRefineUiEvent::Open);
    }

    /// Lock lines (bit i = line i) for the next roll.
    pub fn refine_set_locks(&mut self, mask: u8) {
        self.refine(EquipmentRefineUiEvent::SetLocks(mask));
    }

    /// 洗练 once with lines `mask` locked.
    pub fn refine_roll(&mut self, mask: u8) {
        self.refine(EquipmentRefineUiEvent::Roll(mask));
    }

    /// Keep the rolled candidate lines.
    pub fn refine_keep(&mut self) {
        self.refine(EquipmentRefineUiEvent::Keep);
    }

    /// Keep the current lines.
    pub fn refine_discard(&mut self) {
        self.refine(EquipmentRefineUiEvent::Discard);
    }

    pub fn refine_close(&mut self) {
        self.refine(EquipmentRefineUiEvent::Close);
    }

    /// 装备升级 / 神器锻造: 确定 with the previewed target.
    pub fn upgrade_confirm(&mut self) {
        self.client
            .equipment_action(EquipmentAction::UpgradeConfirm);
    }

    /// 装备升级 ⇄ 锻造神器: ask for the other operation's preview
    /// (`scene_view().upgrade.switch_label`).
    pub fn upgrade_switch_mode(&mut self) {
        self.client
            .equipment_action(EquipmentAction::UpgradeSwitchMode);
    }

    pub fn upgrade_close(&mut self) {
        self.client.equipment_action(EquipmentAction::UpgradeClose);
    }
}

impl WebFacade {
    fn recycle(&mut self, event: EquipmentRecycleUiEvent) {
        self.client
            .equipment_action(EquipmentAction::Recycle(event));
    }

    fn inlay(&mut self, event: EquipmentInlayUiEvent) {
        self.client.equipment_action(EquipmentAction::Inlay(event));
    }

    fn refine(&mut self, event: EquipmentRefineUiEvent) {
        self.client.equipment_action(EquipmentAction::Refine(event));
    }
}
