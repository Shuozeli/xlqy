//! Hover cards of 3.0 bag entries.

use super::*;
use xlqy_core::v3_ui::UiAffixLine;

pub(crate) fn item_usage_hint(name: &str, cat: V3ItemCategory) -> Option<&'static str> {
    if name.contains("兽魂石")
        || name.contains("灵泉露")
        || name.contains("坐骑灵羽")
    {
        Some(xlqy_core::tr!("用途：工坊·宠骑养成（支持身上与背包任选）"))
    } else if name.contains("强化宝石")
        || name.contains("强化保护")
        || name.contains("强化幸运符")
        || name.contains("强化灵符")
        || name.contains("宝石")
    {
        Some(xlqy_core::tr!("用途：工坊·装备/宠物读条强化、镶嵌或升级"))
    } else if cat == V3ItemCategory::Materials {
        Some(xlqy_core::tr!("用途：工坊·滤鼎提纯高阶灵砂 或 炼丹制符"))
    } else if cat == V3ItemCategory::PetsMounts {
        Some(xlqy_core::tr!("用途：左键出战 · 右键去工坊养成/冲星"))
    } else {
        None
    }
}

/// The random attributes of an entry.
fn affix_lines(affixes: &[UiAffixLine]) -> impl Iterator<Item = (String, Color32)> + '_ {
    affixes.iter().map(|affix| {
        let (mark, color) = if affix.is_gold { ("★ ", GOLD_BRIGHT) } else { ("• ", IVORY_INK) };
        (format!("{mark}{}", xlqy_core::i18n::display_stat_line(&affix.text())), color)
    })
}

/// A piece in 3.0's own bag shows what it is once worn, as every other item
/// does: attack, defence and what it asks of its wearer, not only its random
/// attributes.
pub(crate) fn build_v3_equip_hover_card(
    anchor: SourceRect,
    world: &xlqy_core::WorldSnapshot,
    eq: &UiEquipEntry,
) -> HoverCard {
    let (tier_lbl, tier_col, _) = tier_style(eq.tier);
    let mut name = xlqy_core::i18n::display_name(&eq.name);
    let mut lines: Vec<(String, Color32)> = Vec::new();
    if let Some(tooltip) = xlqy_core::v3_piece_tooltip(world, eq) {
        let mut hint = xlqy_core::item_hint::hint_lines(&tooltip).into_iter();
        name = hint.next().map_or(name, |line| line.text);
        lines.extend(hint.map(|line| (line.text, hint_color(line.tone))));
    } else {
        // The catalogue does not know it: only what the server said.
        lines.extend(affix_lines(&eq.affixes));
        if let Some(ref enc) = eq.enchant_label {
            let clean = clean_enchant_label(enc);
            let rem = format_remaining_duration_zh(eq.enchant_remaining_secs);
            lines.push((xlqy_core::tr!("附魔：{}（{}）", xlqy_core::i18n::display_stat_line(clean), rem), CYAN_ENCHANT));
        }
    }
    lines.push((xlqy_core::tr!("右键：去工坊附魔 / 摆摊 / 回收").to_string(), MUTED_JADE));
    HoverCard {
        anchor,
        title: format!("[{tier_lbl}] {name}"),
        title_color: tier_col,
        lines,
    }
}

pub(crate) fn build_v3_stack_hover_card(anchor: SourceRect, it: &UiStackEntry) -> HoverCard {
    let mut lines: Vec<(String, Color32)> = vec![(
        xlqy_core::tr!("{} · 数量 {}", it.category.label(), it.quantity),
        MUTED_JADE,
    )];
    lines.extend(affix_lines(&it.mount_affixes));
    if let Some(usage) = item_usage_hint(&it.name, it.category) {
        lines.push((usage.to_string(), CYAN_ENCHANT));
    }
    let hint = if it.name == "秘境卷轴" || it.name == "天兽令" {
        xlqy_core::tr!("左键使用 · 右键更多操作")
    } else if it.category == V3ItemCategory::PetsMounts {
        xlqy_core::tr!("左键出战 · 右键去工坊养成 / 摆摊")
    } else if matches!(it.category, V3ItemCategory::Materials | V3ItemCategory::GemsTalismans) {
        xlqy_core::tr!("右键直达工坊使用 / 摆摊")
    } else {
        xlqy_core::tr!("右键上架摆摊")
    };
    lines.push((hint.to_string(), GOLD_DIM));
    HoverCard {
        anchor,
        title: xlqy_core::i18n::display_name(&it.name),
        title_color: category_tag_color(it.category),
        lines,
    }
}
