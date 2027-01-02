//! Authoritative source map regions and NPC travel portals.
//!
//! The browser submits only an opaque portal identity. Geometry, source map,
//! destination, price, ascension/task requirements, provider proximity, and
//! map PK mode all come from the converted Windows data catalogue.

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use xlqy3_shared::models::{EntityInteraction, EntityKind, EntityState, NpcInstance, PlayerState};

use crate::world::{NPC_TALK_RANGE_X, NPC_TALK_RANGE_Y};

mod markers;

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
pub(crate) struct SourcePoint(pub(crate) i32, pub(crate) i32);

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SourceMapRule {
    pub(crate) name: String,
    pub(crate) pk_mode: u8,
    #[serde(default)]
    pub(crate) source: String,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SourceDestination {
    pub(crate) map: String,
    pub(crate) x: u16,
    pub(crate) y: u16,
    pub(crate) direction: u8,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct SourceTaskRequirement {
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) any_of: Vec<i32>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct SourcePortalRequirements {
    #[serde(default)]
    pub(crate) gold: u64,
    #[serde(default)]
    pub(crate) nearby_npc: String,
    #[serde(default)]
    pub(crate) min_ascension_class: u8,
    #[serde(default)]
    pub(crate) task_logs: Vec<SourceTaskRequirement>,
    #[serde(default)]
    pub(crate) failure_message: String,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum SourcePortalKind {
    Region,
    Npc,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct SourcePortal {
    pub(crate) id: String,
    pub(crate) kind: SourcePortalKind,
    pub(crate) map: String,
    #[serde(default)]
    pub(crate) provider: String,
    #[serde(default)]
    pub(crate) quad: Vec<SourcePoint>,
    pub(crate) action_kind: String,
    /// Source trap script (`\\trap\\...`) run by `NM_RUN_SCRIPT`.
    #[serde(default)]
    pub(crate) script: String,
    pub(crate) destination: Option<SourceDestination>,
    #[serde(default)]
    pub(crate) requirements: SourcePortalRequirements,
}

#[derive(Debug, Deserialize)]
pub(crate) struct SourcePortalFile {
    pub(crate) version: u32,
    pub(crate) maps: Vec<SourceMapRule>,
    pub(crate) regions: Vec<SourcePortal>,
    pub(crate) npc_portals: Vec<SourcePortal>,
}

/// Validated, immutable portal catalogue shared by every authenticated session.
#[derive(Debug, Clone, Default)]
pub struct SourcePortalCatalogue {
    maps: HashMap<String, SourceMapRule>,
    /// Stable web preload order for the source `GetMapByName` substring
    /// fallback. Every selected `GetMapNpc` argument is a complete map name,
    /// so its exact lookup is independent of the Windows server's dynamic
    /// first-load `m_MapList` order.
    map_order: Vec<String>,
    portals: HashMap<String, SourcePortal>,
    regions_by_map: HashMap<String, Vec<String>>,
    /// Region identities in catalogue order. Only tests read it since the
    /// server cross-map planner left with 任务挂机 (2026-11-23).
    #[cfg_attr(not(test), allow(dead_code))]
    region_order: Vec<String>,
}

/// A trap region the player stepped into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrapRegion {
    pub id: String,
    /// A plain map transition (handled like `UsePortal`).
    pub transition: bool,
    /// Source trap script path, empty when the catalogue has none.
    pub script: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorizedPortal {
    pub id: String,
    pub from_map: String,
    pub destination_map: String,
    pub destination_x: u16,
    pub destination_y: u16,
    pub direction: u8,
    pub cost_gold: u64,
}

/// A gate to walk into at `place`, or a person who takes one there.
#[cfg(test)]
pub(crate) struct WayBetweenMaps<'a> {
    pub id: &'a str,
    pub from: &'a str,
    pub to: &'a str,
    pub provider: &'a str,
    pub place: (u16, u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortalError {
    UnknownPortal,
    InvalidState,
    WrongMap,
    OutsideRegion,
    ProviderUnavailable,
    UnsupportedScript,
    RequirementNotMet,
    InsufficientGold,
    UnknownDestination,
}

impl PortalError {
    pub fn reason(self) -> &'static str {
        match self {
            Self::UnknownPortal => "unknown-portal",
            Self::InvalidState => "invalid-state",
            Self::WrongMap => "wrong-map",
            Self::OutsideRegion => "outside-region",
            Self::ProviderUnavailable => "provider-unavailable",
            Self::UnsupportedScript => "scripted-region",
            Self::RequirementNotMet => "requirement-not-met",
            Self::InsufficientGold => "insufficient-gold",
            Self::UnknownDestination => "unknown-map",
        }
    }
}

impl SourcePortalCatalogue {
    pub fn load(data_dir: &Path) -> Result<Self> {
        let path = data_dir.join(crate::world_tables_fbs::WORLD_TABLES_FILE);
        let raw = std::fs::read(&path)
            .with_context(|| format!("read source portal catalogue {}", path.display()))?;
        let source = crate::world_tables_fbs::world_maps::decode_teleport(&raw)
            .with_context(|| format!("decode source portal catalogue {}", path.display()))?;
        if source.version != 1 {
            bail!(
                "unsupported source portal catalogue version {}",
                source.version
            );
        }

        let mut maps = HashMap::with_capacity(source.maps.len());
        let mut map_order = Vec::with_capacity(source.maps.len());
        for map in source.maps {
            if map.name.is_empty() || map.pk_mode > 7 || map.source.is_empty() {
                bail!("invalid map rule for '{}'", map.name);
            }
            map_order.push(map.name.clone());
            if maps.insert(map.name.clone(), map).is_some() {
                bail!("duplicate portal map rule");
            }
        }
        if maps.is_empty() {
            bail!("source portal catalogue has no maps");
        }

        let mut portals = HashMap::new();
        let mut regions_by_map: HashMap<String, Vec<String>> = HashMap::new();
        let mut region_order = Vec::new();
        for portal in source.regions.into_iter().chain(source.npc_portals) {
            validate_portal(&portal, &maps)?;
            if portal.kind == SourcePortalKind::Region {
                regions_by_map
                    .entry(portal.map.clone())
                    .or_default()
                    .push(portal.id.clone());
                region_order.push(portal.id.clone());
            }
            if portals.insert(portal.id.clone(), portal).is_some() {
                bail!("duplicate source portal identity");
            }
        }
        if portals.is_empty() {
            bail!("source portal catalogue has no regions or portals");
        }

        Ok(Self {
            maps,
            map_order,
            portals,
            regions_by_map,
            region_order,
        })
    }

    pub fn map_count(&self) -> usize {
        self.maps.len()
    }

    pub fn portal_count(&self) -> usize {
        self.portals.len()
    }

    pub fn region_count(&self) -> usize {
        self.regions_by_map.values().map(Vec::len).sum()
    }

    /// Every way from one map to another that costs no more than a few coins.
    #[cfg(test)]
    pub(crate) fn ways(&self) -> Vec<WayBetweenMaps<'_>> {
        let mut portals: Vec<_> = self.portals.values().collect();
        portals.sort_by(|a, b| (&a.provider, &a.id).cmp(&(&b.provider, &b.id)));
        let ways = portals
            .into_iter()
            .filter(|portal| portal.action_kind == "transition");
        ways.filter_map(|portal| {
            let centre = |of: fn(&SourcePoint) -> i32| {
                let sum: i32 = portal.quad.iter().map(of).sum();
                u16::try_from(sum / portal.quad.len().max(1) as i32).unwrap_or(0)
            };
            Some(WayBetweenMaps {
                id: &portal.id,
                from: &portal.map,
                to: &portal.destination.as_ref()?.map,
                provider: &portal.provider,
                place: (centre(|point| point.0), centre(|point| point.1)),
            })
        })
        .collect()
    }

    /// Source `KsMap::IsInTrap`: return true when the point is inside any
    /// trap quad on the exact current map. Empty/unknown maps return false.
    pub(crate) fn contains_trap(&self, map_name: &str, x: u16, y: u16) -> bool {
        self.regions_by_map.get(map_name).is_some_and(|region_ids| {
            region_ids.iter().any(|id| {
                self.portals.get(id).is_some_and(|portal| {
                    let Ok(quad) = <[SourcePoint; 4]>::try_from(portal.quad.as_slice()) else {
                        return false;
                    };
                    source_quad_contains(quad, x, y)
                })
            })
        })
    }

    /// Source `KmMapTrap::Get`: the first trap region (in source order) whose
    /// quad contains the point on this map. The original client checks this
    /// on reaching every path point and sends `NM_RUN_SCRIPT`.
    pub(crate) fn trap_at(&self, map_name: &str, x: u16, y: u16) -> Option<TrapRegion> {
        let region_ids = self.regions_by_map.get(map_name)?;
        region_ids.iter().find_map(|id| {
            let portal = self.portals.get(id)?;
            let quad = <[SourcePoint; 4]>::try_from(portal.quad.as_slice()).ok()?;
            source_quad_contains(quad, x, y).then(|| TrapRegion {
                id: portal.id.clone(),
                transition: portal.action_kind == "transition",
                script: portal.script.clone(),
            })
        })
    }

    /// Resolve the selected client's trap hit (`client_script` from its own
    /// `.map`) to the action the server runs. The original server simply runs
    /// the named script (`RecvRunScript`); a server region on the same map
    /// with the same script that also contains the point keeps the typed
    /// `UsePortal` transition, otherwise the script itself runs.
    pub(crate) fn client_trap_action(
        &self,
        map_name: &str,
        x: u16,
        y: u16,
        client_script: &str,
    ) -> TrapRegion {
        let canonical = |script: &str| {
            script
                .trim()
                .replace('/', "\\")
                .trim_start_matches('\\')
                .to_lowercase()
        };
        let wanted = canonical(client_script);
        self.regions_by_map
            .get(map_name)
            .and_then(|region_ids| {
                region_ids.iter().find_map(|id| {
                    let portal = self.portals.get(id)?;
                    let quad = <[SourcePoint; 4]>::try_from(portal.quad.as_slice()).ok()?;
                    (canonical(&portal.script) == wanted && source_quad_contains(quad, x, y)).then(
                        || TrapRegion {
                            id: portal.id.clone(),
                            transition: portal.action_kind == "transition",
                            script: portal.script.clone(),
                        },
                    )
                })
            })
            .unwrap_or_else(|| TrapRegion {
                id: format!("client-trap/{map_name}/{wanted}"),
                transition: false,
                script: client_script.to_string(),
            })
    }

    pub fn pk_mode(&self, map_name: &str) -> u8 {
        self.maps.get(map_name).map_or(1, |map| map.pk_mode)
    }

    /// Resolve the selected `GetMapByName` input. Exact display names win (all
    /// shipped `GetMapNpc` calls use them); the case-sensitive substring form
    /// uses stable web preload order for non-corpus/debug calls. The Borland
    /// helper does not match an empty needle.
    pub(crate) fn resolve_source_map_name(&self, query: &str) -> Option<&str> {
        (!query.is_empty()).then_some(())?;
        if let Some(map) = self.maps.get(query) {
            return Some(map.name.as_str());
        }
        self.map_order
            .iter()
            .find(|name| name.contains(query))
            .map(String::as_str)
    }

    /// Replay the Windows server's `GetMapByName` lookup against the retained
    /// full `KsMap::m_Name` path. The original scans loaded-map order and uses
    /// a case-sensitive substring search, so `\比武场.map` selects 比武场
    /// without accidentally matching 小比武场. Catalogue paths use `/`; only
    /// path separators are normalized here, not case or any other byte.
    pub(crate) fn resolve_loaded_map_name(&self, query: &str) -> Option<&str> {
        self.matching_loaded_map_names(query).into_iter().next()
    }

    /// Replay the complete `LoadNpcOnMap` / `FreeNpcOnMap` traversal rather
    /// than `GetMapByName`'s first-match lookup. Windows scans every loaded
    /// `KsMap::m_Name` in list order and applies the reset to every
    /// case-sensitive substring match.
    pub(crate) fn matching_loaded_map_names(&self, query: &str) -> Vec<&str> {
        if query.is_empty() {
            return Vec::new();
        }
        let query = query.replace('\\', "/");
        self.map_order
            .iter()
            .filter_map(|name| {
                let map = self.maps.get(name)?;
                map.source
                    .replace('\\', "/")
                    .contains(&query)
                    .then_some(map.name.as_str())
            })
            .collect()
    }

    /// Resolve the selected server's `\map\region\name.map` spelling to the
    /// authoritative display/map identity. The generated catalogue retains
    /// the exact `Usr/GameServer/map/...` source path for all 92 maps.
    pub fn resolve_script_map(&self, source_path: &str) -> Option<&str> {
        let canonical = canonical_map_path(source_path)?;
        self.maps.values().find_map(|map| {
            (canonical_map_path(&map.source).as_deref() == Some(canonical.as_str()))
                .then_some(map.name.as_str())
        })
    }

    /// Resolve either the web's canonical map identity or a retained Windows
    /// map-file spelling from durable return/fixed-map state.
    pub fn resolve_map_reference(&self, reference: &str) -> Option<&str> {
        self.maps
            .get(reference)
            .map(|map| map.name.as_str())
            .or_else(|| self.resolve_script_map(reference))
    }

    /// Replay `strncmp(Spc->m_MapFile, Mpc->m_MapFile, 10) == 0`.
    ///
    /// The selected server stores paths such as `\map\华东\杭州城.map` in
    /// CP936. Ten bytes therefore identify the source region prefix rather
    /// than requiring the same display map. Unknown or unrepresentable paths
    /// fail closed instead of being treated as a shared region.
    pub(crate) fn source_recall_region_matches(&self, left_map: &str, right_map: &str) -> bool {
        let prefix = |name: &str| {
            let source = &self.maps.get(name)?.source;
            let normalized = source.trim().replace('\\', "/");
            let relative = normalized
                .strip_prefix("map/")
                .or_else(|| normalized.split_once("/map/").map(|(_, tail)| tail))?;
            if relative.is_empty() {
                return None;
            }
            let map_file = format!(r"\map\{}", relative.replace('/', r"\"));
            let (encoded, _, had_errors) = encoding_rs::GBK.encode(&map_file);
            (!had_errors && encoded.len() >= 10).then(|| encoded[..10].to_vec())
        };
        match (prefix(left_map), prefix(right_map)) {
            (Some(left), Some(right)) => left == right,
            _ => false,
        }
    }

    /// The first plain-transition trap region (catalogue order) from
    /// `from_map` to `to_map` without requirements: its id and the centre of
    /// its quad (tests that walk a character into a real portal).
    #[cfg(test)]
    pub(crate) fn plain_region_portal(
        &self,
        from_map: &str,
        to_map: &str,
    ) -> Option<(String, (u16, u16))> {
        self.region_order
            .iter()
            .filter_map(|id| self.portals.get(id))
            .find(|portal| {
                let requirements = &portal.requirements;
                portal.kind == SourcePortalKind::Region
                    && portal.map == from_map
                    && portal.action_kind == "transition"
                    && portal.quad.len() == 4
                    && portal
                        .destination
                        .as_ref()
                        .is_some_and(|destination| destination.map == to_map)
                    && requirements.gold == 0
                    && requirements.nearby_npc.is_empty()
                    && requirements.min_ascension_class == 0
                    && requirements.task_logs.is_empty()
                    && requirements.failure_message.is_empty()
            })
            .map(|portal| {
                let (sum_x, sum_y) = portal.quad.iter().fold((0i64, 0i64), |sum, point| {
                    (sum.0 + i64::from(point.0), sum.1 + i64::from(point.1))
                });
                (portal.id.clone(), ((sum_x / 4) as u16, (sum_y / 4) as u16))
            })
    }

    pub fn failure_message(&self, portal_id: &str) -> &str {
        self.portals
            .get(portal_id)
            .map_or("", |portal| portal.requirements.failure_message.as_str())
    }

    /// Validate a client-supplied identity against current authoritative state.
    /// No mutation occurs until the complete authorization succeeds.
    pub fn authorize(
        &self,
        player: &PlayerState,
        portal_id: &str,
        current_npcs: &[NpcInstance],
        loaded_maps: &HashSet<&str>,
    ) -> std::result::Result<AuthorizedPortal, PortalError> {
        let portal = self
            .portals
            .get(portal_id)
            .ok_or(PortalError::UnknownPortal)?;
        if player.dead {
            return Err(PortalError::InvalidState);
        }
        if portal.map != player.map {
            return Err(PortalError::WrongMap);
        }
        if portal.action_kind != "transition" {
            return Err(PortalError::UnsupportedScript);
        }

        match portal.kind {
            SourcePortalKind::Region => {
                let quad: [SourcePoint; 4] = portal
                    .quad
                    .as_slice()
                    .try_into()
                    .map_err(|_| PortalError::UnsupportedScript)?;
                if !source_quad_contains(quad, player.x, player.y) {
                    return Err(PortalError::OutsideRegion);
                }
            }
            SourcePortalKind::Npc => {
                let provider = if portal.requirements.nearby_npc.is_empty() {
                    &portal.provider
                } else {
                    &portal.requirements.nearby_npc
                };
                if provider.is_empty()
                    || !current_npcs.iter().any(|npc| {
                        npc.template.name == *provider
                            && npc.entity_kind == EntityKind::FriendlyNpc
                            && npc.interaction == EntityInteraction::Talk
                            && npc.state != EntityState::Dead
                            && npc.x.abs_diff(player.x) < NPC_TALK_RANGE_X
                            && npc.y.abs_diff(player.y) < NPC_TALK_RANGE_Y
                    })
                {
                    return Err(PortalError::ProviderUnavailable);
                }
            }
        }

        if (player.asc_class as u8) < portal.requirements.min_ascension_class {
            return Err(PortalError::RequirementNotMet);
        }
        for requirement in &portal.requirements.task_logs {
            let value = player
                .task_vars
                .get(&format!("task_{}", requirement.name))
                .copied()
                .unwrap_or(0);
            if requirement.any_of.is_empty() || !requirement.any_of.contains(&value) {
                return Err(PortalError::RequirementNotMet);
            }
        }
        if player.gold < portal.requirements.gold {
            return Err(PortalError::InsufficientGold);
        }

        let destination = portal
            .destination
            .as_ref()
            .ok_or(PortalError::UnsupportedScript)?;
        if !loaded_maps.contains(destination.map.as_str()) {
            return Err(PortalError::UnknownDestination);
        }
        Ok(AuthorizedPortal {
            id: portal.id.clone(),
            from_map: portal.map.clone(),
            destination_map: destination.map.clone(),
            destination_x: destination.x,
            destination_y: destination.y,
            direction: destination.direction,
            cost_gold: portal.requirements.gold,
        })
    }

    #[cfg(test)]
    fn from_parts(maps: Vec<SourceMapRule>, portals: Vec<SourcePortal>) -> Result<Self> {
        let map_order = maps.iter().map(|map| map.name.clone()).collect();
        let maps = maps
            .into_iter()
            .map(|map| (map.name.clone(), map))
            .collect::<HashMap<_, _>>();
        let mut result = Self {
            maps,
            map_order,
            portals: HashMap::new(),
            regions_by_map: HashMap::new(),
            region_order: Vec::new(),
        };
        for portal in portals {
            validate_portal(&portal, &result.maps)?;
            if portal.kind == SourcePortalKind::Region {
                result
                    .regions_by_map
                    .entry(portal.map.clone())
                    .or_default()
                    .push(portal.id.clone());
                result.region_order.push(portal.id.clone());
            }
            result.portals.insert(portal.id.clone(), portal);
        }
        Ok(result)
    }

    /// Give every region portal of a test catalogue this trap script.
    #[cfg(test)]
    pub(crate) fn with_region_script(mut self, script: &str) -> Self {
        for portal in self.portals.values_mut() {
            if portal.kind == SourcePortalKind::Region {
                portal.script = script.to_string();
            }
        }
        self
    }

    #[cfg(test)]
    pub(crate) fn test_region(
        id: &str,
        from_map: &str,
        quad: [[i32; 2]; 4],
        destination_map: &str,
        destination_x: u16,
        destination_y: u16,
        direction: u8,
        cost_gold: u64,
    ) -> Self {
        let map_rule = |name: &str| SourceMapRule {
            name: name.into(),
            pk_mode: 1,
            source: format!("Usr/GameServer/map/{name}.map"),
        };
        Self::from_parts(
            vec![map_rule(from_map), map_rule(destination_map)],
            vec![SourcePortal {
                id: id.into(),
                kind: SourcePortalKind::Region,
                map: from_map.into(),
                provider: String::new(),
                quad: quad.into_iter().map(|[x, y]| SourcePoint(x, y)).collect(),
                action_kind: "transition".into(),
                script: String::new(),
                destination: Some(SourceDestination {
                    map: destination_map.into(),
                    x: destination_x,
                    y: destination_y,
                    direction,
                }),
                requirements: SourcePortalRequirements {
                    gold: cost_gold,
                    ..SourcePortalRequirements::default()
                },
            }],
        )
        .expect("valid test source region")
    }
}

fn canonical_map_path(source_path: &str) -> Option<String> {
    let normalized = source_path.trim().replace('\\', "/").to_lowercase();
    let normalized = normalized.trim_start_matches('/');
    let relative = normalized
        .strip_prefix("map/")
        .or_else(|| normalized.split_once("/map/").map(|(_, tail)| tail))?;
    (!relative.is_empty() && relative.ends_with(".map")).then(|| relative.to_string())
}

fn validate_portal(portal: &SourcePortal, maps: &HashMap<String, SourceMapRule>) -> Result<()> {
    if portal.id.is_empty() || portal.map.is_empty() || !maps.contains_key(&portal.map) {
        bail!(
            "portal '{}' has an invalid identity or source map",
            portal.id
        );
    }
    if portal.kind == SourcePortalKind::Region && portal.quad.len() != 4 {
        bail!("region portal '{}' does not have four vertices", portal.id);
    }
    if portal.action_kind == "transition" {
        let destination = portal
            .destination
            .as_ref()
            .with_context(|| format!("transition portal '{}' has no destination", portal.id))?;
        if !maps.contains_key(&destination.map) {
            bail!(
                "portal '{}' references unknown destination '{}'",
                portal.id,
                destination.map
            );
        }
    } else if portal.destination.is_some() {
        bail!(
            "scripted portal '{}' unexpectedly exposes a destination",
            portal.id
        );
    }
    Ok(())
}

/// Exact point-inside result from the original point overload of
/// `KmQuad::Compare`. Map trap vertices are already stored top/left/bottom/right
/// and, unlike `Area.ini`, are not sorted while loading.
fn source_quad_contains(vertices: [SourcePoint; 4], x: u16, y: u16) -> bool {
    let x = i32::from(x);
    let y = i32::from(y);
    let [top, left, bottom, right] = vertices;
    if y < top.1 || y > bottom.1 || x < left.0 || x > right.0 {
        return false;
    }
    let relative = vertices.map(|point| SourcePoint(point.0 - x, point.1 - y));
    let cross_gt = |a: SourcePoint, b: SourcePoint| a.0.wrapping_mul(b.1) > b.0.wrapping_mul(a.1);
    !cross_gt(relative[0], relative[1])
        && !cross_gt(relative[1], relative[2])
        && !cross_gt(relative[2], relative[3])
        && !cross_gt(relative[3], relative[0])
}

#[cfg(test)]
mod tests {
    use super::*;
    use xlqy3_shared::models::{AscClass, NpcSpawnProvenance, NpcTargetKind, NpcTemplate};

    fn map(name: &str, pk_mode: u8) -> SourceMapRule {
        SourceMapRule {
            name: name.into(),
            pk_mode,
            source: format!("Usr/GameServer/map/{name}.map"),
        }
    }

    fn destination() -> Option<SourceDestination> {
        Some(SourceDestination {
            map: "太湖".into(),
            x: 5_380,
            y: 16_758,
            direction: 5,
        })
    }

    fn region() -> SourcePortal {
        SourcePortal {
            id: "portal/region/test".into(),
            kind: SourcePortalKind::Region,
            map: "杭州城".into(),
            provider: String::new(),
            quad: vec![
                SourcePoint(100, 100),
                SourcePoint(50, 150),
                SourcePoint(100, 200),
                SourcePoint(150, 150),
            ],
            action_kind: "transition".into(),
            script: String::new(),
            destination: destination(),
            requirements: SourcePortalRequirements::default(),
        }
    }

    fn player() -> PlayerState {
        PlayerState {
            map: "杭州城".into(),
            x: 100,
            y: 150,
            gold: 1_000,
            ..PlayerState::default()
        }
    }

    #[test]
    fn client_trap_scripts_decide_map_traps_like_recv_run_script() {
        // Arrange: the server 巫山秘道 .map points trap #1 at 桐柏山; the
        // client's own .map names \trap\华中\巫山秘道\巫山.txt, and 万邪岭
        // has a client trap to 泰山 with no server region at all.
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = SourcePortalCatalogue::load(&data).expect("source portals");
        let passability = crate::passability::PassabilityMap::load(&data);

        // Act
        let resolve = |map: &str, x: u16, y: u16| {
            passability
                .client_trap_script_at(map, x, y)
                .map(|script| catalogue.client_trap_action(map, x, y, script))
        };
        let wushan = resolve("巫山秘道", 1260, 748).expect("client trap");
        let wanxie = resolve("万邪岭", 204, 19016).expect("client trap");
        let kept = resolve("巫山秘道", 24944, 17883).expect("client trap");

        // Assert
        assert_eq!(
            (wushan.transition, wushan.script.as_str()),
            (false, r"\trap\华中\巫山秘道\巫山.txt")
        );
        assert_eq!(
            (wanxie.transition, wanxie.script.as_str()),
            (false, r"\trap\西北\万邪岭-泰山.txt")
        );
        assert!(kept.transition, "matching server region keeps UsePortal");
        assert!(kept.id.starts_with("portal/region/"));
        assert!(resolve("杭州城", 0, 1).is_none());
    }

    #[test]
    fn production_catalogue_resolves_only_source_map_paths() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = SourcePortalCatalogue::load(&data).expect("source portals");

        assert_eq!(
            catalogue.resolve_script_map(r"\map\华东\杭州城.map"),
            Some("杭州城")
        );
        assert_eq!(
            catalogue.resolve_script_map(r"\MAP\华东\杭州城.MAP"),
            Some("杭州城")
        );
        assert_eq!(catalogue.resolve_script_map("杭州城"), None);
        assert_eq!(
            catalogue.resolve_script_map(r"\map\不存在\伪造地图.map"),
            None
        );
    }

    #[test]
    fn production_team_recall_region_uses_the_first_ten_cp936_map_file_bytes() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = SourcePortalCatalogue::load(&data).expect("source portals");

        assert!(catalogue.source_recall_region_matches("杭州城", "太湖"));
        assert!(catalogue.source_recall_region_matches("杭州城", "仙霞岭秘道"));
        assert!(catalogue.source_recall_region_matches("耀金一层", "玄土五层"));
        assert!(!catalogue.source_recall_region_matches("杭州城", "江陵府"));
        assert!(!catalogue.source_recall_region_matches("杭州城", "不存在的地图"));
    }

    #[test]
    fn production_catalogue_replays_loaded_map_substring_order_for_map_hosts() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = SourcePortalCatalogue::load(&data).expect("source portals");

        assert_eq!(
            catalogue.resolve_loaded_map_name("小比武场"),
            Some("小比武场")
        );
        assert_eq!(
            catalogue.resolve_loaded_map_name(r"\比武场.map"),
            Some("比武场")
        );
        assert_eq!(
            catalogue.resolve_loaded_map_name("/比武场.map"),
            Some("比武场")
        );
        assert_eq!(
            catalogue.resolve_loaded_map_name("比武场"),
            Some("小比武场")
        );
        assert_eq!(
            catalogue.matching_loaded_map_names("比武场"),
            ["小比武场", "比武场"]
        );
        assert_eq!(
            catalogue.matching_loaded_map_names(r"\比武场.map"),
            ["比武场"]
        );
        assert_eq!(
            catalogue.matching_loaded_map_names("花雨洞二层"),
            ["花雨洞二层"]
        );
        assert_eq!(catalogue.resolve_loaded_map_name("比武场.MAP"), None);
        assert_eq!(catalogue.resolve_loaded_map_name(""), None);
        assert!(catalogue.matching_loaded_map_names("").is_empty());
        assert_eq!(catalogue.resolve_loaded_map_name("不存在.map"), None);
    }

    fn npc(name: &str, x: u16, y: u16) -> NpcInstance {
        let mut template = NpcTemplate::default();
        template.name = name.into();
        NpcInstance {
            id: format!("entity/test/{name}"),
            spawn_id: format!("test/{name}"),
            entity_kind: EntityKind::FriendlyNpc,
            chr_file: String::new(),
            direction: 0,
            state: EntityState::Stand,
            interaction: EntityInteraction::Talk,
            source_action: 0,
            anchor_x: 0,
            anchor_y: 0,
            has_anchor: false,
            home_x: x,
            home_y: y,
            provenance: NpcSpawnProvenance::default(),
            element: Default::default(),
            hp: 0,
            x,
            y,
            relive_timer: 0,
            temporary_lifetime_secs: 0,
            ai_timer: 0,
            death_effect_cleanup_pending: false,
            effects: Default::default(),
            target_player: String::new(),
            owner_name: String::new(),
            target_kind: NpcTargetKind::Player,
            owned_target_id: String::new(),
            active_ai: false,
            contributions: Vec::new(), pet_species: String::new(), transmog_skin: String::new(),
            template: std::sync::Arc::new(template),
        }
    }

    fn loaded_maps() -> HashSet<&'static str> {
        HashSet::from(["杭州城", "太湖"])
    }

    #[test]
    fn source_quad_includes_edges_and_rejects_bounding_box_corners() {
        let quad = [
            SourcePoint(100, 100),
            SourcePoint(50, 150),
            SourcePoint(100, 200),
            SourcePoint(150, 150),
        ];
        assert!(source_quad_contains(quad, 100, 150));
        assert!(source_quad_contains(quad, 50, 150));
        assert!(!source_quad_contains(quad, 50, 100));
        assert!(!source_quad_contains(quad, 151, 150));
    }

    #[test]
    fn region_identity_cannot_choose_map_or_destination() {
        let catalogue = SourcePortalCatalogue::from_parts(
            vec![map("杭州城", 0), map("太湖", 1)],
            vec![region()],
        )
        .unwrap();
        let result = catalogue
            .authorize(&player(), "portal/region/test", &[], &loaded_maps())
            .unwrap();
        assert_eq!(result.destination_map, "太湖");
        assert_eq!(
            (result.destination_x, result.destination_y),
            (5_380, 16_758)
        );
        assert_eq!(catalogue.pk_mode("杭州城"), 0);
        assert_eq!(catalogue.pk_mode("太湖"), 1);
    }

    #[test]
    fn forged_region_use_outside_exact_quad_is_rejected() {
        let catalogue = SourcePortalCatalogue::from_parts(
            vec![map("杭州城", 0), map("太湖", 1)],
            vec![region()],
        )
        .unwrap();
        let mut outside = player();
        outside.x = 50;
        outside.y = 100;
        assert_eq!(
            catalogue.authorize(&outside, "portal/region/test", &[], &loaded_maps()),
            Err(PortalError::OutsideRegion)
        );
        outside.map = "太湖".into();
        assert_eq!(
            catalogue.authorize(&outside, "portal/region/test", &[], &loaded_maps()),
            Err(PortalError::WrongMap)
        );
    }

    #[test]
    fn npc_portal_enforces_provider_price_and_typed_requirements() {
        let mut portal = region();
        portal.id = "portal/npc/test".into();
        portal.kind = SourcePortalKind::Npc;
        portal.provider = "码头船夫".into();
        portal.quad.clear();
        portal.requirements = SourcePortalRequirements {
            gold: 87,
            nearby_npc: "码头船夫".into(),
            min_ascension_class: 1,
            task_logs: vec![SourceTaskRequirement {
                name: "航路".into(),
                any_of: vec![4, 5],
            }],
            failure_message: String::new(),
        };
        let catalogue =
            SourcePortalCatalogue::from_parts(vec![map("杭州城", 0), map("太湖", 1)], vec![portal])
                .unwrap();
        let mut player = player();
        let provider = npc("码头船夫", 110, 155);

        assert_eq!(
            catalogue.authorize(
                &player,
                "portal/npc/test",
                &[provider.clone()],
                &loaded_maps()
            ),
            Err(PortalError::RequirementNotMet)
        );
        player.asc_class = AscClass::First;
        player.task_vars.insert("task_航路".into(), 5);
        player.gold = 86;
        assert_eq!(
            catalogue.authorize(
                &player,
                "portal/npc/test",
                &[provider.clone()],
                &loaded_maps()
            ),
            Err(PortalError::InsufficientGold)
        );
        player.gold = 87;
        assert!(catalogue
            .authorize(&player, "portal/npc/test", &[provider], &loaded_maps())
            .is_ok());
        assert_eq!(
            catalogue.authorize(&player, "portal/npc/test", &[], &loaded_maps()),
            Err(PortalError::ProviderUnavailable)
        );
    }

    #[test]
    fn production_catalogue_loads_all_source_regions_and_rules() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = SourcePortalCatalogue::load(&data).unwrap();
        assert_eq!(catalogue.map_count(), 93);
        assert_eq!(catalogue.region_count(), 221);
        assert_eq!(catalogue.portal_count(), 271);
        assert_eq!(catalogue.pk_mode("杭州城"), 0);
        assert_eq!(catalogue.pk_mode("江陵府"), 0);
        assert_eq!((catalogue.pk_mode("七星洞二层"), catalogue.pk_mode("灵材秘境")), (2, 2));
        assert_eq!(catalogue.pk_mode("太湖"), 1);
    }

    #[test]
    fn trap_at_finds_the_transition_region_containing_a_path_point() {
        // Arrange
        let catalogue = SourcePortalCatalogue::test_region(
            "portal/region/trap-test",
            "测试地图",
            [[100, 100], [50, 150], [100, 200], [150, 150]],
            "远程地图",
            1_000,
            1_000,
            3,
            0,
        );

        // Act
        let inside = catalogue.trap_at("测试地图", 100, 150);
        let outside = catalogue.trap_at("测试地图", 300, 300);

        // Assert
        assert_eq!(
            inside.map(|trap| (trap.id, trap.transition)),
            Some(("portal/region/trap-test".into(), true))
        );
        assert!(outside.is_none());
    }

    #[test]
    fn every_portal_arrival_inside_a_trap_is_a_source_case_with_a_safe_first_step() {
        // Arrange: source KmNpc::OnRun (blade2/src/KmNpc.cpp:662-678) tests a
        // trap only at a reached path point, and PlotRoute leaves the start
        // cell out, so an arrival inside a trap is legal source data as long
        // as some first 64x32 neighbour cell centre is passable and outside
        // every trap. The selected data has exactly these arrival-in-trap
        // portals; a new one must be reviewed against the source.
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = SourcePortalCatalogue::load(&data).expect("source portals");
        let passability = crate::passability::PassabilityMap::load(&data);
        let expected = std::collections::BTreeSet::from([
            (
                "portal/npc/a091f6781b78d8b4eae6",
                "仙霞岭",
                r"\trap\华东\仙霞岭\杭州城.txt",
            ),
            (
                "portal/region/26ef05ef31d5e1c223e4",
                "武当山",
                r"\trap\华中\武当山\武当山洞.txt",
            ),
            (
                "portal/region/4405924c28bc4538fd87",
                "仙霞岭",
                r"\trap\华东\仙霞岭\杭州城.txt",
            ),
            (
                "portal/region/9216b0c771063f0bf951",
                "武当山",
                r"\trap\华中\武当山\武当山洞二.txt",
            ),
        ]);

        // Act
        let mut inside = std::collections::BTreeSet::new();
        let mut trapped = Vec::new();
        let mut destinations = 0;
        for portal in catalogue.portals.values() {
            let Some(destination) = portal.destination.as_ref() else {
                continue;
            };
            destinations += 1;
            let (x, y) = (destination.x, destination.y);
            let Some(script) = passability.client_trap_script_at(&destination.map, x, y) else {
                continue;
            };
            inside.insert((portal.id.as_str(), destination.map.as_str(), script));
            let escapes = (-1..=1)
                .flat_map(|dy| (-1..=1).map(move |dx| (dx, dy)))
                .filter(|&(dx, dy)| (dx, dy) != (0, 0))
                .filter_map(|(dx, dy)| {
                    let cx = u16::try_from((i32::from(x) / 64 + dx) * 64 + 32).ok()?;
                    let cy = u16::try_from((i32::from(y) / 32 + dy) * 32 + 16).ok()?;
                    Some((cx, cy))
                })
                .filter(|&(cx, cy)| {
                    passability.is_passable(&destination.map, cx, cy, false)
                        && passability
                            .client_trap_script_at(&destination.map, cx, cy)
                            .is_none()
                })
                .count();
            if escapes == 0 {
                trapped.push(portal.id.clone());
            }
        }

        // Assert
        assert!(
            destinations > 100,
            "catalogue has {destinations} destinations"
        );
        assert_eq!(inside, expected);
        assert!(
            trapped.is_empty(),
            "arrivals with no safe first step: {trapped:?}"
        );
    }
}
