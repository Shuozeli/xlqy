use crate::{decode::S2cKind, proto::wrapper::xlqy3::proto as p};
use xlqy_core::equipment_recycle::{AutoRecycleSettings, EquipmentRecycleSnapshot};

pub(crate) fn decode(wrapper: &p::S2cWrapper<'_>) -> S2cKind {
    match wrapper.msg_as_s2c_equipment_recycle_state() {
        Some(value) => S2cKind::EquipmentRecycle(EquipmentRecycleSnapshot {
            class_mask: value.class_mask(),
            count_class1: value.count_class1(),
            count_class2: value.count_class2(),
            count_class3: value.count_class3(),
            count_class4: value.count_class4(),
            preview_items: value.preview_items(),
            preview_gold: value.preview_gold(),
            preview_numen: value.preview_numen(),
            enhance_today: value.enhance_today(),
            enhance_cap: value.enhance_cap(),
            refine_today: value.refine_today(),
            refine_cap: value.refine_cap(),
            inlay_today: value.inlay_today(),
            inlay_cap: value.inlay_cap(),
            message: value.message().unwrap_or_default().to_owned(),
            decompose_items: value.decompose_items(),
            auto: AutoRecycleSettings {
                enabled: value.auto_enabled(),
                max_level: value.auto_max_level(),
                class_mask: value.auto_class_mask(),
            },
        }),
        None => S2cKind::Invalid("missing equipment recycle state".to_string()),
    }
}
