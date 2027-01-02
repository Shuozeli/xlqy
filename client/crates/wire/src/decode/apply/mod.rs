mod inventory_economy;
mod social_ui;
mod world_combat;

use super::entity_visuals::{hydrate_entity_visual, hydrate_entity_visuals};
use super::player_overlay::hydrate_player_overlay_metadata;
use super::s2c_kind::S2cKind;
use xlqy_core::world::*;

pub(super) fn entity_visual_identity(entity: &Entity) -> Option<String> {
    if entity.chr_file.trim().is_empty() {
        return None;
    }
    let kind = if entity.kind == "corpse" {
        "enemy"
    } else {
        entity.kind.as_str()
    };
    Some(entity_visual_key(kind, &entity.chr_file))
}

pub(super) fn preserve_transport_only_entity_state(existing: &Entity, incoming: &mut Entity) {
    if incoming.sprite.is_none()
        && entity_visual_identity(existing) == entity_visual_identity(incoming)
        && entity_visual_identity(incoming).is_some()
    {
        incoming.sprite.clone_from(&existing.sprite);
    }
    // NpcView/SnapEntity do not carry ActionMenu's appearance byte. Treat
    // their zero as "field absent", not as a cancel; PlayerRun, PlayerStand
    // and PlayerSit below own the explicit expression lifecycle.
    if incoming.kind == "player" && incoming.appearance_action == 0 {
        incoming.appearance_action = existing.appearance_action;
    }
}

pub(super) fn upsert_entity(world: &mut WorldSnapshot, mut entity: Entity) {
    if entity.id.is_empty() {
        return;
    }
    if let Some(existing) = world
        .entities
        .iter_mut()
        .find(|existing| existing.id == entity.id)
    {
        preserve_transport_only_entity_state(existing, &mut entity);
        *existing = entity;
    } else {
        world.entities.push(entity);
    }
}

pub fn hydrate_floor_item_visuals(entities: &mut [Entity], definitions: &[ItemDef]) {
    for entity in entities.iter_mut().filter(|entity| entity.kind == "item") {
        if let Some(definition) = definitions.iter().find(|definition| {
            (!entity.item_definition_id.is_empty()
                && definition.definition_id == entity.item_definition_id)
                || definition.name == entity.name
        }) {
            entity
                .item_definition_id
                .clone_from(&definition.definition_id);
            entity.item_icon.clone_from(&definition.visual_asset_id);
        }
    }
}

pub(super) fn update_entity(world: &mut WorldSnapshot, id: &str, f: impl FnOnce(&mut Entity)) {
    if id.is_empty() {
        return;
    }
    if let Some(entity) = world.entities.iter_mut().find(|entity| entity.id == id) {
        f(entity);
    }
}

/// Inspected equipment and bag rows arrive as live `ItemSlot`s like the local
/// inventory, so they rejoin the login catalogue the same way; otherwise the
/// 装备 inspection renders every row without an icon.
pub(super) fn hydrate_userdata_definition_ids(userdata: &mut UserData, definitions: &[ItemDef]) {
    hydrate_item_definition_ids(&mut userdata.equip, definitions);
    hydrate_item_definition_ids(&mut userdata.bag, definitions);
}

pub(super) fn hydrate_item_definition_ids(items: &mut [ItemInstance], definitions: &[ItemDef]) {
    for item in items {
        if item.definition_id.is_empty() {
            if let Some(definition) = definitions
                .iter()
                .find(|definition| definition.name == item.name)
            {
                item.definition_id.clone_from(&definition.definition_id);
            }
        }
    }
}

/// Apply one decoded typed S2C event into an existing [`WorldSnapshot`].
///
/// Returns `true` when the world changed. Local-player predicted movement is not
/// overwritten by normal movement acks; only explicit correction (`accepted=false`
/// in the legacy shape) mutates `char.x/y`.
pub fn merge_world_snapshot(world: &mut WorldSnapshot, mut snapshot: WorldSnapshot) {
    xlqy_core::assistant::tasks::retain_completion_counts(world, &mut snapshot);
    let item_defs = std::mem::take(&mut world.item_defs);
    let skill_defs = std::mem::take(&mut world.skill_defs);
    let entity_visuals = std::mem::take(&mut world.entity_visuals);
    let chat_log = std::mem::take(&mut world.chat_log);
    let shop = world.shop.take();
    // Snapshots carry no map PK mode: keep EnterMap / S2cMapPkMode's while the map is unchanged.
    let map_pk_mode = (world.char.map == snapshot.char.map).then_some(world.map_pk_mode);
    let equipment_upgrade = std::mem::take(&mut world.equipment_upgrade);
    let equipment_refine = std::mem::take(&mut world.equipment_refine);
    let equipment_inlay = std::mem::take(&mut world.equipment_inlay);
    let equipment_recycle = std::mem::take(&mut world.equipment_recycle);
    let auto_enhance = std::mem::take(&mut world.auto_enhance);
    let craft_result_serial = world.craft_result_serial;
    let craft_effect_start = world.craft_effect_start.take();
    *world = snapshot;
    world.auto_enhance = auto_enhance;
    world.craft_result_serial = craft_result_serial;
    world.craft_effect_start = craft_effect_start;
    world.equipment_upgrade = equipment_upgrade;
    if let Some(map_pk_mode) = map_pk_mode {
        world.map_pk_mode = map_pk_mode;
    }
    world.equipment_refine = equipment_refine;
    world.equipment_inlay = equipment_inlay;
    world.equipment_recycle = equipment_recycle;
    if world.item_defs.is_empty() {
        world.item_defs = item_defs;
    }
    if world.skill_defs.is_empty() {
        world.skill_defs = skill_defs;
    }
    if world.entity_visuals.is_empty() {
        world.entity_visuals = entity_visuals;
    }
    if world.chat_log.is_empty() {
        world.chat_log = chat_log;
    }
    if world.shop.is_none() {
        world.shop = shop;
    }
    hydrate_entity_visuals(&mut world.entities, &world.entity_visuals);
    hydrate_floor_item_visuals(&mut world.entities, &world.item_defs);
}

pub fn apply_s2c_to_world(world: &mut WorldSnapshot, event: &S2cKind) -> bool {
    // A full snapshot is a login/resync baseline: like the source client's
    // initial NM_SPC_* load it prints no gain or loss lines.
    let baseline = (!matches!(event, S2cKind::World(_)))
        .then(|| xlqy_core::action_feedback::StatBaseline::capture(world));
    let social = crate::social_lines::SocialBefore::capture(world, event);
    let mut changed = apply_s2c_event(world, event);
    if let Some(baseline) = baseline {
        changed |= baseline.record_changes(world);
    }
    changed |= social.is_some_and(|social| social.record(world, event));
    changed |= crate::result_feedback::record_result_reason(world, event);
    changed
}

fn apply_s2c_event(world: &mut WorldSnapshot, event: &S2cKind) -> bool {
    if let Some(changed) = world_combat::try_apply(world, event) {
        return changed;
    }
    if let Some(changed) = inventory_economy::try_apply(world, event) {
        return changed;
    }
    if let Some(changed) = social_ui::try_apply(world, event) {
        return changed;
    }
    false
}

pub(super) fn direction_from_delta(dx: i32, dy: i32) -> i64 {
    match (dx.signum(), dy.signum()) {
        (0, -1) => 0,
        (1, -1) => 1,
        (1, 0) => 2,
        (1, 1) => 3,
        (0, 1) => 4,
        (-1, 1) => 5,
        (-1, 0) => 6,
        (-1, -1) => 7,
        _ => 0,
    }
}
