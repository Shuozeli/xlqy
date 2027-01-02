//! 挂机设置 form and item management methods of `WebFacade`.

use wasm_bindgen::prelude::wasm_bindgen;

use super::{GameEvent, ItemAction, WebFacade, WebUiEvent};
use crate::game::AssistantConfigAction as Edit;

impl WebFacade {
    fn config(&mut self, action: Edit) {
        self.client
            .dispatch(WebUiEvent::Game(GameEvent::AssistantConfig(action)));
    }

    fn inventory(&mut self, action: ItemAction) {
        self.client
            .dispatch(WebUiEvent::Game(GameEvent::Item(action)));
    }
}

#[wasm_bindgen]
impl WebFacade {
    pub fn assistant_set_activity(&mut self, kind: u8, enabled: bool) {
        self.config(Edit::Activity { kind, enabled });
    }

    pub fn assistant_set_basic(&mut self, key: String, enabled: bool) {
        self.config(Edit::Basic { key, enabled });
    }

    pub fn assistant_set_medicine_master(&mut self, enabled: bool) {
        self.config(Edit::MedicineMaster(enabled));
    }

    pub fn assistant_set_medicine(
        &mut self,
        row: u32,
        enabled: bool,
        threshold: i32,
        interval: i32,
        item: String,
    ) {
        self.config(Edit::Medicine {
            row,
            enabled,
            threshold,
            interval,
            item,
        });
    }

    pub fn assistant_set_meditation(&mut self, enabled: bool) {
        self.config(Edit::MeditationMaster(enabled));
    }

    pub fn assistant_set_escape(&mut self, enabled: bool) {
        self.config(Edit::EscapeMaster(enabled));
    }

    /// `quick` 0..9 = F1..F10; -1 clears the slot.
    pub fn assistant_set_skill_slot(&mut self, support: bool, index: u32, quick: i32) {
        self.config(Edit::SkillSlot {
            support,
            index,
            quick,
        });
    }

    pub fn assistant_set_skill_interval(&mut self, support: bool, index: u32, seconds: u32) {
        self.config(Edit::SkillInterval {
            support,
            index,
            seconds,
        });
    }

    pub fn assistant_toggle_skill_slot(&mut self, support: bool, index: u32) {
        self.config(Edit::ToggleSkillSlot { support, index });
    }

    pub fn assistant_save(&mut self) {
        self.config(Edit::Save);
    }

    pub fn assistant_revert(&mut self) {
        self.config(Edit::Revert);
    }

    pub fn move_item(&mut self, bag_slot: u32, to_slot: u32) {
        self.inventory(ItemAction::Move { bag_slot, to_slot });
    }

    pub fn split_item(&mut self, bag_slot: u32, quantity: u32) {
        self.inventory(ItemAction::Split { bag_slot, quantity });
    }

    pub fn sort_bag(&mut self) {
        self.inventory(ItemAction::Sort);
    }

    /// `stat`: 0 力量 1 敏捷 2 体质 3 灵力.
    pub fn allocate_points(&mut self, stat: u32, points: u32) {
        self.inventory(ItemAction::Allocate { stat, points });
    }

    pub fn store_batch(&mut self, deposit: bool, slots: Vec<u16>, guards: Vec<u64>) {
        if slots.len() == guards.len() {
            let picks = slots.into_iter().zip(guards).collect();
            self.inventory(ItemAction::StoreBatch { deposit, picks });
        }
    }

    pub fn store_gold(&mut self, deposit: bool, amount: u32) {
        self.inventory(ItemAction::StoreGold { deposit, amount });
    }
}
