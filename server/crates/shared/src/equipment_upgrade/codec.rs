use super::model::*;
use crate::{
    models::{C2sMsg, S2cMsg},
    proto::wrapper::xlqy3::proto as p,
};
use anyhow::{anyhow, bail, Result};
use flatbuffers::{FlatBufferBuilder, UnionWIPOffset, WIPOffset};

const MAX_TEMPLATE_ID_BYTES: usize = 128;

fn action_to_wire(action: EquipmentUpgradeAction) -> p::EquipmentUpgradeAction {
    match action {
        EquipmentUpgradeAction::Preview => p::EquipmentUpgradeAction::Preview,
        EquipmentUpgradeAction::Confirm => p::EquipmentUpgradeAction::Confirm,
        EquipmentUpgradeAction::Close => p::EquipmentUpgradeAction::Close,
    }
}

fn action_from_wire(action: p::EquipmentUpgradeAction) -> Result<EquipmentUpgradeAction> {
    match action {
        p::EquipmentUpgradeAction::Preview => Ok(EquipmentUpgradeAction::Preview),
        p::EquipmentUpgradeAction::Confirm => Ok(EquipmentUpgradeAction::Confirm),
        p::EquipmentUpgradeAction::Close => Ok(EquipmentUpgradeAction::Close),
        _ => bail!("unknown equipment upgrade action"),
    }
}

fn mode_to_wire(mode: EquipmentUpgradeMode) -> p::EquipmentUpgradeMode {
    match mode {
        EquipmentUpgradeMode::Upgrade => p::EquipmentUpgradeMode::Upgrade,
        EquipmentUpgradeMode::ForgeArtifact => p::EquipmentUpgradeMode::ForgeArtifact,
    }
}

fn mode_from_wire(mode: p::EquipmentUpgradeMode) -> Result<EquipmentUpgradeMode> {
    match mode {
        p::EquipmentUpgradeMode::Upgrade => Ok(EquipmentUpgradeMode::Upgrade),
        p::EquipmentUpgradeMode::ForgeArtifact => Ok(EquipmentUpgradeMode::ForgeArtifact),
        _ => bail!("unknown equipment upgrade mode"),
    }
}

fn reject_to_wire(reject: EquipmentUpgradeReject) -> p::EquipmentUpgradeReject {
    match reject {
        EquipmentUpgradeReject::None => p::EquipmentUpgradeReject::EquipmentUpgradeRejectNone,
        EquipmentUpgradeReject::NotOpen => p::EquipmentUpgradeReject::NotOpen,
        EquipmentUpgradeReject::WrongClass => p::EquipmentUpgradeReject::WrongClass,
        EquipmentUpgradeReject::CraftSlotCount => p::EquipmentUpgradeReject::CraftSlotCount,
        EquipmentUpgradeReject::NotUpgradable => p::EquipmentUpgradeReject::NotUpgradable,
        EquipmentUpgradeReject::GemShort => p::EquipmentUpgradeReject::GemShort,
        EquipmentUpgradeReject::Stale => p::EquipmentUpgradeReject::Stale,
        EquipmentUpgradeReject::GoldShort => p::EquipmentUpgradeReject::GoldShort,
        EquipmentUpgradeReject::NumenShort => p::EquipmentUpgradeReject::NumenShort,
        EquipmentUpgradeReject::NotForgeable => p::EquipmentUpgradeReject::NotForgeable,
        EquipmentUpgradeReject::MaterialShort => p::EquipmentUpgradeReject::MaterialShort,
    }
}

fn reject_from_wire(reject: p::EquipmentUpgradeReject) -> Result<EquipmentUpgradeReject> {
    Ok(match reject {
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
        _ => bail!("unknown equipment upgrade reject"),
    })
}

const STATS: [(EquipmentUpgradeStat, p::EquipmentUpgradeStat); 11] = [
    (EquipmentUpgradeStat::PhysicalAttack, p::EquipmentUpgradeStat::PhysicalAttack),
    (EquipmentUpgradeStat::MagicAttack, p::EquipmentUpgradeStat::MagicAttack),
    (EquipmentUpgradeStat::PhysicalDefense, p::EquipmentUpgradeStat::PhysicalDefense),
    (EquipmentUpgradeStat::MagicDefense, p::EquipmentUpgradeStat::MagicDefense),
    (EquipmentUpgradeStat::Accuracy, p::EquipmentUpgradeStat::Accuracy),
    (EquipmentUpgradeStat::Dodge, p::EquipmentUpgradeStat::Dodge),
    (EquipmentUpgradeStat::Life, p::EquipmentUpgradeStat::Life),
    (EquipmentUpgradeStat::Thew, p::EquipmentUpgradeStat::Thew),
    (EquipmentUpgradeStat::Mana, p::EquipmentUpgradeStat::Mana),
    (EquipmentUpgradeStat::Durability, p::EquipmentUpgradeStat::Durability),
    (EquipmentUpgradeStat::RequiredLevel, p::EquipmentUpgradeStat::RequiredLevel),
];

fn stat_to_wire(stat: EquipmentUpgradeStat) -> p::EquipmentUpgradeStat {
    STATS.iter().find(|(model, _)| *model == stat).map(|(_, wire)| *wire).expect("stat table")
}

fn stat_from_wire(stat: p::EquipmentUpgradeStat) -> Result<EquipmentUpgradeStat> {
    STATS
        .iter()
        .find(|(_, wire)| *wire == stat)
        .map(|(model, _)| *model)
        .ok_or_else(|| anyhow!("unknown equipment upgrade stat"))
}

fn item_to_wire<'a>(
    b: &mut FlatBufferBuilder<'a>,
    item: Option<&EquipmentUpgradeItem>,
) -> Option<WIPOffset<p::EquipmentUpgradeItem<'a>>> {
    let item = item?;
    let template_id = b.create_string(&item.template_id);
    let name = b.create_string(&item.name);
    let line_id = b.create_string(&item.line_id);
    Some(p::EquipmentUpgradeItem::create(
        b,
        &p::EquipmentUpgradeItemArgs {
            template_id: Some(template_id),
            name: Some(name),
            line_id: Some(line_id),
            tier: item.tier,
            item_class: item.item_class,
        },
    ))
}

fn item_from_wire(item: p::EquipmentUpgradeItem<'_>) -> EquipmentUpgradeItem {
    EquipmentUpgradeItem {
        template_id: item.template_id().unwrap_or_default().to_owned(),
        name: item.name().unwrap_or_default().to_owned(),
        line_id: item.line_id().unwrap_or_default().to_owned(),
        tier: item.tier(),
        item_class: item.item_class(),
    }
}

fn enhance_to_wire<'a>(
    b: &mut FlatBufferBuilder<'a>,
    table: Option<&EnhanceTable>,
) -> Option<WIPOffset<p::EnhanceTable<'a>>> {
    let table = table?;
    let rows: Vec<_> = table
        .rows
        .iter()
        .map(|row| {
            p::EnhanceRow::new(
                row.gold_factor,
                row.numen_factor,
                row.gems,
                row.success_percent,
                row.failure_regress,
            )
        })
        .collect();
    let rows = b.create_vector(&rows);
    Some(p::EnhanceTable::create(
        b,
        &p::EnhanceTableArgs {
            rows: Some(rows),
            numen_divisor: table.numen_divisor,
            no_setback_star: table.no_setback_star,
            sure_below_star: table.sure_below_star,
            sure_available: table.sure_available,
        },
    ))
}

fn enhance_from_wire(table: p::EnhanceTable<'_>) -> EnhanceTable {
    EnhanceTable {
        rows: table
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
            .collect(),
        numen_divisor: table.numen_divisor(),
        no_setback_star: table.no_setback_star(),
        sure_below_star: table.sure_below_star(),
        sure_available: table.sure_available(),
    }
}

pub(crate) fn encode_c2s<'a>(
    b: &mut FlatBufferBuilder<'a>,
    msg: &C2sMsg,
) -> (p::AnyC2s, WIPOffset<UnionWIPOffset>) {
    let C2sMsg::EquipmentUpgrade {
        action,
        target_template_id,
        mode,
    } = msg
    else {
        unreachable!("only equipment upgrade commands enter this codec")
    };
    let target = b.create_string(target_template_id);
    let m = p::C2sEquipmentUpgrade::create(
        b,
        &p::C2sEquipmentUpgradeArgs {
            action: action_to_wire(*action),
            target_template_id: Some(target),
            mode: mode_to_wire(*mode),
        },
    );
    (p::AnyC2s::C2sEquipmentUpgrade, m.as_union_value())
}

pub(crate) fn decode_c2s(wrapper: p::C2sWrapper<'_>) -> Result<C2sMsg> {
    let m = wrapper
        .msg_as_c2s_equipment_upgrade()
        .ok_or_else(|| anyhow!("missing C2sEquipmentUpgrade"))?;
    let target_template_id = m.target_template_id().unwrap_or_default();
    if target_template_id.len() > MAX_TEMPLATE_ID_BYTES {
        bail!("invalid equipment upgrade target");
    }
    Ok(C2sMsg::EquipmentUpgrade {
        action: action_from_wire(m.action())?,
        target_template_id: target_template_id.to_owned(),
        mode: mode_from_wire(m.mode())?,
    })
}

pub(crate) fn encode_s2c<'a>(
    b: &mut FlatBufferBuilder<'a>,
    msg: &S2cMsg,
) -> (p::AnyS2c, WIPOffset<UnionWIPOffset>) {
    match msg {
        S2cMsg::EquipmentUpgradePreview(preview) => {
            let message = b.create_string(&preview.message);
            let current = item_to_wire(b, preview.current.as_ref());
            let target = item_to_wire(b, preview.target.as_ref());
            let gem = b.create_string(&preview.gem);
            let material = b.create_string(&preview.material);
            let mut stats = Vec::with_capacity(preview.stats.len());
            for change in &preview.stats {
                stats.push(p::EquipmentUpgradeStatChange::create(
                    b,
                    &p::EquipmentUpgradeStatChangeArgs {
                        stat: stat_to_wire(change.stat),
                        before: change.before,
                        after: change.after,
                    },
                ));
            }
            let stats = b.create_vector(&stats);
            let enhance = enhance_to_wire(b, preview.enhance.as_ref());
            let m = p::S2cEquipmentUpgradePreview::create(
                b,
                &p::S2cEquipmentUpgradePreviewArgs {
                    reject: reject_to_wire(preview.reject),
                    message: Some(message),
                    current,
                    target,
                    gem: Some(gem),
                    gem_count: preview.gem_count,
                    gem_available: preview.gem_available,
                    stats: Some(stats),
                    gold_cost: preview.gold_cost,
                    gold_available: preview.gold_available,
                    numen_cost: preview.numen_cost,
                    numen_available: preview.numen_available,
                    mode: mode_to_wire(preview.mode),
                    material: Some(material),
                    material_count: preview.material_count,
                    material_available: preview.material_available,
                    enhance,
                },
            );
            (p::AnyS2c::S2cEquipmentUpgradePreview, m.as_union_value())
        }
        S2cMsg::EquipmentUpgradeResult(result) => {
            let message = b.create_string(&result.message);
            let item = item_to_wire(b, result.item.as_ref());
            let gem = b.create_string(&result.gem);
            let m = p::S2cEquipmentUpgradeResult::create(
                b,
                &p::S2cEquipmentUpgradeResultArgs {
                    ok: result.ok,
                    reject: reject_to_wire(result.reject),
                    message: Some(message),
                    item,
                    gem: Some(gem),
                    gem_count: result.gem_count,
                    gold_spent: result.gold_spent,
                    numen_spent: result.numen_spent,
                    mode: mode_to_wire(result.mode),
                },
            );
            (p::AnyS2c::S2cEquipmentUpgradeResult, m.as_union_value())
        }
        _ => unreachable!("only equipment upgrade replies enter this codec"),
    }
}

pub(crate) fn decode_s2c(wrapper: p::S2cWrapper<'_>) -> Result<S2cMsg> {
    if let Some(m) = wrapper.msg_as_s2c_equipment_upgrade_preview() {
        let mut stats = Vec::new();
        for change in m.stats().iter().flatten() {
            stats.push(EquipmentUpgradeStatChange {
                stat: stat_from_wire(change.stat())?,
                before: change.before(),
                after: change.after(),
            });
        }
        return Ok(S2cMsg::EquipmentUpgradePreview(EquipmentUpgradePreview {
            reject: reject_from_wire(m.reject())?,
            message: m.message().unwrap_or_default().to_owned(),
            current: m.current().map(item_from_wire),
            target: m.target().map(item_from_wire),
            gem: m.gem().unwrap_or_default().to_owned(),
            gem_count: m.gem_count(),
            gem_available: m.gem_available(),
            stats,
            gold_cost: m.gold_cost(),
            gold_available: m.gold_available(),
            numen_cost: m.numen_cost(),
            numen_available: m.numen_available(),
            mode: mode_from_wire(m.mode())?,
            material: m.material().unwrap_or_default().to_owned(),
            material_count: m.material_count(),
            material_available: m.material_available(),
            enhance: m.enhance().map(enhance_from_wire),
        }));
    }
    let m = wrapper
        .msg_as_s2c_equipment_upgrade_result()
        .ok_or_else(|| anyhow!("missing equipment upgrade reply"))?;
    Ok(S2cMsg::EquipmentUpgradeResult(EquipmentUpgradeResult {
        ok: m.ok(),
        reject: reject_from_wire(m.reject())?,
        message: m.message().unwrap_or_default().to_owned(),
        item: m.item().map(item_from_wire),
        gem: m.gem().unwrap_or_default().to_owned(),
        gem_count: m.gem_count(),
        gold_spent: m.gold_spent(),
        numen_spent: m.numen_spent(),
        mode: mode_from_wire(m.mode())?,
    }))
}
