//! wasm-bindgen exports for the extended gameplay systems (`game::extras`,
//! `projection::extras`).

use wasm_bindgen::prelude::wasm_bindgen;
use xlqy_core::v3_ui::V3ActionRequest;

use super::WebFacade;
use crate::projection::{self, ExtrasView};

#[wasm_bindgen]
impl WebFacade {
    pub fn extras_view(&self) -> Option<ExtrasView> {
        projection::project_extras(&self.client)
    }

    pub fn ranking_open(&mut self, category: u8) {
        self.client.ranking_open(category);
    }

    pub fn ranking_close(&mut self) {
        self.client.ranking_close();
    }

    pub fn clear_panel_request(&mut self) {
        self.client.clear_panel_request();
    }

    pub fn clear_enhance_prompt(&mut self) {
        self.client.clear_enhance_prompt();
    }

    pub fn clear_craft_prompt(&mut self) {
        self.client.clear_craft_prompt();
    }

    /// `kind`: 0 Item, 1 Dig, 2 Gather.
    pub fn resource_action(&mut self, npc_id: String, kind: u8) {
        self.client.resource_action(npc_id, kind);
    }

    /// `kind`: 0 Attack, 1 Move, 2 CombatObject.
    pub fn companion_cmd(&mut self, kind: u8, target_id: String, x: u16, y: u16) {
        self.client.companion_cmd(kind, target_id, x, y);
    }

    /// `discipline`: 0 Buddhist, 1 Confucian, 2 Taoist, 3 Life.
    pub fn assistant_learning(&mut self, discipline: u8) {
        self.client.assistant_learning(discipline);
    }

    /// `kind`: 0 ImmortalDew, 1 DemonSoul, 2 TrialStone.
    pub fn assistant_exchange(&mut self, kind: u8, running: bool) {
        self.client.assistant_exchange(kind, running);
    }

    pub fn assistant_statistics_action(&mut self, clear: bool) {
        self.client.assistant_statistics_action(clear);
    }

    pub fn sit(&mut self) {
        self.client.sit();
    }

    pub fn set_portrait(&mut self, index: u8) {
        self.client.set_portrait(index);
    }

    pub fn forced_attack(&mut self, x: u16, y: u16) {
        self.client.forced_attack(x, y);
    }

    pub fn open_cash_shop(&mut self) {
        self.client.open_cash_shop();
    }

    pub fn shop_repair(&mut self, container: u8, slot: u16, all_items: bool) {
        self.client.shop_repair(container, slot, all_items);
    }

    pub fn craft_run(&mut self, action: u8, recipe: String, quantity: u8) {
        self.client.craft_run(action, recipe, quantity);
    }

    pub fn craft_prompt(&mut self, action: u8) {
        self.client.craft_prompt(action);
    }

    /// `command`: 1 Bind, 2 RenamePet, 3 Lock, 4 Unlock, 5 ReleasePet.
    pub fn item_command(&mut self, command: u8, container: u8, slot: u16, value: String) {
        self.client.run_item_command(command, container, slot, value);
    }

    pub fn use_bag_items(&mut self, bag_slot: u16, quantity: u16) {
        self.client.use_bag_items(bag_slot, quantity);
    }

    /// `kind`: 0 Reset, 1 Hint.
    pub fn task_command(&mut self, task_id: String, kind: u8) {
        self.client.task_command(task_id, kind);
    }

    pub fn vending_cmd(
        &mut self,
        cmd_code: u8,
        target_id: String,
        slot: u8,
        unit_price: f64,
        advertisement: String,
    ) {
        self.client.vending_cmd(
            cmd_code,
            target_id,
            slot,
            unit_price.max(0.0) as u64,
            advertisement,
        );
    }

    pub fn vending_view_nearby(&mut self, index: u32) {
        self.client.vending_view_nearby(index);
    }

    pub fn vending_stage_bag(&mut self, bag_slot: u16, unit_price: f64) {
        self.client
            .vending_stage_bag(bag_slot, unit_price.max(0.0) as u64);
    }

    pub fn vending_unstage(&mut self, sale_slot: u8) {
        self.client.vending_unstage(sale_slot);
    }

    pub fn vending_buy(
        &mut self,
        seller_id: String,
        slot: u8,
        quantity: u16,
        expected_unit_price: f64,
    ) {
        self.client.vending_buy(
            seller_id,
            slot,
            quantity,
            expected_unit_price.max(0.0) as u64,
        );
    }

    pub fn feedback_send(&mut self, text: String) {
        self.client.feedback_send(text);
    }

    /// `kind`: "create" | "apply" | "inspect" | "dissolve".
    pub fn guild_extra(&mut self, kind: String, a: String, b: String) {
        self.client.guild_extra(&kind, a, b);
    }

    /// `kind`: 0 Inspect, 1 Enemy, 2 Blocked.
    pub fn friend_extra(&mut self, name: String, kind: u8, present: bool) {
        self.client.friend_extra(name, kind, present);
    }

    /// `kind`: 0 Apply, 1 SetExpMode, 2 SetItemMode, 3..5 Inspect.
    pub fn team_extra(&mut self, kind: u8, arg: String, mode: u8) {
        self.client.team_extra(kind, arg, mode);
    }

    pub fn v3_status(&mut self) {
        self.client.v3_send(V3ActionRequest::Status);
    }

    pub fn v3_secret_realm(&mut self, id: String) {
        self.client.v3_send(V3ActionRequest::SecretRealmTravel(id));
    }

    pub fn v3_secret_realm_timed(&mut self, id: String, minutes: u32) {
        self.client
            .v3_send(V3ActionRequest::SecretRealmTravelTimed { id, minutes });
    }

    pub fn v3_land_scroll(&mut self, map_name: String) {
        self.client.v3_send(V3ActionRequest::LandScrollTravel(map_name));
    }

    pub fn v3_gacha_pull(&mut self, ten: bool) {
        self.client.v3_send(if ten {
            V3ActionRequest::GachaPull10
        } else {
            V3ActionRequest::GachaPull
        });
    }

    pub fn v3_tower_challenge(&mut self) {
        self.client.v3_send(V3ActionRequest::TowerChallenge);
    }

    pub fn v3_equip_title(&mut self, id: String) {
        self.client.v3_send(V3ActionRequest::EquipTitle(id));
    }

    pub fn v3_recycle_all(&mut self) {
        self.client.v3_send(V3ActionRequest::OneClickRecycle);
    }

    pub fn v3_recycle_bag_slot(&mut self, slot: u16) {
        self.client.v3_send(V3ActionRequest::RecycleBagSlot(slot));
    }

    pub fn v3_update_filter(&mut self, min_tier: u8, min_affixes: u8, min_gold_affixes: u8) {
        self.client.v3_send(V3ActionRequest::UpdateEquipFilter {
            min_tier,
            min_affixes,
            min_gold_affixes,
        });
    }

    pub fn v3_enchant_ordinary(&mut self, enchant_id: String, is_equip: bool, slot: u16) {
        let target = if is_equip { "equip" } else { "bag" };
        self.client
            .v3_send(V3ActionRequest::TempEnchantOrdinary(format!(
                "{enchant_id}@{target}:{slot}"
            )));
    }

    #[allow(clippy::too_many_arguments)]
    pub fn v3_update_filter_rule(
        &mut self,
        auto_recycle: bool,
        match_mode: u8,
        tier_mask: u8,
        slot_mask: u16,
        min_level: u16,
        min_affixes: u8,
        min_gold_affixes: u8,
        affix_mask: u32,
        affix_match_all: bool,
        affix_require_gold: bool,
        protect_enchanted: bool,
        protect_enhanced: bool,
    ) {
        self.client
            .v3_send(V3ActionRequest::UpdateEquipFilterRule(
                xlqy_core::v3_ui::UiEquipFilterRule {
                    auto_recycle,
                    match_mode,
                    tier_mask,
                    slot_mask,
                    min_level,
                    min_affixes,
                    min_gold_affixes,
                    affix_mask,
                    affix_match_all,
                    affix_require_gold,
                    protect_enchanted,
                    protect_enhanced,
                },
            ));
    }

    pub fn v3_filter_purify(&mut self, recipe_id: String, batches: f64) {
        self.client.v3_send(V3ActionRequest::FilterPurify {
            recipe_id,
            batches: batches.max(0.0) as u64,
        });
    }

    pub fn v3_alchemy_craft(&mut self, recipe_id: String, batches: f64) {
        self.client.v3_send(V3ActionRequest::AlchemyCraft {
            recipe_id,
            batches: batches.max(0.0) as u64,
        });
    }

    pub fn v3_material_repair(&mut self, scope: String) {
        self.client.v3_send(V3ActionRequest::MaterialRepair(scope));
    }

    pub fn v3_unlock_cosmetic(&mut self, id: String) {
        self.client.v3_send(V3ActionRequest::UnlockCosmetic(id));
    }

    pub fn v3_apply_cosmetic(&mut self, key: String) {
        self.client.v3_send(V3ActionRequest::ApplyCosmetic(key));
    }
}
