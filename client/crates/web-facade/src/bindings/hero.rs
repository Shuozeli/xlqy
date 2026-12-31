//! Facade API v2 for touch clients (phone, Android): every rule runs in Rust
//! (`xlqy_movement`, the desktop's walker and cast gate); the page forwards
//! input only. The v1 mobile entry points remain as deprecated shims over
//! the same rules.

use wasm_bindgen::prelude::wasm_bindgen;

use super::WebFacade;
use crate::game::{PressOutcome, PressResult};
use crate::projection::{self, CombatView};
use xlqy_app::ClientCommand;

/// Source quick-item slots (`Inventory::QUICK_SLOTS`).
pub const QUICK_ITEM_SLOTS: usize = 5;
/// `ItemContainer` codes of the wire schema (protocol/common.fbs).
const CONTAINER_BAG: u8 = 1;
const CONTAINER_QUICK: u8 = 2;

/// What a press did: `outcome`, and the local refusal kind and line when
/// it was refused (empty otherwise).
#[wasm_bindgen(getter_with_clone)]
pub struct PressView {
    pub outcome: PressOutcome,
    pub refusal: String,
    pub text: String,
}

impl From<PressResult> for PressView {
    fn from(result: PressResult) -> Self {
        Self {
            outcome: result.outcome,
            refusal: result
                .refusal
                .map(|r| r.kind().to_owned())
                .unwrap_or_default(),
            text: result.refusal.map(|r| r.text()).unwrap_or_default(),
        }
    }
}

fn clock(now_ms: f64) -> u64 {
    now_ms.max(0.0) as u64
}

#[wasm_bindgen]
impl WebFacade {
    /// Held stick, `dx`/`dy` in -1..1 (screen axes are world axes): aim at
    /// the farthest walkable point along it; re-aims retarget the live Run.
    pub fn stick(&mut self, dx: f32, dy: f32, now_ms: f64) {
        self.client.stick(dx, dy, clock(now_ms));
    }

    /// `[x, y]` a stick push along (`dx`, `dy`) would aim at (the farthest
    /// walkable point of the ray), for the HUD's ground marker.
    pub fn stick_aim(&self, dx: f32, dy: f32) -> Option<Vec<f32>> {
        self.client
            .stick_aim_point(dx, dy)
            .map(|point| vec![point.x, point.y])
    }

    /// The stick was let go: the Run ends at its next path point.
    pub fn stick_release(&mut self) {
        self.client.stick_release();
    }

    /// Walk to a world point (clears the locked target).
    pub fn tap_world(&mut self, x: f32, y: f32) {
        self.client.tap_world(x, y);
    }

    /// Approach and act (source `DoWithObject`): attack and lock an enemy,
    /// talk to an NPC, pick up a drop.
    pub fn tap_entity(&mut self, id: String) {
        self.client.tap_entity(&id);
    }

    /// F1..F10 (`slot` 0..9), source `UseQuickSkill`: while running the
    /// hero stops at its next point, while riding it dismounts, then casts.
    pub fn press_skill(&mut self, slot: u8) -> PressView {
        self.client.press_skill(slot).into()
    }

    /// The single 攻击 button: the 挂机助手 attack-slot order, else a swing.
    pub fn press_attack(&mut self) -> PressView {
        self.client.press_attack().into()
    }

    /// Bind a learned skill to quick-bar `slot` (0 = F1).
    pub fn quick_bar_assign(&mut self, skill_id: String, slot: u8) -> bool {
        self.client.quick_bar_assign(&skill_id, slot)
    }

    /// The first unbound quick-bar slot, if any.
    pub fn free_quick_slot(&self) -> Option<u8> {
        self.client.free_quick_slot()
    }

    /// 上坐骑 / 下坐骑.
    pub fn set_mount(&mut self, mounted: bool) {
        self.client.set_mount(mounted);
    }

    /// Use the item in quick-item slot `slot` (0..4, source `UseQuickItem`).
    pub fn use_quick_item(&mut self, slot: u8) {
        if usize::from(slot) < QUICK_ITEM_SLOTS {
            self.client
                .send_hero_command(ClientCommand::UseQuickItem { quick_slot: slot });
        }
    }

    /// 背包 `bag_slot` -> quick-item slot `quick_slot` (0..4). The server keeps
    /// only usable items there (`quick-items-only`, answered as a notice).
    pub fn move_bag_to_quick(&mut self, bag_slot: u8, quick_slot: u8) {
        if usize::from(quick_slot) < QUICK_ITEM_SLOTS {
            self.client.send_hero_command(ClientCommand::MoveItem {
                from_container: CONTAINER_BAG,
                from: bag_slot,
                to_container: CONTAINER_QUICK,
                to: quick_slot,
            });
        }
    }

    /// Quick-item slot `quick_slot` -> 背包 `bag_slot`.
    pub fn move_quick_to_bag(&mut self, quick_slot: u8, bag_slot: u8) {
        if usize::from(quick_slot) < QUICK_ITEM_SLOTS {
            self.client.send_hero_command(ClientCommand::MoveItem {
                from_container: CONTAINER_QUICK,
                from: quick_slot,
                to_container: CONTAINER_BAG,
                to: bag_slot,
            });
        }
    }

    /// The hero, quick bar (live cooldowns, costs, verdicts) and notices.
    pub fn combat_view(&self) -> Option<CombatView> {
        projection::project_combat(&self.client)
    }

    /// @deprecated Use `tap_world(x, y)`.
    pub fn walk_to_pos(&mut self, x: i32, y: i32) {
        self.client.tap_world(x as f32, y as f32);
    }

    /// @deprecated Use `tap_entity(id)`.
    pub fn attack_entity(&mut self, target_id: String) {
        self.client.tap_entity(&target_id);
    }

    /// @deprecated Use `tap_entity(id)`.
    pub fn talk_to_entity(&mut self, npc_id: String) {
        self.client.tap_entity(&npc_id);
    }

    /// @deprecated Use `tap_entity(id)`.
    pub fn pickup_drop(&mut self, drop_id: String) {
        self.client.tap_entity(&drop_id);
    }

    /// @deprecated Use `press_skill(slot)`. Runs the same local gate (quick
    /// bar, cooldown, cost, range) and stop/dismount-then-cast rule; the
    /// target point is resolved in Rust.
    pub fn use_skill(
        &mut self,
        skill_id: String,
        target_id: String,
        _target_x: u16,
        _target_y: u16,
    ) {
        let preferred = (!target_id.is_empty()).then_some(target_id.as_str());
        self.client.press_skill_at(&skill_id, preferred);
    }

    /// @deprecated Use `quick_bar_assign(skill_id, slot)`.
    pub fn assign_quick_skill(&mut self, skill_id: String, slot: u8) {
        self.client.quick_bar_assign(&skill_id, slot);
    }
}
