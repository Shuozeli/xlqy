//! Compiler for `items/pet_mount_progression.json`.

use crate::common::{str_vec, InputLoader};
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::{ensure, Result};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum ExchangeCostJson {
    Item { name: String, count: u16 },
    Numen { amount: i32 },
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SpringExchangeJson {
    id: String,
    label: String,
    cost: ExchangeCostJson,
    days: i32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SpringRulesJson {
    heal: i32,
    interval_secs: u16,
    max_days: i32,
    exchanges: Vec<SpringExchangeJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AptitudeLevelJson {
    level: u8,
    count: u16,
    bonus_pct: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AptitudeRulesJson {
    material: String,
    levels: Vec<AptitudeLevelJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MountTierLevelJson {
    tier: u8,
    count: u16,
    life: i32,
    attack: i32,
    defend: i32,
    accuracy: i32,
    dodge: i32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MountTierRulesJson {
    material: String,
    visual_effect_tier: u8,
    levels: Vec<MountTierLevelJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MountUpgradeStepJson {
    from_tier: u8,
    count: u16,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MountLineJson {
    id: String,
    profession: i32,
    members: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MountUpgradeRulesJson {
    material: String,
    steps: Vec<MountUpgradeStepJson>,
    lines: Vec<MountLineJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PetMountProgJson {
    format: String,
    schema_version: u32,
    #[serde(rename = "provenance")]
    _provenance: String,
    spring: SpringRulesJson,
    pet_aptitude: AptitudeRulesJson,
    mount_tier: MountTierRulesJson,
    mount_upgrade: MountUpgradeRulesJson,
}

pub fn compile_pet_mount_progression<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::PetMountProgressionTable<'a>>> {
    let src: PetMountProgJson = loader.read_json("items/pet_mount_progression.json")?;
    ensure!(
        src.format == "xlqy-pet-mount-progression" && src.schema_version == 2,
        "unsupported pet_mount_progression format/version"
    );
    let ex_offs: Vec<_> = src
        .spring
        .exchanges
        .iter()
        .map(|e| {
            let id = Some(b.create_string(&e.id));
            let label = Some(b.create_string(&e.label));
            let (cost_kind, cost_item_name, cost_item_count, cost_numen) = match &e.cost {
                ExchangeCostJson::Item { name, count } => (
                    fb::ExchangeCostKind::Item,
                    Some(b.create_string(name)),
                    *count,
                    0,
                ),
                ExchangeCostJson::Numen { amount } => {
                    (fb::ExchangeCostKind::Numen, None, 0, *amount)
                }
            };
            fb::SpringExchangeTable::create(
                b,
                &fb::SpringExchangeTableArgs {
                    id,
                    label,
                    cost_kind,
                    cost_item_name,
                    cost_item_count,
                    cost_numen,
                    days: e.days,
                },
            )
        })
        .collect();
    let apt_recs: Vec<_> = src
        .pet_aptitude
        .levels
        .iter()
        .map(|l| fb::AptitudeLevelRecord::new(l.level, l.count, l.bonus_pct))
        .collect();
    let mt_recs: Vec<_> = src
        .mount_tier
        .levels
        .iter()
        .map(|l| {
            fb::MountTierLevelRecord::new(
                l.tier, l.count, l.life, l.attack, l.defend, l.accuracy, l.dodge,
            )
        })
        .collect();
    let step_recs: Vec<_> = src
        .mount_upgrade
        .steps
        .iter()
        .map(|s| fb::MountUpgradeStepRecord::new(s.from_tier, s.count))
        .collect();
    let line_offs: Vec<_> = src
        .mount_upgrade
        .lines
        .iter()
        .map(|l| {
            let id = Some(b.create_string(&l.id));
            let members = Some(str_vec(b, &l.members));
            fb::MountLineDeclTable::create(
                b,
                &fb::MountLineDeclTableArgs {
                    id,
                    profession: l.profession,
                    members,
                },
            )
        })
        .collect();

    let format = Some(b.create_string(&src.format));
    let spring_exchanges = Some(b.create_vector(&ex_offs));
    let aptitude_material = Some(b.create_string(&src.pet_aptitude.material));
    let aptitude_levels = Some(b.create_vector(&apt_recs));
    let mount_tier_material = Some(b.create_string(&src.mount_tier.material));
    let mount_tier_levels = Some(b.create_vector(&mt_recs));
    let mount_upgrade_material = Some(b.create_string(&src.mount_upgrade.material));
    let mount_upgrade_steps = Some(b.create_vector(&step_recs));
    let mount_upgrade_lines = Some(b.create_vector(&line_offs));
    Ok(fb::PetMountProgressionTable::create(
        b,
        &fb::PetMountProgressionTableArgs {
            format,
            schema_version: src.schema_version,
            spring_heal: src.spring.heal,
            spring_interval_secs: src.spring.interval_secs,
            spring_max_days: src.spring.max_days,
            spring_exchanges,
            aptitude_material,
            aptitude_levels,
            mount_tier_material,
            mount_tier_visual_effect_tier: src.mount_tier.visual_effect_tier,
            mount_tier_levels,
            mount_upgrade_material,
            mount_upgrade_steps,
            mount_upgrade_lines,
        },
    ))
}

