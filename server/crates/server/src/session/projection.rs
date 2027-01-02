//! Transport-neutral projections from authoritative player/world state.

use crate::{movement, world::SharedWorld};
use xlqy3_shared::models::{
    PlayerState, S2cMsg, TeamInspection, TeamInspectionKind,
};

pub(super) fn friend_list_message(world: &crate::world::World, player: &PlayerState) -> S2cMsg {
    let favors = player.task_state.source_values.get("好友列表");
    S2cMsg::FriendList {
        friends: player
            .friends
            .iter()
            .map(|name| {
                let target = world
                    .mailboxes
                    .messages
                    .is_open(name)
                    .then(|| world.online.get(name))
                    .flatten();
                xlqy3_shared::models::FriendEntry {
                    name: name.clone(),
                    online: target.is_some(),
                    map: target.map_or_else(String::new, |target| target.map.clone()),
                    online_client: target
                        .map(|target| target.online_client.presented())
                        .unwrap_or_default(),
                    favor: favors
                        .and_then(|values| values.get(name))
                        .copied()
                        .unwrap_or(0),
                    // The selected server sends the same per-character value
                    // in both fields during SendSpcFriend.
                    other_favor: favors
                        .and_then(|values| values.get(name))
                        .copied()
                        .unwrap_or(0),
                }
            })
            .collect(),
    }
}

pub(super) fn friend_relations_message(player: &PlayerState) -> S2cMsg {
    S2cMsg::FriendRelations {
        enemies: player.enemies.to_vec(),
        blocked: player.blocked.to_vec(),
    }
}

pub(super) fn source_team_inspection(
    viewer: &PlayerState,
    target: &PlayerState,
    kind: TeamInspectionKind,
    stats: crate::effects::EffectivePlayerStats,
) -> TeamInspection {
    let details_visible = viewer.account_kind != 0
        || viewer.partner == target.name
        || viewer
            .inventory
            .bag
            .iter()
            .flatten()
            .any(|item| item.name == "天眼符" && item.quantity >= 1);
    let include_equipment = kind == TeamInspectionKind::Equipment;
    let include_bag = include_equipment && details_visible;

    TeamInspection {
        kind,
        name: target.name.clone(),
        map_id: target.map.clone(),
        x: target.x,
        y: target.y,
        gender: target.gender,
        portrait: target.portrait,
        profession: target.profession,
        asc_class: target.asc_class as u8,
        asc_path: target.asc_path as u8,
        level: target.level,
        exp: target.exp,
        numen: target.numen,
        fame: target.fame,
        honor: target.honor_v2,
        rank: target.rank,
        flower: target.flower.clone(),
        married: target.married,
        partner: target.partner.clone(),
        favor: if details_visible { target.favor } else { 0 },
        master: target.master.clone(),
        prentice: target.prentice.clone(),
        details_visible,
        strength: if details_visible { target.strength } else { 0 },
        celerity: if details_visible { target.celerity } else { 0 },
        body: if details_visible { target.body } else { 0 },
        soul: if details_visible { target.soul } else { 0 },
        base_pts: if details_visible { target.base_pts } else { 0 },
        attack_wu_xing: if details_visible {
            stats.attack_element
        } else {
            Default::default()
        },
        defend_wu_xing: if details_visible {
            stats.defend_element
        } else {
            Default::default()
        },
        phys_atk: if details_visible {
            stats.attack.physical
        } else {
            0
        },
        phys_def: if details_visible {
            stats.defence.physical
        } else {
            0
        },
        magic_atk: if details_visible {
            stats.attack.magical
        } else {
            0
        },
        magic_def: if details_visible {
            stats.defence.magical
        } else {
            0
        },
        fire_atk: if details_visible {
            stats.attack.fire
        } else {
            0
        },
        fire_def: if details_visible {
            stats.defence.fire
        } else {
            0
        },
        lightning_atk: if details_visible {
            stats.attack.lightning
        } else {
            0
        },
        lightning_def: if details_visible {
            stats.defence.lightning
        } else {
            0
        },
        ice_atk: if details_visible { stats.attack.ice } else { 0 },
        ice_def: if details_visible {
            stats.defence.ice
        } else {
            0
        },
        poison_atk: if details_visible {
            stats.attack.poison
        } else {
            0
        },
        poison_def: if details_visible {
            stats.defence.poison
        } else {
            0
        },
        accuracy: if details_visible { stats.accuracy } else { 0 },
        dodge: if details_visible { stats.dodge } else { 0 },
        life: if details_visible { target.life } else { 0 },
        life_max: if details_visible { stats.life_max } else { 0 },
        thew: if details_visible { target.thew } else { 0 },
        thew_max: if details_visible { stats.thew_max } else { 0 },
        mana: if details_visible { target.mana } else { 0 },
        mana_max: if details_visible { stats.mana_max } else { 0 },
        equip: if include_equipment {
            target.inventory.equip.to_vec()
        } else {
            Vec::new()
        },
        bag: if include_bag {
            target.inventory.bag.to_vec()
        } else {
            Vec::new()
        },
        gold: if include_bag { target.gold } else { 0 },
    }
}

pub async fn state_update(player: &PlayerState, world: &SharedWorld) -> S2cMsg {
    let data = crate::session::world_job::on_world(world, |job_world| {
        std::sync::Arc::clone(&job_world.data)
    })
    .await;
    state_update_with(player, &data)
}

/// [`state_update`] with the game data at hand (inside a world job).
pub(crate) fn state_update_with(player: &PlayerState, data: &crate::world::GameData) -> S2cMsg {
    let stats = crate::effects::effective_player_stats(player, &data.skills);
    let status_effects = super::status_strip::snapshot(player, &data.skills);
    S2cMsg::StateUpdate {
        life: player.life,
        life_max: stats.life_max,
        mana: player.mana,
        mana_max: stats.mana_max,
        thew: player.thew,
        thew_max: stats.thew_max,
        dander: player.dander,
        dander_max: stats.dander_max,
        level: player.level,
        exp: player.exp,
        speed: movement::authoritative_speed(player),
        mounted: player.is_mounted(),
        mount_id: player.mount_id,
        dead: player.dead,
        item_locked: player.item_lock,
        on_sale: player.on_sale,
        sale_ad: player.sale_ad.clone(),
        asc_class: player.asc_class,
        asc_path: player.asc_path,
        profession: player.profession,
        recover_life: player.recovery_reserves[crate::recovery::LIFE],
        recover_thew: player.recovery_reserves[crate::recovery::THEW],
        recover_mana: player.recovery_reserves[crate::recovery::MANA],
        recover_dander: player.recovery_reserves[crate::recovery::DANDER],
        status_effects,
        control: super::control_timers::project(player),
    }
}

pub(crate) fn inventory_update(player: &PlayerState) -> S2cMsg {
    S2cMsg::Inventory {
        inv: player.inventory.clone(),
        gold: player.gold,
        store_gold: player.store_gold,
        item_gold: player.item_gold,
        cloth_appearance: player.cloth_appearance,
        weapon_appearance: player.weapon_appearance,
        cloth_class_override: player.cosmetics.wire_cloth_class_override(),
        weapon_class_override: player.cosmetics.wire_weapon_class_override(),
        aura_tint: player.cosmetics.aura_tint,
    }
}

pub(super) fn mount_appearance(player: &PlayerState, data: &crate::world::GameData) -> S2cMsg {
    S2cMsg::MountAppearance {
        sprite: data.mount_render.as_deref().and_then(|mounts| {
            mounts.descriptor(
                player.profession,
                player.gender,
                player.mount_id,
                player.cloth_appearance,
                player.weapon_appearance,
            )
        }),
    }
}

pub(crate) async fn attr_update(player: &PlayerState, world: &SharedWorld) -> S2cMsg {
    let data = crate::session::world_job::on_world(world, |job_world| {
        std::sync::Arc::clone(&job_world.data)
    })
    .await;
    attr_update_with(player, &data)
}

/// [`attr_update`] with the game data at hand (inside a world job).
pub(crate) fn attr_update_with(player: &PlayerState, data: &crate::world::GameData) -> S2cMsg {
    let stats = crate::effects::effective_player_stats(player, &data.skills);
    S2cMsg::AttrUpdate {
        strength: player.strength.saturating_add(player.equipment_enhance[0]),
        celerity: player.celerity.saturating_add(player.equipment_enhance[1]),
        body: player.body.saturating_add(player.equipment_enhance[2]),
        soul: player.soul.saturating_add(player.equipment_enhance[3]),
        base_pts: player.base_pts,
        phys_atk: stats.attack.physical,
        magic_atk: stats.attack.magical,
        phys_def: stats.defence.physical,
        accuracy: stats.accuracy,
        dodge: stats.dodge,
        life_max: stats.life_max,
        mana_max: stats.mana_max,
        thew_max: stats.thew_max,
        magic_def: stats.defence.magical,
        fight_pts: player.fight_pts,
        live_pts: player.live_pts,
        numen: player.numen,
        pk: player.pk,
        fame: player.fame,
        honor: player.honor_v2,
        rank: player.rank,
        flower: player.flower.clone(),
        married: player.married,
        partner: player.partner.clone(),
        favor: player.favor,
        master: player.master.clone(),
        prentice: player.prentice.clone(),
        attack_wu_xing: stats.attack_element,
        defend_wu_xing: stats.defend_element,
        fire_atk: stats.attack.fire,
        lightning_atk: stats.attack.lightning,
        ice_atk: stats.attack.ice,
        poison_atk: stats.attack.poison,
        fire_def: stats.defence.fire,
        lightning_def: stats.defence.lightning,
        ice_def: stats.defence.ice,
        poison_def: stats.defence.poison,
    }
}
