//! Quick-bar hover hints: KmStatus::DrawQuickItem/DrawQuickSkill call
//! `Item->DrawQuickHint(X, Y)` / `Skill->DrawQuickHint(X, Y)` for the occupied
//! slot under the cursor (Status.cpp:382-410). Empty slots show nothing.
//!
//! Both reuse the full hint renderers of the bag and the skill window; only
//! the anchor differs (the panel sits above the slot).
use bevy_egui::egui;

use super::{HudFrame, BOTTOM_Y};
use crate::screen_ui::{inventory, skills};

/// Top of the quick slots (`Init(.., 3, 37, 37, ..)`, Status.cpp:201/205).
const SLOT_TOP: f32 = BOTTOM_Y + 3.0;

/// KmItem::DrawQuickHint's line estimate (KmItem.cpp:343-346):
/// `1 + (m_Cost > 0) + (m_Num > 1) + (m_Level > 0) + (m_Life > 0) +
/// (m_Thew > 0) + (m_Mana > 0) + (m_Time > 0) + (m_Note[0] != 0)`.
/// `m_Time` is clamped to at least 1 on load (KmItem.cpp:124-126), so that
/// term is always counted.
pub(super) fn item_hint_lines(tooltip: &xlqy_core::ItemTooltip) -> usize {
    1 + usize::from(tooltip.sale_price > 0)
        + usize::from(tooltip.qty > 1)
        + usize::from(tooltip.req_level > 0)
        + usize::from(tooltip.life > 0 || tooltip.use_life > 0)
        + usize::from(tooltip.thew > 0 || tooltip.use_thew > 0)
        + usize::from(tooltip.mana > 0 || tooltip.use_mana > 0)
        + 1
        + usize::from(!tooltip.description.is_empty())
}

/// `X += m_X; Y += m_Y - H` with no edge flip (KmItem.cpp:339-349).
pub(super) fn item_origin(slot_x: f32, tooltip: &xlqy_core::ItemTooltip) -> (f32, f32) {
    (slot_x, SLOT_TOP - item_hint_lines(tooltip) as f32 * 12.0)
}

/// `X += m_X; Y += m_Y - H`, flipping to `X + 30 - W` past the canvas edge
/// (KmSkill.cpp:380-389). `H` is GetHintHeight: one 12px row per hint line.
pub(super) fn skill_origin(slot_x: f32, line_count: usize) -> (f32, f32) {
    let x = if slot_x + skills::hint::WIDTH > 800.0 {
        slot_x + 30.0 - skills::hint::WIDTH
    } else {
        slot_x
    };
    (x, SLOT_TOP - line_count as f32 * 12.0)
}

pub(super) fn item(
    ui: &egui::Ui,
    frame: &mut HudFrame<'_>,
    world: &crate::ui::WorldSnapshot,
    index: usize,
    slot_x: f32,
) {
    let Some(tooltip) = world
        .quick_items
        .iter()
        .find(|item| item.i == index as i64)
        .and_then(|item| xlqy_core::item_instance_tooltip(world, item))
    else {
        return;
    };
    let origin = item_origin(slot_x, &tooltip);
    let id = format!("hud.quick-item.{index}");
    // Size the layer to the source panel so egui's default Area size never
    // registers over the bar (see hud/tooltip.rs).
    let height = SLOT_TOP - origin.1;
    let rect = frame.rect(origin.0, origin.1, inventory::ITEM_HINT_WIDTH, height);
    egui::Area::new(format!("xlqy.screen.{id}.hint").into())
        .order(egui::Order::Tooltip)
        .interactable(false)
        .default_size(rect.size())
        .fixed_pos(rect.min)
        .show(ui.ctx(), |hint_ui| {
            hint_ui.set_min_size(rect.size());
            hint_ui.set_max_size(rect.size());
            inventory::paint_item_tooltip_at(hint_ui, frame, origin, &tooltip, &id, &id);
        });
}

pub(super) fn skill(
    ui: &egui::Ui,
    frame: &mut HudFrame<'_>,
    world: &crate::ui::WorldSnapshot,
    index: usize,
    skill_id: &str,
    slot_x: f32,
) {
    let Some(view) = xlqy_core::skill_view::skill_view_for(world, skill_id) else {
        return;
    };
    let lines = skills::hint::lines(&view, false);
    let origin = skill_origin(slot_x, lines.len());
    let id = format!("hud.quick-skill.{index}");
    skills::hint::paint_at(ui, frame, origin, &lines, &format!("{id}.tooltip"), &id);
}
