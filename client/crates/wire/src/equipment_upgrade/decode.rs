use crate::{decode::S2cKind, proto::wrapper::xlqy3::proto as p};
use xlqy_core::equipment_upgrade::{
    EnhanceRow, EnhanceTable, EquipmentUpgradeItem, EquipmentUpgradeMode, EquipmentUpgradePreview,
    EquipmentUpgradeReject, EquipmentUpgradeReply, EquipmentUpgradeResult, EquipmentUpgradeStat,
    EquipmentUpgradeStatChange,
};

fn mode(value: p::EquipmentUpgradeMode) -> Result<EquipmentUpgradeMode, String> {
    Ok(match value {
        p::EquipmentUpgradeMode::Upgrade => EquipmentUpgradeMode::Upgrade,
        p::EquipmentUpgradeMode::ForgeArtifact => EquipmentUpgradeMode::ForgeArtifact,
        other => return Err(format!("unknown equipment upgrade mode {}", other.0)),
    })
}

fn reject(value: p::EquipmentUpgradeReject) -> Result<EquipmentUpgradeReject, String> {
    Ok(match value {
        p::EquipmentUpgradeReject::EquipmentUpgradeRejectNone => EquipmentUpgradeReject::None,
        p::EquipmentUpgradeReject::NotOpen => EquipmentUpgradeReject::NotOpen,
        p::EquipmentUpgradeReject::WrongClass => EquipmentUpgradeReject::WrongClass,
        p::EquipmentUpgradeReject::CraftSlotCount => EquipmentUpgradeReject::CraftSlotCount,
        p::EquipmentUpgradeReject::NotUpgradable => EquipmentUpgradeReject::NotUpgradable,
        p::EquipmentUpgradeReject::GemShort => EquipmentUpgradeReject::GemShort,
        p::EquipmentUpgradeReject::Stale => EquipmentUpgradeReject::Stale,
        p::EquipmentUpgradeReject::GoldShort => EquipmentUpgradeReject::GoldShort,
        p::EquipmentUpgradeReject::NumenShort => EquipmentUpgradeReject::NumenShort,
        p::EquipmentUpgradeReject::NotForgeable => EquipmentUpgradeReject::NotForgeable,
        p::EquipmentUpgradeReject::MaterialShort => EquipmentUpgradeReject::MaterialShort,
        other => return Err(format!("unknown equipment upgrade reject {}", other.0)),
    })
}

fn stat(value: p::EquipmentUpgradeStat) -> Result<EquipmentUpgradeStat, String> {
    Ok(match value {
        p::EquipmentUpgradeStat::PhysicalAttack => EquipmentUpgradeStat::PhysicalAttack,
        p::EquipmentUpgradeStat::MagicAttack => EquipmentUpgradeStat::MagicAttack,
        p::EquipmentUpgradeStat::PhysicalDefense => EquipmentUpgradeStat::PhysicalDefense,
        p::EquipmentUpgradeStat::MagicDefense => EquipmentUpgradeStat::MagicDefense,
        p::EquipmentUpgradeStat::Accuracy => EquipmentUpgradeStat::Accuracy,
        p::EquipmentUpgradeStat::Dodge => EquipmentUpgradeStat::Dodge,
        p::EquipmentUpgradeStat::Life => EquipmentUpgradeStat::Life,
        p::EquipmentUpgradeStat::Thew => EquipmentUpgradeStat::Thew,
        p::EquipmentUpgradeStat::Mana => EquipmentUpgradeStat::Mana,
        p::EquipmentUpgradeStat::Durability => EquipmentUpgradeStat::Durability,
        p::EquipmentUpgradeStat::RequiredLevel => EquipmentUpgradeStat::RequiredLevel,
        other => return Err(format!("unknown equipment upgrade stat {}", other.0)),
    })
}

fn item(value: p::EquipmentUpgradeItem<'_>) -> EquipmentUpgradeItem {
    EquipmentUpgradeItem {
        template_id: value.template_id().unwrap_or_default().to_owned(),
        name: value.name().unwrap_or_default().to_owned(),
        line_id: value.line_id().unwrap_or_default().to_owned(),
        tier: value.tier(),
        item_class: value.item_class(),
    }
}

/// The client computes prices from this table, so a malformed one is refused
/// whole instead of showing a wrong price.
fn enhance(value: p::EnhanceTable<'_>) -> Result<EnhanceTable, String> {
    let rows: Vec<_> = value
        .rows()
        .iter()
        .flatten()
        .map(|row| EnhanceRow {
            gold_factor: row.gold_factor(),
            numen_factor: row.numen_factor(),
            gems: row.gems(),
            success_percent: row.success_percent(),
            failure_regress: row.failure_regress(),
        })
        .collect();
    let valid = !rows.is_empty()
        && value.numen_divisor() >= 1
        && rows
            .iter()
            .all(|row| row.gold_factor >= 0 && row.numen_factor >= 0 && row.success_percent <= 100);
    if !valid {
        return Err("malformed enhancement table".into());
    }
    Ok(EnhanceTable {
        rows,
        numen_divisor: value.numen_divisor(),
        no_setback_star: value.no_setback_star(),
        sure_below_star: value.sure_below_star(),
        sure_available: value.sure_available(),
    })
}

fn preview(value: p::S2cEquipmentUpgradePreview<'_>) -> Result<EquipmentUpgradeReply, String> {
    let mut stats = Vec::new();
    for change in value.stats().iter().flatten() {
        stats.push(EquipmentUpgradeStatChange {
            stat: stat(change.stat())?,
            before: change.before(),
            after: change.after(),
        });
    }
    Ok(EquipmentUpgradeReply::Preview(EquipmentUpgradePreview {
        reject: reject(value.reject())?,
        message: value.message().unwrap_or_default().to_owned(),
        current: value.current().map(item),
        target: value.target().map(item),
        gem: value.gem().unwrap_or_default().to_owned(),
        gem_count: value.gem_count(),
        gem_available: value.gem_available(),
        stats,
        gold_cost: value.gold_cost(),
        gold_available: value.gold_available(),
        numen_cost: value.numen_cost(),
        numen_available: value.numen_available(),
        mode: mode(value.mode())?,
        material: value.material().unwrap_or_default().to_owned(),
        material_count: value.material_count(),
        material_available: value.material_available(),
        enhance: value.enhance().map(enhance).transpose()?,
    }))
}

fn result(value: p::S2cEquipmentUpgradeResult<'_>) -> Result<EquipmentUpgradeReply, String> {
    Ok(EquipmentUpgradeReply::Result(EquipmentUpgradeResult {
        ok: value.ok(),
        reject: reject(value.reject())?,
        message: value.message().unwrap_or_default().to_owned(),
        item: value.item().map(item),
        gem: value.gem().unwrap_or_default().to_owned(),
        gem_count: value.gem_count(),
        gold_spent: value.gold_spent(),
        numen_spent: value.numen_spent(),
        mode: mode(value.mode())?,
    }))
}

/// Unknown reject or stat values fail closed as an invalid frame.
pub(crate) fn decode(wrapper: &p::S2cWrapper<'_>) -> S2cKind {
    let reply = if let Some(value) = wrapper.msg_as_s2c_equipment_upgrade_preview() {
        preview(value)
    } else if let Some(value) = wrapper.msg_as_s2c_equipment_upgrade_result() {
        result(value)
    } else {
        Err("missing equipment upgrade reply".into())
    };
    match reply {
        Ok(reply) => S2cKind::EquipmentUpgrade(reply),
        Err(error) => S2cKind::Invalid(error),
    }
}
