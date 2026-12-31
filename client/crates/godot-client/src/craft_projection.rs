//! 制造 for the phone: the desktop 生活技能 view (`build_life_skill`) as JSON. Rules and texts stay in the shared crate.

use std::hash::{Hash, Hasher};

use serde_json::{json, Value};
use xlqy_core::craft_box;
use xlqy_core::craft_start::{needs_recipe, CRAFT_SLOTS};

use crate::mobile_snapshot_impl::strip_color_tags;
use crate::ui::{self, CraftPhase, WindowId};

pub(crate) fn hash_state<H: Hasher>(model: &ui::UiModel, world: &ui::WorldSnapshot, h: &mut H) {
    model.is_open(WindowId::LifeSkill).hash(h);
    world.item_locked.hash(h);
    world.craft_result_serial.hash(h);
    if let Some(result) = world.craft_result.as_ref() {
        (result.phase == CraftPhase::Pending).hash(h);
        result.ok.hash(h);
        result.remaining.hash(h);
        result.output_item.hash(h);
        result.reason.hash(h);
    }
}

fn icon<'a>(world: &'a ui::WorldSnapshot, name: &str) -> &'a str {
    world
        .item_defs
        .iter()
        .find(|def| def.name == name && !def.visual_asset_id.is_empty())
        .map_or("", |def| def.visual_asset_id.as_str())
}

fn result_text(result: &ui::CraftResult) -> String {
    if result.phase == CraftPhase::Pending {
        return xlqy_core::tr!("正在使用生活技能，请稍候").into();
    }
    let text = strip_color_tags(&xlqy_core::action_feedback::rejection_message(
        &result.reason,
    ));
    if result.ok && !result.output_item.is_empty() {
        format!(
            "{text}：{}",
            xlqy_core::i18n::display_name(&result.output_item)
        )
    } else {
        text
    }
}

pub(crate) fn project_craft(model: &ui::UiModel, world: &ui::WorldSnapshot) -> Value {
    let view = ui::build_life_skill(model, world);
    let action = view.selected_operation;
    let selected = view.recipes.get(view.selected_recipe).and_then(|shown| {
        world
            .craft_recipes
            .iter()
            .find(|recipe| recipe.action == action && recipe.recipe == shown.recipe)
    });
    let repeats = matches!(action, 5..=8);
    let mut slots: Vec<&ui::ItemInstance> =
        world.craft.iter().filter(|item| item.qty > 0).collect();
    slots.sort_by_key(|item| item.i);
    json!({
        "open": model.is_open(WindowId::LifeSkill),
        "selectedOp": action,
        "selectedRecipe": view.selected_recipe,
        // 镶嵌 has a gem list in the original and its own window here.
        "needsRecipe": needs_recipe(action) && !craft_box::needs_item(action),
        "repeats": repeats,
        "maxPieces": selected.filter(|_| repeats).map_or(0, |recipe| craft_box::max_pieces(world, recipe)),
        "blocked": craft_box::blocked_reason(model, world),
        "running": craft_box::craft_running(world),
        "remaining": world.craft_result.as_ref().map_or(0, |result| result.remaining),
        "capacity": CRAFT_SLOTS,
        "operations": view.operations.iter().map(|operation| json!({
            "action": operation.action,
            "label": operation.label,
        })).collect::<Vec<_>>(),
        "recipes": view.recipes.iter().enumerate().map(|(idx, recipe)| json!({
            "idx": idx,
            "action": recipe.action,
            "recipe": recipe.recipe,
            "outName": recipe.output_item_name,
            "outIcon": icon(world, &recipe.output_item_name),
            "outQty": recipe.output_quantity,
            "reqSkill": recipe.required_skill,
            "reqLevel": recipe.required_skill_level,
            "available": recipe.available,
            "reqs": recipe.requirements.iter().map(|need| json!({
                "name": need.item_name,
                "icon": icon(world, &need.item_name),
                "req": need.required,
                "owned": need.owned,
                "ok": need.owned >= u32::from(need.required),
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "slots": slots.into_iter().map(|item| crate::mobile_snapshot_impl::project_item(world, item)).collect::<Vec<_>>(),
        "result": world.craft_result.as_ref().map(|result| json!({
            "ok": result.ok,
            "text": result_text(result),
        })),
    })
}
