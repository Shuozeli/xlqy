use std::collections::{HashMap, HashSet};

use xlqy_core::world::{CraftRecipeDef, ItemDef, QueryRow, SkillDef, Sprite, WorldSnapshot};

use crate::S2cKind;

/// The static `S2cCatalogue` frame, sent once per login before the baseline.
pub type CatalogueParts = (
    Vec<ItemDef>,
    Vec<SkillDef>,
    HashMap<String, Sprite>,
    Vec<QueryRow>,
    Vec<CraftRecipeDef>,
);

/// Attach the static catalogue to a freshly decoded baseline.
pub fn hydrate_from_catalogue(world: &mut WorldSnapshot, catalogue: &CatalogueParts) {
    let (items, skills, visuals, query, recipes) = catalogue.clone();
    world.item_defs = items.into();
    world.skill_defs = skills.into();
    world.entity_visuals = visuals.into();
    let taken = world
        .quests
        .iter()
        .map(|quest| quest.title.as_str())
        .collect::<HashSet<_>>();
    world.task_query = query
        .into_iter()
        .map(|mut row| {
            row.taken = taken.contains(row.task.as_str());
            row
        })
        .collect();
    world.craft_recipes = recipes.into();
    crate::hydrate_entity_visuals(&mut world.entities, &world.entity_visuals);
    crate::hydrate_floor_item_visuals(&mut world.entities, &world.item_defs);
}

/// Merge a login/resync baseline into the current world. Returns whether it
/// starts a new placement (first baseline, another map or character), which
/// resets actor motion in graphical clients.
pub fn merge_baseline(current: &mut Option<WorldSnapshot>, mut incoming: WorldSnapshot) -> bool {
    let same_place = |previous: &WorldSnapshot| {
        previous.char.map == incoming.char.map && previous.char.name == incoming.char.name
    };
    let placement_baseline = !current.as_ref().is_some_and(same_place);
    let same_character = current
        .as_ref()
        .is_some_and(|previous| previous.char.name == incoming.char.name);
    if let Some(previous) = current.as_ref().filter(|previous| same_place(previous)) {
        incoming.motion_versions = previous.motion_versions.clone();
    }
    match current.as_mut() {
        Some(previous) => crate::merge_world_snapshot(previous, incoming),
        None => *current = Some(incoming),
    }
    if let Some(world) = current.as_mut() {
        // The 宝石镶嵌 panel is per-character; on a reconnect it re-asks
        // the server instead of waiting for an answer the old link lost.
        if same_character {
            world.equipment_inlay.resync();
        } else {
            world.equipment_inlay = Default::default();
        }
    }
    placement_baseline
}

/// Owned catalogue + world for a client without global state (the web
/// facade). The graphical client keeps its process-wide equivalents and
/// calls the same free functions.
#[derive(Clone, Debug, Default)]
pub struct WorldStore {
    catalogue: Option<CatalogueParts>,
    world: Option<WorldSnapshot>,
}

impl WorldStore {
    pub fn world(&self) -> Option<&WorldSnapshot> {
        self.world.as_ref()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Close an informational dialogue locally (one the server does not wait
    /// on, e.g. a login-baseline convo overlay). Returns whether one closed;
    /// a dialogue that awaits a reply stays until the server replaces it.
    pub fn dismiss_dialogue(&mut self) -> bool {
        let Some(world) = self.world.as_mut() else {
            return false;
        };
        if world.convo.as_ref().is_some_and(|convo| !convo.requires_response) {
            world.convo = None;
            return true;
        }
        false
    }

    /// Apply a window button's local half before its command is sent (the
    /// graphical client's `apply_optimistic_world_event`: equipment
    /// recycle/inlay/refine/upgrade windows, …). Returns whether a world
    /// was there to update.
    pub fn apply_optimistic(&mut self, event: &xlqy_core::UiEvent) -> bool {
        let Some(world) = self.world.as_mut() else {
            return false;
        };
        xlqy_core::reduce::apply_optimistic_world_event(world, event);
        true
    }

    /// Take the equipment windows' pending refreshes: an inventory frame
    /// while 装备升级 / 洗练 / 镶嵌 / 回收 is open flags a fresh preview
    /// request, which the graphical client sends after every frame. Each
    /// flag is taken once.
    pub fn take_equipment_refreshes(&mut self) -> Vec<xlqy_app::ClientCommand> {
        use xlqy_app::ClientCommand;
        let Some(world) = self.world.as_mut() else {
            return Vec::new();
        };
        [
            world
                .equipment_upgrade
                .take_refresh()
                .map(ClientCommand::EquipmentUpgrade),
            world
                .equipment_refine
                .take_refresh()
                .map(ClientCommand::EquipmentRefine),
            world
                .equipment_inlay
                .take_refresh()
                .map(ClientCommand::EquipmentInlay),
            world
                .equipment_recycle
                .take_refresh()
                .map(ClientCommand::EquipmentRecycle),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// Take one-shot server confirmation prompts (`enhance_prompt`, `craft_prompt`)
    /// so each client surfaces them once like `godot-client`.
    pub fn take_prompts(&mut self) -> (Option<String>, Option<(u8, bool, String)>) {
        let Some(world) = self.world.as_mut() else {
            return (None, None);
        };
        (world.enhance_prompt.take(), world.craft_prompt.take())
    }

    /// Apply one decoded frame. Returns `Some(placement_baseline)` when it
    /// was a login/resync baseline, `None` otherwise.
    pub fn receive(&mut self, kind: S2cKind) -> Option<bool> {
        match kind {
            S2cKind::Catalogue(items, skills, visuals, query, recipes) => {
                let catalogue = (items, skills, visuals, query, recipes);
                // An in-game language switch re-sends the catalogue: the
                // current world takes its descriptions at once.
                if let Some(world) = self.world.as_mut() {
                    hydrate_from_catalogue(world, &catalogue);
                }
                self.catalogue = Some(catalogue);
                None
            }
            S2cKind::World(mut incoming) => {
                if let Some(catalogue) = &self.catalogue {
                    hydrate_from_catalogue(&mut incoming, catalogue);
                }
                Some(merge_baseline(&mut self.world, *incoming))
            }
            other => {
                if let Some(world) = self.world.as_mut() {
                    crate::apply_s2c_to_world(world, &other);
                }
                None
            }
        }
    }
}
