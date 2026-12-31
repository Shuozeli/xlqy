//! FlatBuffers decoders for equipment lines, inlay, recycle, and refine declarations.

use std::collections::HashMap;

use anyhow::{anyhow, Result};

use super::{opt_str, verify};
use crate::equipment_lines::declaration::{
    ClassDecl, CostDecl, Declaration as EquipLinesDecl, LineDecl, LintExceptionDecl, MemberDecl,
};
use crate::equipment_progression::inlay_declaration::{
    Declaration as InlayDecl, DeclaredInlayStat,
};
use crate::equipment_progression::recycle_declaration::{
    Declaration as RecycleDecl, RecycleClassRule, RecycleDailyCaps, RecycleItems,
};
use crate::equipment_progression::refine_declaration::{
    Declaration as RefineDecl, DeclaredPity, DeclaredSlots, DeclaredStat, DeclaredTier,
};

pub(crate) fn decode_equipment_lines(bytes: &[u8]) -> Result<EquipLinesDecl> {
    let root = verify(bytes)?;
    let t = root
        .equipment_lines()
        .ok_or_else(|| anyhow!("missing equipment_lines"))?;
    Ok(EquipLinesDecl {
        format: opt_str(t.format()),
        schema_version: t.schema_version(),
        provenance: HashMap::new(),
        classes: t
            .classes()
            .map(|v| {
                v.iter()
                    .map(|c| ClassDecl {
                        label: opt_str(c.label()),
                        item_class: c.item_class(),
                        gem: opt_str(c.gem()),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        costs: t
            .costs()
            .map(|v| {
                v.iter()
                    .map(|c| CostDecl {
                        tier: c.tier(),
                        class: opt_str(c.class_label()),
                        gem: opt_str(c.gem()),
                        count: c.count(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        lint_exceptions: t
            .lint_exceptions()
            .map(|v| {
                v.iter()
                    .map(|e| LintExceptionDecl {
                        from: opt_str(e.from_item()),
                        to: opt_str(e.to_item()),
                        stat: opt_str(e.stat()),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        lines: t
            .lines()
            .map(|v| {
                v.iter()
                    .map(|l| LineDecl {
                        id: opt_str(l.id()),
                        slot: opt_str(l.slot()),
                        profession: l.profession(),
                        gender: l.gender(),
                        upgradable: l.upgradable(),
                        members: l
                            .members()
                            .map(|mv| {
                                mv.iter()
                                    .map(|m| MemberDecl {
                                        item: opt_str(m.item()),
                                        name: opt_str(m.name()),
                                        tier: m.tier(),
                                    })
                                    .collect()
                            })
                            .unwrap_or_default(),
                        reason: l.has_reason().then(|| opt_str(l.reason())),
                    })
                    .collect()
            })
            .unwrap_or_default(),
    })
}

pub(crate) fn decode_equipment_inlay(bytes: &[u8]) -> Result<InlayDecl> {
    let root = verify(bytes)?;
    let t = root
        .equipment_inlay()
        .ok_or_else(|| anyhow!("missing equipment_inlay"))?;
    Ok(InlayDecl {
        format: opt_str(t.format()),
        schema_version: t.schema_version(),
        provenance: String::new(),
        stats: t
            .stats()
            .map(|v| {
                v.iter()
                    .map(|s| DeclaredInlayStat {
                        stat: opt_str(s.stat()),
                        gem: opt_str(s.gem()),
                        legacy_scroll: opt_str(s.legacy_scroll()),
                        tier: s.tier(),
                        base_cost: s.base_cost(),
                        value_per_stack: s.value_per_stack(),
                        weight: s.weight(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
    })
}

pub(crate) fn decode_equipment_recycle(bytes: &[u8]) -> Result<RecycleDecl> {
    let root = verify(bytes)?;
    let t = root
        .equipment_recycle()
        .ok_or_else(|| anyhow!("missing equipment_recycle"))?;
    Ok(RecycleDecl {
        format: opt_str(t.format()),
        schema_version: t.schema_version(),
        provenance: String::new(),
        daily_caps: RecycleDailyCaps {
            enhance_gem: t.cap_enhance_gem(),
            refine_stone: t.cap_refine_stone(),
            inlay_gem: t.cap_inlay_gem(),
        },
        items: RecycleItems {
            enhance_gem: opt_str(t.item_enhance_gem()),
            refine_stone: opt_str(t.item_refine_stone()),
            artifact_fragment: opt_str(t.item_artifact_fragment()),
            high_artifact_fragment: opt_str(t.item_high_artifact_fragment()),
            high_fragment_level: t.high_fragment_level(),
        },
        classes: t
            .classes()
            .map(|v| {
                v.iter()
                    .map(|c| RecycleClassRule {
                        item_class: c.item_class(),
                        gold: c.gold(),
                        numen: c.numen(),
                        guaranteed_artifact_fragment: c.guaranteed_artifact_fragment(),
                        enhance_gem_ppm: c.enhance_gem_ppm(),
                        refine_stone_ppm: c.refine_stone_ppm(),
                        inlay_gem_ppm: c.inlay_gem_ppm(),
                        artifact_fragment_ppm: c.artifact_fragment_ppm(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
    })
}

pub(crate) fn decode_equipment_refine(bytes: &[u8]) -> Result<RefineDecl> {
    let root = verify(bytes)?;
    let t = root
        .equipment_refine()
        .ok_or_else(|| anyhow!("missing equipment_refine"))?;
    Ok(RefineDecl {
        format: opt_str(t.format()),
        schema_version: t.schema_version(),
        provenance: String::new(),
        stone: opt_str(t.stone()),
        roll_cost: t.roll_cost(),
        lock_cost: t.lock_cost(),
        line_slots: t
            .line_slots()
            .map(|v| {
                v.iter()
                    .map(|s| DeclaredSlots {
                        item_class: s.item_class(),
                        lines: s.lines(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        tiers: t
            .tiers()
            .map(|v| {
                v.iter()
                    .map(|tr| DeclaredTier {
                        tier: opt_str(tr.tier()),
                        weight: tr.weight(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        pity: DeclaredPity {
            purple_after: t.pity_purple_after(),
            gold_after: t.pity_gold_after(),
        },
        broadcast_tier: opt_str(t.broadcast_tier()),
        stats: t
            .stats()
            .map(|v| {
                v.iter()
                    .map(|s| {
                        let mut values = HashMap::new();
                        if let Some(rv) = s.ranges() {
                            for r in rv.iter() {
                                values.insert(opt_str(r.tier()), [r.min_val(), r.max_val()]);
                            }
                        }
                        DeclaredStat {
                            stat: opt_str(s.stat()),
                            values,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default(),
    })
}
