//! Equipment progression windows of the touch panels, read from the shared
//! world states (`WorldSnapshot::equipment_*`) the server's snapshots fill.

use xlqy_core::i18n::DisplayNames;
use xlqy_core::world::WorldSnapshot;

use super::model::{
    SceneInlayRowView, SceneInlayView, SceneRecycleView, SceneRefineView, SceneUpgradeView,
};

pub(super) fn inlay(world: &WorldSnapshot, names: &DisplayNames) -> SceneInlayView {
    let state = &world.equipment_inlay;
    let mut view = SceneInlayView {
        open: state.open,
        pending: state.pending_action,
        ..SceneInlayView::default()
    };
    if let Some(snap) = state.snapshot.as_ref() {
        view.item_name = names.display(&snap.item_name).to_owned();
        view.item_class = snap.item_class;
        view.total_stacks = snap.total_stacks;
        view.message = snap.message.clone();
        view.rows = snap
            .rows
            .iter()
            .map(|r| SceneInlayRowView {
                stat_wire: r.stat.wire(),
                label: r.stat.label().to_owned(),
                tier: r.tier,
                gem: names.display(&r.gem).to_owned(),
                stacks: u32::from(r.stacks),
                total_bonus: r.total_bonus,
                next_bonus: r.next_bonus,
                next_cost: r.next_cost,
                gems_available: r.gems_available,
            })
            .collect();
    }
    view
}

pub(super) fn recycle(world: &WorldSnapshot) -> SceneRecycleView {
    let state = &world.equipment_recycle;
    let mut view = SceneRecycleView {
        open: state.open,
        pending: state.pending_action,
        class_mask: state.class_mask,
        ..SceneRecycleView::default()
    };
    if let Some(snap) = state.snapshot.as_ref() {
        view.class_mask = snap.class_mask;
        view.count_class1 = u32::from(snap.count_class1);
        view.count_class2 = u32::from(snap.count_class2);
        view.count_class3 = u32::from(snap.count_class3);
        view.count_class4 = u32::from(snap.count_class4);
        view.preview_items = u32::from(snap.preview_items);
        view.preview_gold_text = snap.preview_gold.to_string();
        view.preview_numen = snap.preview_numen;
        view.enhance_today = u32::from(snap.enhance_today);
        view.enhance_cap = u32::from(snap.enhance_cap);
        view.refine_today = u32::from(snap.refine_today);
        view.refine_cap = u32::from(snap.refine_cap);
        view.inlay_today = u32::from(snap.inlay_today);
        view.inlay_cap = u32::from(snap.inlay_cap);
        view.message = snap.message.clone();
    }
    view
}

pub(super) fn refine(world: &WorldSnapshot, names: &DisplayNames) -> SceneRefineView {
    let state = &world.equipment_refine;
    let mut view = SceneRefineView {
        open: state.open,
        pending: state.pending_action,
        lock_mask: state.lock_mask,
        ..SceneRefineView::default()
    };
    if let Some(snap) = state.snapshot.as_ref() {
        view.item_name = names.display(&snap.item_name).to_owned();
        view.item_class = snap.item_class;
        view.line_slots = snap.line_slots;
        view.lines = snap.lines.iter().map(|l| l.text()).collect();
        view.candidate = snap.candidate.iter().map(|l| l.text()).collect();
        view.stone = names.display(&snap.stone).to_owned();
        view.stone_cost = u32::from(snap.stone_cost);
        view.stones_available = snap.stones_available;
        view.rolls_since_purple = u32::from(snap.rolls_since_purple);
        view.purple_pity = u32::from(snap.purple_pity);
        view.rolls_since_gold = u32::from(snap.rolls_since_gold);
        view.gold_pity = u32::from(snap.gold_pity);
        view.message = snap.message.clone();
    }
    view
}

pub(super) fn upgrade(world: &WorldSnapshot, names: &DisplayNames) -> SceneUpgradeView {
    use xlqy_core::equipment_upgrade::{self as upgrade, EquipmentUpgradeMode};

    let state = &world.equipment_upgrade;
    let mut view = SceneUpgradeView {
        open: state.open,
        mode_title: state.mode.title().to_owned(),
        mode_is_forge: state.mode == EquipmentUpgradeMode::ForgeArtifact,
        switch_label: crate::game::other_upgrade_mode(state.mode)
            .title()
            .to_owned(),
        // The desktop window's 确定 rule.
        confirm_enabled: upgrade::view(state).is_some_and(|desktop| desktop.confirm_enabled),
        ..SceneUpgradeView::default()
    };
    if let Some(p) = state.preview.as_ref() {
        let name = |item: &Option<xlqy_core::equipment_upgrade::EquipmentUpgradeItem>| {
            item.as_ref()
                .map_or_else(String::new, |i| names.display(&i.name).to_owned())
        };
        view.current_name = name(&p.current);
        view.target_name = name(&p.target);
        view.gem = names.display(&p.gem).to_owned();
        view.gem_count = u32::from(p.gem_count);
        view.cost_lines = upgrade::cost_lines(p, state.mode, |name| names.display(name).to_owned());
        view.message = p.message.clone();
        view.stats = p
            .stats
            .iter()
            .map(|s| format!("{}: {} → {}", s.stat.label(), s.before, s.after))
            .collect();
    }
    view
}
