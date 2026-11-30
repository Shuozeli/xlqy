use crate::{decode::S2cKind, proto::wrapper::xlqy3::proto as p};
use xlqy_core::equipment_inlay::{
    EquipmentInlayReject, EquipmentInlayRowSnapshot, EquipmentInlaySnapshot,
};
use xlqy_core::equipment_progression::InlayStat;

fn reject(value: p::EquipmentInlayReject) -> Result<EquipmentInlayReject, String> {
    Ok(match value {
        p::EquipmentInlayReject::EquipmentInlayRejectNone => EquipmentInlayReject::None,
        p::EquipmentInlayReject::CraftEmpty => EquipmentInlayReject::CraftEmpty,
        p::EquipmentInlayReject::CraftSlotCount => EquipmentInlayReject::CraftSlotCount,
        p::EquipmentInlayReject::NotInlayable => EquipmentInlayReject::NotInlayable,
        p::EquipmentInlayReject::InvalidStat => EquipmentInlayReject::InvalidStat,
        p::EquipmentInlayReject::GemShort => EquipmentInlayReject::GemShort,
        other => return Err(format!("unknown equipment inlay reject {}", other.0)),
    })
}

fn snapshot(value: p::S2cEquipmentInlayState<'_>) -> Result<EquipmentInlaySnapshot, String> {
    let rows = value
        .rows()
        .into_iter()
        .flatten()
        .map(|row| {
            let stat = InlayStat::from_wire(row.stat().0)
                .ok_or_else(|| format!("unknown inlay stat {}", row.stat().0))?;
            Ok(EquipmentInlayRowSnapshot {
                stat,
                tier: row.tier(),
                gem: row.gem().unwrap_or_default().to_owned(),
                stacks: row.stacks(),
                total_bonus: row.total_bonus(),
                next_bonus: row.next_bonus(),
                next_cost: row.next_cost(),
                gems_available: row.gems_available(),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(EquipmentInlaySnapshot {
        reject: reject(value.reject())?,
        message: value.message().unwrap_or_default().to_owned(),
        item_name: value.item_name().unwrap_or_default().to_owned(),
        item_class: value.item_class(),
        total_stacks: value.total_stacks(),
        rows,
    })
}

pub(crate) fn decode(wrapper: &p::S2cWrapper<'_>) -> S2cKind {
    match wrapper
        .msg_as_s2c_equipment_inlay_state()
        .ok_or_else(|| "missing equipment inlay state".to_string())
        .and_then(snapshot)
    {
        Ok(snapshot) => S2cKind::EquipmentInlay(snapshot),
        Err(error) => S2cKind::Invalid(error),
    }
}
