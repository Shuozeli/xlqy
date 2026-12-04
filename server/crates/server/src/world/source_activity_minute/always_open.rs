//! Remake rule: always-open treasure caves (user decision 2026-11-19,
//! "时间开放也一直都开放，用户想挂机就挂机"; docs/gameplay-overview.md §4.10).
//!
//! The source opens 七星洞二层 (`QiXingDong`, 13:00–14:00 and 20:00–22:00) and
//! 花雨洞二层 (`HuaYu2` 20:00–22:00, `NewShen` 13:00–14:00) only inside their
//! minute-script windows: the bosses and waves are temporary `AddMapNpc`
//! copies, the entry items/NPC refuse outside the window and the death
//! scripts pay only inside it. When the event calendar flags such an event
//! `always_open` (`data/operations/event_calendar.json`), the timed procedure
//! is not run and instead:
//!
//! * the event's `AddMapNpc` rows stay on the map as ordinary type-0
//!   monsters (origin [`NpcSpawnOrigin::AlwaysOpenActivity`]) that respawn
//!   after a kill at a random cell after their template's 复活时间, so the
//!   population is capped per map at the source wave sizes (rows of several
//!   always-open events on one map merge by the larger count);
//! * script copies of those names on that map (`AddMapNpc` in
//!   `骷髅战将.txt`) are not added, so kills never grow the population;
//! * `CheckTime` inside the entry scripts ([`entry_scripts`]) and inside
//!   every death script run for a kill on that map reports "inside the
//!   window", so 七宝卷轴/七宝神仙图/宝洞 传送 always admit and 魔魄, 神器碎片,
//!   keys and experience always pay.
//!
//! The source procedures and scripts are untouched; clearing the flag (or a
//! date range ending) removes the roster on the next minute pass and the
//! source windows apply again.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use rand::Rng;
use xlqy3_shared::models::{NpcInstance, NpcSpawnOrigin, NpcSpawnProvenance, S2cMsg};

use super::{
    World, HUA_YU_EVENING_BOSSES, HUA_YU_MAP, HUA_YU_NOON_BOSSES, QI_XING_BOSSES, QI_XING_MAP,
};
use crate::operations::calendar::{MinuteEvent, EVENTS};

/// Provenance file of every roster row.
const SOURCE_FILE: &str = r"Task\自动运行\每分钟脚本.txt";

/// Entry scripts of 七星洞二层 (`七星符` has no window; listed for clarity).
const QI_XING_ENTRY: &[&str] = &[r"task\物品\七星符.txt"];
/// Entry scripts of 花雨洞二层: both scrolls and the 宝洞 transporter.
const HUA_YU_ENTRY: &[&str] = &[
    r"task\物品\七宝卷轴.txt",
    r"task\物品\七宝神仙图.txt",
    r"task\宝洞\传送.txt",
];

/// Map, `AddMapNpc` rows and entry scripts of an always-open-capable event.
fn activity(
    event: MinuteEvent,
) -> Option<(
    &'static str,
    &'static [(&'static str, u32)],
    &'static [&'static str],
)> {
    match event {
        MinuteEvent::QiXingDong => Some((QI_XING_MAP, QI_XING_BOSSES, QI_XING_ENTRY)),
        MinuteEvent::HuaYuEvening => Some((HUA_YU_MAP, HUA_YU_EVENING_BOSSES, HUA_YU_ENTRY)),
        MinuteEvent::HuaYuNoon => Some((HUA_YU_MAP, HUA_YU_NOON_BOSSES, HUA_YU_ENTRY)),
        _ => None,
    }
}

/// Every map an always-open port can hold.
const MAPS: [&str; 2] = [QI_XING_MAP, HUA_YU_MAP];

fn spawn_id(map: &str, name: &str, slot: u32) -> String {
    format!("npc-spawn/always-open/{map}/{name}/{slot:03}")
}

fn normalize_script(path: &str) -> String {
    path.trim()
        .replace('/', "\\")
        .trim_start_matches('\\')
        .to_lowercase()
}

impl World {
    /// The server-local date the calendar is consulted for.
    fn always_open_date(&self) -> NaiveDate {
        crate::inventory::source_local_datetime_at(self.simulation_clock.unix_time_ms())
            .date_naive()
    }

    fn always_open_events(&self, date: NaiveDate) -> impl Iterator<Item = MinuteEvent> + '_ {
        EVENTS
            .iter()
            .map(|info| info.event)
            .filter(move |event| self.data.event_calendar.event_always_open(*event, date))
    }

    /// The capped roster of every permanently open map on `date`, by name.
    fn always_open_roster(
        &self,
        date: NaiveDate,
    ) -> BTreeMap<&'static str, BTreeMap<&'static str, u32>> {
        let mut roster: BTreeMap<_, BTreeMap<_, u32>> = BTreeMap::new();
        for (map, rows, _) in self.always_open_events(date).filter_map(activity) {
            let names = roster.entry(map).or_default();
            for (name, count) in rows {
                let cap = names.entry(*name).or_default();
                *cap = (*cap).max(*count);
            }
        }
        roster
    }

    /// Whether `map` is a permanently open activity map today.
    pub(crate) fn source_map_always_open(&self, map: &str) -> bool {
        let date = self.always_open_date();
        self.always_open_events(date)
            .filter_map(activity)
            .any(|(open, ..)| open == map)
    }

    /// Normalized ids of the entry scripts whose `CheckTime` is inside the
    /// window today.
    pub(crate) fn always_open_entry_scripts(&self) -> Vec<String> {
        let date = self.always_open_date();
        let mut scripts: Vec<String> = self
            .always_open_events(date)
            .filter_map(activity)
            .flat_map(|(_, _, entry)| entry.iter().map(|path| normalize_script(path)))
            .collect();
        scripts.sort();
        scripts.dedup();
        scripts
    }

    /// Whether a script `AddMapNpc`/`AddNpc` of `name` on `map` is replaced
    /// by the always-open roster.
    pub(crate) fn always_open_suppresses_script_spawn(&self, map: &str, name: &str) -> bool {
        self.always_open_roster(self.always_open_date())
            .get(map)
            .is_some_and(|names| names.contains_key(name))
    }

    /// Bring every always-open-capable map to its roster for `date`: add
    /// missing slots (a dead slot stays and respawns through the ordinary
    /// lifecycle) and remove slots that are no longer declared.
    pub(in crate::world) fn maintain_always_open_activities(
        &mut self,
        date: NaiveDate,
        rng: &mut impl Rng,
    ) {
        let roster = self.always_open_roster(date);
        for map_name in MAPS {
            let names = roster.get(map_name);
            let Some(map) = self.maps.get_mut(map_name) else {
                continue;
            };
            let wanted = |npc: &NpcInstance| {
                names
                    .and_then(|names| names.get(npc.template.name.as_str()))
                    .is_some_and(|count| npc.provenance.source_slot <= *count)
            };
            let mut removed = Vec::new();
            map.npcs.retain(|npc| {
                let keep =
                    npc.provenance.origin != NpcSpawnOrigin::AlwaysOpenActivity || wanted(npc);
                if !keep {
                    removed.push(npc.id.clone());
                }
                keep
            });
            for id in removed {
                map.broadcast(S2cMsg::NpcDespawned { id });
            }
            let Some(names) = names else {
                continue;
            };
            for (name, count) in names {
                let Some(mut template) = self
                    .data
                    .npc_templates
                    .get(&crate::world::template_id_for_name(name))
                    .cloned()
                else {
                    tracing::warn!(
                        map = map_name,
                        npc = name,
                        "always-open row has no template"
                    );
                    continue;
                };
                // A roster slot is a persistent map monster (type 0): it
                // respawns after its 复活时间 instead of expiring.
                if template.source_type != 0 {
                    std::sync::Arc::make_mut(&mut template).source_type = 0;
                }
                for slot in 1..=*count {
                    let spawn_id = spawn_id(map_name, name, slot);
                    let Some(map) = self.maps.get(map_name) else {
                        break;
                    };
                    if map.npcs.iter().any(|npc| npc.spawn_id == spawn_id) {
                        continue;
                    }
                    let Some(position) = self
                        .data
                        .passability
                        .random_source_npc_position(map_name, rng)
                    else {
                        tracing::warn!(map = map_name, npc = name, "no cell for always-open row");
                        break;
                    };
                    let npc = crate::world::source_instance(
                        template.clone(),
                        &spawn_id,
                        template.entity_kind,
                        &template.chr_file,
                        position.direction,
                        template.interaction,
                        template.source_action,
                        0,
                        0,
                        false,
                        position.x,
                        position.y,
                        NpcSpawnProvenance {
                            origin: NpcSpawnOrigin::AlwaysOpenActivity,
                            source_file: SOURCE_FILE.into(),
                            source_index: 0,
                            source_slot: slot,
                        },
                    );
                    let event = S2cMsg::NpcSpawned {
                        npc: crate::world::npc_view(&npc),
                    };
                    let map = self.maps.get_mut(map_name).expect("map checked above");
                    map.npcs.push(npc);
                    map.broadcast(event);
                }
            }
        }
    }
}
