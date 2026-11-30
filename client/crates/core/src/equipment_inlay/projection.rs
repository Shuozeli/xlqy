use super::{EquipmentInlayReject, EquipmentInlayState};
use crate::equipment_progression::InlayStat;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EquipmentInlayRowView {
    pub stat: InlayStat,
    pub tier: u8,
    pub stat_label: String,
    pub gem: String,
    pub stacks: u16,
    pub total_bonus: i32,
    pub next_bonus: i32,
    pub next_cost: u32,
    pub gems_available: u32,
    pub can_inlay: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EquipmentInlayView {
    pub title: String,
    pub item_line: String,
    pub message: String,
    pub is_error: bool,
    pub rows: Vec<EquipmentInlayRowView>,
}

pub fn view(state: &EquipmentInlayState) -> Option<EquipmentInlayView> {
    if !state.open {
        return None;
    }
    let Some(snap) = &state.snapshot else {
        return Some(EquipmentInlayView {
            title: crate::tr!("宝石镶嵌").to_string(),
            item_line: crate::tr!("正在读取生活技能栏装备…").to_string(),
            message: String::new(),
            is_error: false,
            rows: Vec::new(),
        });
    };
    let can_accept_inlay = !state.pending_action
        && !matches!(
            snap.reject,
            EquipmentInlayReject::CraftEmpty
                | EquipmentInlayReject::CraftSlotCount
                | EquipmentInlayReject::NotInlayable
        );
    let item_line = if snap.item_name.is_empty() {
        crate::tr!("未放入可镶嵌的装备或坐骑").to_string()
    } else {
        crate::tr!(
            "当前目标：{}（已镶嵌 {} 次，无上限）",
            snap.item_name,
            snap.total_stacks
        )
    };
    let rows = snap
        .rows
        .iter()
        .map(|row| EquipmentInlayRowView {
            stat: row.stat,
            tier: row.tier,
            stat_label: row.stat.label().to_string(),
            gem: row.gem.clone(),
            stacks: row.stacks,
            total_bonus: row.total_bonus,
            next_bonus: row.next_bonus,
            next_cost: row.next_cost,
            gems_available: row.gems_available,
            can_inlay: can_accept_inlay && row.gems_available >= row.next_cost,
        })
        .collect();
    Some(EquipmentInlayView {
        title: crate::tr!("宝石镶嵌").to_string(),
        item_line,
        message: snap.message.clone(),
        is_error: snap.reject != EquipmentInlayReject::None,
        rows,
    })
}
