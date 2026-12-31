use super::EquipmentRecycleState;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EquipmentRecycleView {
    pub class_mask: u8,
    pub counts: [u16; 4],
    pub preview_items: u16,
    pub preview_gold: u64,
    pub preview_numen: u32,
    pub enhance_today: u16,
    pub enhance_cap: u16,
    pub refine_today: u16,
    pub refine_cap: u16,
    pub inlay_today: u16,
    pub inlay_cap: u16,
    pub can_recycle: bool,
    pub message: String,
    pub decompose_items: u16,
    pub can_decompose: bool,
    /// The stored 自动回收 settings (the server's last snapshot).
    pub auto: super::AutoRecycleSettings,
}

pub fn view(state: &EquipmentRecycleState) -> Option<EquipmentRecycleView> {
    if !state.open {
        return None;
    }
    let Some(snap) = &state.snapshot else {
        return Some(EquipmentRecycleView {
            class_mask: state.class_mask,
            counts: [0; 4],
            preview_items: 0,
            preview_gold: 0,
            preview_numen: 0,
            enhance_today: 0,
            enhance_cap: 2,
            refine_today: 0,
            refine_cap: 1,
            inlay_today: 0,
            inlay_cap: 1,
            can_recycle: false,
            message: String::new(),
            decompose_items: 0,
            can_decompose: false,
            auto: super::DEFAULT_AUTO_RECYCLE,
        });
    };
    Some(EquipmentRecycleView {
        class_mask: state.class_mask,
        counts: [
            snap.count_class1,
            snap.count_class2,
            snap.count_class3,
            snap.count_class4,
        ],
        preview_items: snap.preview_items,
        preview_gold: snap.preview_gold,
        preview_numen: snap.preview_numen,
        enhance_today: snap.enhance_today,
        enhance_cap: snap.enhance_cap,
        refine_today: snap.refine_today,
        refine_cap: snap.refine_cap,
        inlay_today: snap.inlay_today,
        inlay_cap: snap.inlay_cap,
        can_recycle: !state.pending_action && snap.preview_items > 0,
        message: snap.message.clone(),
        decompose_items: snap.decompose_items,
        can_decompose: !state.pending_action && snap.decompose_items > 0,
        // A never-configured filter shows the default choice, still off.
        auto: if snap.auto.class_mask == 0 && !snap.auto.enabled {
            super::DEFAULT_AUTO_RECYCLE
        } else {
            snap.auto
        },
    })
}

/// What one piece of 法器, 宝器, 仙器 and 神器 gives.
pub fn class_rewards() -> [&'static str; 4] {
    [
        crate::tr!("法器（绿）— 500钱 + 1元神 + 0.1%强化宝石"),
        crate::tr!("宝器（蓝）— 4千钱 + 10元神 + 0.8%强化宝石"),
        crate::tr!("仙器（紫）— 1万5千钱 + 35元神 + 6%强化宝石 / 1.5%属性宝石"),
        crate::tr!("神器（金）— 10万钱 + 150元神 + 25%强化宝石 / 20%属性宝石"),
    ]
}

#[cfg(test)]
#[path = "projection_tests.rs"]
mod tests;
