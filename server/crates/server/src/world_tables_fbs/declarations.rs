//! FlatBuffers decoders for PK rules, default quick bar, and tower dungeon.

use std::collections::HashMap;

use anyhow::{anyhow, Result};
use xlqy3_shared::world_tables_fb as fb;

pub(crate) use super::trials::{decode_pet_mount_progression, decode_trials};
use super::{decode_rewards, opt_str, verify};
use crate::default_quick_bar::{
    Declaration as QuickBarDecl, ProfessionDecl, SlotDecl,
};
use crate::dungeon::strength::{BossTimes, FloorStrength, TowerStrength};
use crate::dungeon::{
    AddDecl, FloorDecl, LeaderboardDecl, PartyRules, Point, PortalDecl, ReturnPoint, SweepRules,
    TowerCatalogue, WeeklyChest as TowerWeeklyChest,
};
use crate::social::PkRulesDeclaration;

pub(super) fn decode_point(p: Option<&fb::PointU16>) -> Point {
    p.map(|pt| Point { x: pt.x(), y: pt.y() })
        .unwrap_or(Point { x: 0, y: 0 })
}

pub(crate) fn decode_pk_rules(bytes: &[u8]) -> Result<PkRulesDeclaration> {
    let root = verify(bytes)?;
    let t = root.pk_rules().ok_or_else(|| anyhow!("missing pk_rules"))?;
    Ok(PkRulesDeclaration {
        format: opt_str(t.format()),
        version: t.version(),
        provenance: String::new(),
        allow_feud: t.allow_feud(),
        red_name_value: t.red_name_value(),
        prison_pk_value: t.prison_pk_value(),
    })
}

pub(crate) fn decode_default_quick_bar(bytes: &[u8]) -> Result<QuickBarDecl> {
    let root = verify(bytes)?;
    let t = root
        .default_quick_bar()
        .ok_or_else(|| anyhow!("missing default_quick_bar"))?;
    let professions = t
        .professions()
        .map(|v| {
            v.iter()
                .map(|p| ProfessionDecl {
                    profession: opt_str(p.profession()),
                    slots: p
                        .slots()
                        .map(|sv| {
                            sv.iter()
                                .map(|s| SlotDecl {
                                    key: opt_str(s.key()),
                                    skill_id: opt_str(s.skill_id()),
                                    name: opt_str(s.name()),
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(QuickBarDecl {
        format: opt_str(t.format()),
        schema_version: t.schema_version(),
        provenance: HashMap::new(),
        professions,
    })
}

pub(crate) fn decode_tower(bytes: &[u8]) -> Result<TowerCatalogue> {
    let root = verify(bytes)?;
    let t = root.tower().ok_or_else(|| anyhow!("missing tower"))?;
    let mut floors = Vec::new();
    if let Some(fv) = t.floors() {
        for f in fv.iter() {
            floors.push(FloorDecl {
                floor: f.floor(),
                boss: opt_str(f.boss()),
                gatekeeper: f.gatekeeper(),
                adds: f
                    .adds()
                    .map(|av| {
                        av.iter()
                            .map(|a| AddDecl {
                                monster: opt_str(a.monster()),
                                count: a.count(),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                first_clear: decode_rewards(f.first_clear())?,
                all_time: decode_rewards(f.all_time())?,
            });
        }
    }
    let mut weekly_chests = Vec::new();
    if let Some(wv) = t.weekly_chests() {
        for w in wv.iter() {
            weekly_chests.push(TowerWeeklyChest {
                min_floor: w.min_floor(),
                rewards: decode_rewards(w.rewards())?,
            });
        }
    }
    Ok(TowerCatalogue {
        format: opt_str(t.format()),
        version: t.version(),
        base_map: opt_str(t.base_map()),
        time_limit_secs: t.time_limit_secs(),
        empty_grace_secs: t.empty_grace_secs(),
        strength: TowerStrength {
            boss: BossTimes {
                life_pct: t.boss_life_pct(),
                attack_pct: t.boss_attack_pct(),
                defence_pct: t.boss_defence_pct(),
            },
            gatekeeper_life_pct: t.gatekeeper_life_pct(),
            element_attack_pct: t.element_attack_pct(),
            floors: t
                .strength_floors()
                .map(|sf| {
                    sf.iter()
                        .map(|s| FloorStrength {
                            floor: s.floor(),
                            level: s.level(),
                            life: s.life(),
                            attack: s.attack(),
                            defence: s.defence(),
                            accuracy: s.accuracy(),
                            dodge: s.dodge(),
                        })
                        .collect()
                })
                .unwrap_or_default(),
        },
        gatekeeper_every: t.gatekeeper_every(),
        party: PartyRules {
            min: t.party_min(),
            max: t.party_max(),
            boss_hp_bonus_pct_per_extra_member: t.boss_hp_bonus_pct_per_extra_member(),
        },
        entry: decode_point(t.entry()),
        boss_spot: decode_point(t.boss_spot()),
        add_radius: t.add_radius(),
        return_point: ReturnPoint {
            map: opt_str(t.return_map()),
            x: t.return_x(),
            y: t.return_y(),
        },
        portal: PortalDecl {
            template_id: opt_str(t.portal_template_id()),
            name: opt_str(t.portal_name()),
            anchor_x: t.portal_anchor_x(),
            anchor_y: t.portal_anchor_y(),
        },
        sweep: SweepRules {
            below_last_week_best: t.sweep_below_last_week_best(),
            daily_floor_cap: t.sweep_daily_floor_cap(),
        },
        floors,
        weekly_chests,
        leaderboard: LeaderboardDecl {
            size: t.leaderboard_size(),
        },
    })
}
