//! Item, skill and character details of the phone snapshot. Their text is the
//! desktop's own hint text (`item_hint`, `skill_hint`), so the two clients
//! cannot disagree about what an item does.

mod equipment;
mod fingerprint;
mod inspected;
mod skills;

pub(crate) use equipment::{equip_comparison, equip_slots};
pub(crate) use fingerprint::{hash_items, hash_viewer};
pub(crate) use inspected::{combat_rows, inspected_player};
pub(crate) use skills::{skill_bind_refusal, skill_hint, skill_point_refusal};

use serde_json::{json, Value};
use xlqy_core::item_hint::{hint_lines, HintTone};

use crate::ui;

const WU_XING: [&str; 6] = ["无", "金", "木", "水", "火", "土"];

pub(crate) fn wu_xing_name(index: i64) -> &'static str {
    usize::try_from(index)
        .ok()
        .and_then(|index| WU_XING.get(index))
        .copied()
        .unwrap_or("无")
}

/// The desktop hint colours, with purple and blue lifted for a dark card.
fn tone_color(tone: HintTone) -> &'static str {
    const CLASS: [&str; 7] = [
        "#ffffff", "#32ff32", "#46aaff", "#e664e6", "#ffc800", "#fafa00", "#ff4d00",
    ];
    match tone {
        HintTone::White => "#ffffff",
        HintTone::Red => "#ff5046",
        HintTone::Yellow => "#ffff00",
        HintTone::Cyan => "#00ffff",
        HintTone::Blue => "#46aaff",
        HintTone::Green => "#32ff32",
        HintTone::Purple => "#e664e6",
        HintTone::Class(index) => CLASS[usize::from(index).min(6)],
        HintTone::Description => "#80ff80",
    }
}

/// `[[text, "#rrggbb"], …]`, top to bottom.
pub(crate) fn item_hint(tooltip: &ui::ItemTooltip) -> Value {
    hint_lines(tooltip)
        .into_iter()
        .map(|line| json!([line.text, tone_color(line.tone)]))
        .collect()
}

/// The quest list in the desktop's groups: 未完成 first, then 已完成. A row is
/// `{label, depth}` for a heading or `{quest, depth}` for a quest index.
pub(crate) fn task_tree(quests: &[ui::Quest]) -> Vec<Value> {
    let quests: Vec<ui::QuestView> = quests
        .iter()
        .map(|quest| ui::QuestView {
            title: quest.title.clone(),
            status: quest.status.clone(),
            category: quest.category.clone(),
            hierarchy: quest.hierarchy.clone(),
            selected: false,
        })
        .collect();
    let mut rows = Vec::new();
    for (done, heading) in [
        (false, xlqy_core::tr!("未完成任务")),
        (true, xlqy_core::tr!("已完成任务")),
    ] {
        let group = xlqy_core::task_tree_rows(&quests, |quest| (quest.status == "已完成") == done);
        if group.is_empty() {
            continue;
        }
        rows.push(json!({ "label": heading, "depth": 0 }));
        rows.extend(group.into_iter().map(|row| match row {
            xlqy_core::TaskTreeRow::Node { depth, label, .. } => {
                json!({ "label": label, "depth": depth + 1 })
            }
            xlqy_core::TaskTreeRow::Quest { depth, index } => {
                json!({ "quest": index, "depth": depth + 1 })
            }
        }));
    }
    rows
}

#[cfg(test)]
#[path = "../details_projection_tests.rs"]
mod tests;
