use super::{
    EquipmentUpgradeMode, EquipmentUpgradePreview, EquipmentUpgradeReject, EquipmentUpgradeState,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EquipmentUpgradeStatRow {
    pub label: &'static str,
    pub before: i32,
    pub after: i32,
}

/// Everything the upgrade window paints, derived from the server preview.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EquipmentUpgradeView {
    /// 升级装备 or 锻造神器; the panel title and the confirm request follow it.
    pub mode: EquipmentUpgradeMode,
    pub title: &'static str,
    /// `升级为` / `锻造为` before the target name.
    pub target_label: &'static str,
    pub current_name: String,
    pub target_name: String,
    pub rows: Vec<EquipmentUpgradeStatRow>,
    /// 升级宝石, 金钱 and 元神 cost lines, each with the amount the player
    /// has; empty when there is no plan. A zero cost still shows its line.
    pub cost_lines: Vec<String>,
    /// Reject reason or the last result text, in the original wording.
    pub message: String,
    pub confirm_enabled: bool,
    pub target_template_id: String,
}

fn class_label(item_class: u8) -> &'static str {
    match item_class {
        1 => crate::tr!("法器"),
        2 => crate::tr!("宝器"),
        3 => crate::tr!("仙器"),
        4 => crate::tr!("神器"),
        _ => "",
    }
}

fn item_name(item: Option<&super::EquipmentUpgradeItem>) -> String {
    item.map(|item| {
        let name = crate::i18n::display_name(&item.name);
        crate::tr!("{}（{}级{}）", name, item.tier, class_label(item.item_class))
    })
        .unwrap_or_default()
}

/// The window's 升级宝石 (神器碎片 when forging), 坐骑材料, 金钱 and 元神
/// cost lines, each with the amount the player has; empty when the preview
/// holds no plan. A zero cost still shows its line. `display` gives an item
/// identity name's display text (the desktop's process name table, or a
/// web session's own catalogue).
pub fn cost_lines(
    preview: &EquipmentUpgradePreview,
    mode: EquipmentUpgradeMode,
    display: impl Fn(&str) -> String,
) -> Vec<String> {
    if preview.target.is_none() || preview.gem.is_empty() {
        return Vec::new();
    }
    let material_label = match mode {
        EquipmentUpgradeMode::Upgrade => crate::tr!("升级宝石"),
        EquipmentUpgradeMode::ForgeArtifact => crate::tr!("神器碎片"),
    };
    let mut lines = vec![crate::tr!(
        "{material_label}：{}×{}（现有{}个）",
        display(&preview.gem), preview.gem_count, preview.gem_available
    )];
    // 坐骑升级 also takes 坐骑灵羽 (pet/mount progression).
    if !preview.material.is_empty() {
        lines.push(crate::tr!(
            "坐骑材料：{}×{}（现有{}个）",
            display(&preview.material), preview.material_count, preview.material_available
        ));
    }
    lines.push(crate::tr!(
        "金钱：{}（现有{}）",
        preview.gold_cost, preview.gold_available
    ));
    lines.push(crate::tr!(
        "元神：{}（现有{}）",
        preview.numen_cost, preview.numen_available
    ));
    lines
}

/// `None` while the window is closed.
pub fn view(state: &EquipmentUpgradeState) -> Option<EquipmentUpgradeView> {
    if !state.open {
        return None;
    }
    let mode = state.mode;
    let (title, target_label) = match mode {
        EquipmentUpgradeMode::Upgrade => (mode.title(), crate::tr!("升级为")),
        EquipmentUpgradeMode::ForgeArtifact => (mode.title(), crate::tr!("锻造为")),
    };
    let Some(preview) = state.preview.as_ref() else {
        return Some(EquipmentUpgradeView {
            mode,
            title,
            target_label,
            ..EquipmentUpgradeView::default()
        });
    };
    let upgradable = preview.reject == EquipmentUpgradeReject::None && preview.target.is_some();
    let result_message = state
        .last_result
        .as_ref()
        .map(|result| result.message.clone())
        .filter(|message| !message.is_empty());
    Some(EquipmentUpgradeView {
        mode,
        title,
        target_label,
        current_name: item_name(preview.current.as_ref()),
        target_name: item_name(preview.target.as_ref()),
        rows: preview
            .stats
            .iter()
            .map(|change| EquipmentUpgradeStatRow {
                label: change.stat.label(),
                before: change.before,
                after: change.after,
            })
            .collect(),
        cost_lines: cost_lines(preview, mode, crate::i18n::display_name),
        message: result_message.unwrap_or_else(|| preview.message.clone()),
        confirm_enabled: upgradable && !state.pending_confirm && !state.awaiting_preview,
        target_template_id: preview
            .target
            .as_ref()
            .map(|item| item.template_id.clone())
            .unwrap_or_default(),
    })
}
