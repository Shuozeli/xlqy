//! fbs `S2cWorldSnapshot` → owned `xlqy_core::world::WorldSnapshot`.
//!
//! The server sends an initial/resync `S2cWorldSnapshot` baseline, then typed
//! events. This module converts both into the client's owned typed
//! `WorldSnapshot`. Wire-agnostic core never sees a flatbuffer.

use crate::appearance_extra;
use crate::proto::wrapper::xlqy3::proto as p;
use xlqy_app::{ClientCommand, CommandError};
use xlqy_core::view::{Gender, ItemKind};
use xlqy_core::world::*;
use xlqy_core::{
    DialogueChoice, DialogueGlyph, DialogueNodeKind, DialoguePage, DialoguePortraitKind,
    DialoguePresentation, MapNpcBehavior, MapResource, PathResponse, SkillPresentation,
    SkillPresentationKind, TeamExpMode, TeamItemMode, VendingCommand,
};

mod control_timers;
mod item_instance;
mod player_overlay;
mod shop_entry;
mod task_log;
use task_log::quests_from_task_snapshot;
#[cfg(test)]
use task_log::{task_objective_kind_label, task_status_label};
use item_instance::{item, item_instance_from_slot};
use player_overlay::hydrate_player_overlay_metadata;
mod entity_visuals;
mod guild_kinds;
use guild_kinds::{
    guild_member_delta_kind, guild_notice_delta_kind, guild_operation, guild_view_scope,
};
use entity_visuals::hydrate_entity_visual;
pub use entity_visuals::{hydrate_entity_visuals, take_entity_visual_fallback_notices};

fn vending_command(value: p::VendingCommand) -> VendingCommand {
    match value.0 {
        1 => VendingCommand::SetAdvertisement,
        2 => VendingCommand::Start,
        3 => VendingCommand::Stop,
        4 => VendingCommand::View,
        5 => VendingCommand::SetPrice,
        6 => VendingCommand::Buy,
        7 => VendingCommand::ViewWords,
        8 => VendingCommand::PostWord,
        9 => VendingCommand::DeleteWord,
        _ => VendingCommand::Unspecified,
    }
}

// ── enum bridges (fbs discriminant → core enum) ──
// fbs Gender: 0=Unspecified,1=Male,2=Female. Core: Male|Female (default Male).
fn gender(v: u8) -> Gender {
    if v == 2 {
        Gender::Female
    } else {
        Gender::Male
    }
}

fn shop_kind(value: p::ShopKind) -> Option<ShopKind> {
    match value {
        p::ShopKind::Normal => Some(ShopKind::Normal),
        p::ShopKind::Cash => Some(ShopKind::Cash),
        _ => None,
    }
}

fn shop_currency(value: p::ShopCurrency) -> Option<ShopCurrency> {
    match value {
        p::ShopCurrency::Gold => Some(ShopCurrency::Gold),
        p::ShopCurrency::ItemGold => Some(ShopCurrency::ItemGold),
        _ => None,
    }
}

fn task_panel_kind(value: p::TaskPanelKind) -> Option<TaskPanelKind> {
    match value {
        p::TaskPanelKind::Shop => Some(TaskPanelKind::Shop),
        p::TaskPanelKind::Store => Some(TaskPanelKind::Store),
        p::TaskPanelKind::TopTen => Some(TaskPanelKind::TopTen),
        p::TaskPanelKind::Equipment => Some(TaskPanelKind::Equipment),
        p::TaskPanelKind::Help => Some(TaskPanelKind::Help),
        p::TaskPanelKind::Revive => Some(TaskPanelKind::Revive),
        p::TaskPanelKind::RevivePet => Some(TaskPanelKind::RevivePet),
        p::TaskPanelKind::TamePet => Some(TaskPanelKind::TamePet),
        _ => None,
    }
}
// fbs ItemKind ItemHat=0..ItemObj=15 lines up 1:1 with core Hat..Obj; else Unknown.
fn item_kind(v: u8) -> ItemKind {
    use ItemKind::*;
    match v {
        0 => Hat,
        1 => Adorn,
        2 => Ring,
        3 => Wrist,
        4 => Cloth,
        5 => Shoes,
        6 => Weapon,
        7 => Mount,
        8 => Pet,
        9 => Gem,
        10 => Material,
        11 => Food,
        12 => PetFood,
        13 => Charm,
        14 => Task,
        15 => Obj,
        _ => Unknown,
    }
}

fn ascension_class(value: p::AscensionClass) -> AscensionClass {
    match value {
        p::AscensionClass::Mortal => AscensionClass::Mortal,
        p::AscensionClass::First => AscensionClass::First,
        p::AscensionClass::Second => AscensionClass::Second,
        p::AscensionClass::Third => AscensionClass::Third,
        p::AscensionClass::Fourth => AscensionClass::Fourth,
        p::AscensionClass::Fifth => AscensionClass::Fifth,
        _ => AscensionClass::Unspecified,
    }
}

fn skill_activation(value: p::SkillActivationStorage) -> SkillActivation {
    match value {
        p::SkillActivationStorage::Active => SkillActivation::Active,
        p::SkillActivationStorage::Passive => SkillActivation::Passive,
        p::SkillActivationStorage::LifeOperation => SkillActivation::LifeOperation,
        _ => SkillActivation::Unspecified,
    }
}

fn skill_function(value: p::SkillFunctionStorage) -> SkillFunction {
    match value {
        p::SkillFunctionStorage::Basic => SkillFunction::Basic,
        p::SkillFunctionStorage::Enhance => SkillFunction::Enhance,
        p::SkillFunctionStorage::Recover => SkillFunction::Recover,
        p::SkillFunctionStorage::Attack => SkillFunction::Attack,
        p::SkillFunctionStorage::Rebound => SkillFunction::Rebound,
        p::SkillFunctionStorage::Immunity => SkillFunction::Immunity,
        p::SkillFunctionStorage::Lower => SkillFunction::Lower,
        p::SkillFunctionStorage::Relive => SkillFunction::Relive,
        p::SkillFunctionStorage::Turn => SkillFunction::Turn,
        p::SkillFunctionStorage::Append => SkillFunction::Append,
        p::SkillFunctionStorage::Summon => SkillFunction::Summon,
        p::SkillFunctionStorage::Catch => SkillFunction::Catch,
        p::SkillFunctionStorage::Live => SkillFunction::Live,
        _ => SkillFunction::Unspecified,
    }
}

fn skill_target(value: p::SkillTargetStorage) -> SkillTarget {
    match value {
        p::SkillTargetStorage::SelfOrCasterArea => SkillTarget::SelfOrCasterArea,
        p::SkillTargetStorage::Entity => SkillTarget::Entity,
        p::SkillTargetStorage::PointOrArea => SkillTarget::PointOrArea,
        _ => SkillTarget::Unspecified,
    }
}

fn skill_delivery(value: p::SkillDeliveryStorage) -> SkillDelivery {
    match value {
        p::SkillDeliveryStorage::Owner => SkillDelivery::Owner,
        p::SkillDeliveryStorage::SingleTrace => SkillDelivery::SingleTrace,
        p::SkillDeliveryStorage::MultiTrace => SkillDelivery::MultiTrace,
        p::SkillDeliveryStorage::SingleLock => SkillDelivery::SingleLock,
        p::SkillDeliveryStorage::MeleeLockRegion => SkillDelivery::MeleeLockRegion,
        p::SkillDeliveryStorage::FixedRegion => SkillDelivery::FixedRegion,
        p::SkillDeliveryStorage::OwnerRegionEightDirection => {
            SkillDelivery::OwnerRegionEightDirection
        }
        p::SkillDeliveryStorage::SingleSectorRegionEightDirection => {
            SkillDelivery::SingleSectorRegionEightDirection
        }
        p::SkillDeliveryStorage::RandomMultiVerticalFallRegion => {
            SkillDelivery::RandomMultiVerticalFallRegion
        }
        p::SkillDeliveryStorage::RandomMultiSlopeFallRegion => {
            SkillDelivery::RandomMultiSlopeFallRegion
        }
        p::SkillDeliveryStorage::DelayedRandomMultiRegion => {
            SkillDelivery::DelayedRandomMultiRegion
        }
        p::SkillDeliveryStorage::DelayedMultiLineRegion => SkillDelivery::DelayedMultiLineRegion,
        p::SkillDeliveryStorage::DelayedMultiSectorRegion => {
            SkillDelivery::DelayedMultiSectorRegion
        }
        p::SkillDeliveryStorage::DelayedPersistentWallRegion => {
            SkillDelivery::DelayedPersistentWallRegion
        }
        p::SkillDeliveryStorage::LockVerticalFall => SkillDelivery::LockVerticalFall,
        p::SkillDeliveryStorage::CircleFly => SkillDelivery::CircleFly,
        _ => SkillDelivery::Unspecified,
    }
}

fn entity_interaction(value: p::EntityInteraction) -> EntityInteraction {
    match value {
        p::EntityInteraction::Talk => EntityInteraction::Talk,
        p::EntityInteraction::PassiveAttack => EntityInteraction::PassiveAttack,
        p::EntityInteraction::ActiveAttack => EntityInteraction::ActiveAttack,
        p::EntityInteraction::Item => EntityInteraction::Item,
        p::EntityInteraction::Dig => EntityInteraction::Dig,
        p::EntityInteraction::Gather => EntityInteraction::Gather,
        _ => EntityInteraction::Unspecified,
    }
}

/// Semantic WuXing (Unspecified=0, None=1, Metal..Earth=2..6) back to the
/// source `KmObj::m_WuXing` index the name label uses (0 none, 1..5 金木水火土).
fn source_wu_xing(value: p::WuXing) -> u8 {
    match value.0 {
        2..=6 => value.0 - 1,
        _ => 0,
    }
}

fn monster_grade(value: p::MonsterGrade) -> MonsterGrade {
    match value {
        p::MonsterGrade::White => MonsterGrade::White,
        p::MonsterGrade::Green => MonsterGrade::Green,
        p::MonsterGrade::Blue => MonsterGrade::Blue,
        p::MonsterGrade::Purple => MonsterGrade::Purple,
        p::MonsterGrade::Gold => MonsterGrade::Gold,
        _ => MonsterGrade::Unspecified,
    }
}

fn boss_kind(value: p::BossKind) -> BossKind {
    match value {
        p::BossKind::NotBoss => BossKind::NotBoss,
        p::BossKind::Boss => BossKind::Boss,
        _ => BossKind::Unspecified,
    }
}

fn skill_presentation_kind(value: p::SkillPresentationKind) -> SkillPresentationKind {
    match value {
        p::SkillPresentationKind::Released => SkillPresentationKind::Released,
        p::SkillPresentationKind::Retired => SkillPresentationKind::Retired,
        p::SkillPresentationKind::ActorEffect => SkillPresentationKind::ActorEffect,
        p::SkillPresentationKind::Preparing => SkillPresentationKind::Preparing,
        p::SkillPresentationKind::Cancelled => SkillPresentationKind::Cancelled,
        _ => SkillPresentationKind::Unspecified,
    }
}

fn s(o: Option<&str>) -> String {
    o.unwrap_or("").to_string()
}

fn sprite(o: Option<p::SnapSprite>) -> Option<Sprite> {
    o.map(|sp| {
        let mut sprite = Sprite {
            frame_base: s(sp.frame_base()),
            fw: sp.fw(),
            fh: sp.fh(),
            dirs: sp.dirs() as i64,
            frames: sp.frames() as i64,
            cx: sp.cx(),
            cy: sp.cy(),
            frame_ms: sp.frame_ms() as i64,
            extra: s(sp.extra()),
            actions: conv_vec(sp.actions(), |a| SpriteAction {
                name: s(a.name()),
                frames: a.frames() as i64,
                frame_ms: a.frame_ms() as i64,
                frame_base: s(a.frame_base()),
                fw: a.fw(),
                fh: a.fh(),
                cx: a.cx(),
                cy: a.cy(),
                dirs: a.dirs() as i64,
                first_frame_offset_y_by_direction: a
                    .first_frame_offset_y_by_direction()
                    .map(|offsets| offsets.iter().map(|offset| offset as f32).collect())
                    .unwrap_or_default(),
                sheet_width: a.sheet_width(),
                sheet_height: a.sheet_height(),
                cell_width: a.cell_width(),
                cell_height: a.cell_height(),
            }),
            first_frame_offset_y_by_direction: sp
                .first_frame_offset_y_by_direction()
                .map(|offsets| offsets.iter().map(|offset| offset as f32).collect())
                .unwrap_or_default(),
            sheet_width: sp.sheet_width(),
            sheet_height: sp.sheet_height(),
            cell_width: sp.cell_width(),
            cell_height: sp.cell_height(),
            corpse_fades: sp.corpse_fades(),
        };
        hydrate_player_overlay_metadata(&mut sprite);
        sprite
    })
}

fn entity(e: p::SnapEntity) -> Entity {
    let source_kind = s(e.kind());
    let kind = if source_kind == "enemy" && e.state() == i32::from(p::EntityState::Dead.0) {
        "corpse".to_string()
    } else {
        source_kind
    };
    Entity {
        resource_delay_seconds: e.resource_delay_seconds(),
        id: s(e.id()),
        name: s(e.name()),
        x: e.x() as i64,
        y: e.y() as i64,
        kind,
        hp: e.hp() as i64,
        hp_max: e.hp_max() as i64,
        profession: s(e.profession()),
        school: s(e.school()),
        // SnapEntity carries no guild label; the server publishes actors through
        // NpcView, which does. Left empty rather than inventing a value.
        guild_name: String::new(),
        guild_title: String::new(),
        active_title: s(e.active_title()),
        active_title_tier: e.active_title_tier(),
        page: e.page() as i64,
        level: e.level() as i64,
        chr_file: s(e.chr_file()),
        direction: e.direction() as i64,
        state: e.state() as i64,
        appearance_action: 0,
        interaction: entity_interaction(e.interaction()),
        monster_grade: monster_grade(e.monster_grade()),
        boss_kind: boss_kind(e.boss_kind()),
        asc_class: ascension_class(e.asc_class()),
        honor: e.honor() as i64,
        pk: i64::from(e.pk()),
        owner_name: s(e.owner_name()),
        wu_xing: source_wu_xing(e.element()),
        on_sale: false,
        sale_ad: String::new(),
        hidden: e.hidden(),
        sprite: sprite(e.sprite()),
        item_definition_id: String::new(),
        item_icon: String::new(),
    }
}

fn floor_item_entity(item: p::FloorItemView) -> Entity {
    let slot_name = item.item().map(|slot| s(slot.name())).unwrap_or_default();
    Entity {
        id: s(item.id()),
        name: if slot_name.is_empty() {
            s(item.name())
        } else {
            slot_name
        },
        x: i64::from(item.x()),
        y: i64::from(item.y()),
        kind: "item".into(),
        hp: 1,
        hp_max: 1,
        interaction: EntityInteraction::Item,
        ..Default::default()
    }
}

fn profession_label(v: u8) -> String {
    match v {
        1 => "释家",
        2 => "道家",
        3 => "儒家",
        _ => "",
    }
    .to_string()
}

fn source_creation_profession(v: p::Profession) -> Option<u16> {
    match v {
        // Semantic network values map back to the selected source's creation
        // screen order: 武士, 法师, 道士.
        p::Profession::Buddhist => Some(0),
        p::Profession::Scholar => Some(1),
        p::Profession::Taoist => Some(2),
        _ => None,
    }
}

fn source_creation_gender(v: p::Gender) -> Option<u16> {
    match v {
        p::Gender::Male => Some(0),
        p::Gender::Female => Some(1),
        _ => None,
    }
}

fn lobby_character(character: p::CharBrief<'_>) -> Result<LobbyCharacter, String> {
    let profession = source_creation_profession(character.profession()).ok_or_else(|| {
        format!(
            "invalid lobby profession {} for {:?}",
            character.profession().0,
            character.name().unwrap_or("")
        )
    })?;
    let gender = source_creation_gender(character.gender()).ok_or_else(|| {
        format!(
            "invalid lobby gender {} for {:?}",
            character.gender().0,
            character.name().unwrap_or("")
        )
    })?;
    Ok(LobbyCharacter {
        name: s(character.name()),
        level: character.level(),
        profession,
        gender,
        map: s(character.map()),
        portrait: character.portrait(),
    })
}

fn entity_kind_label(v: u8) -> String {
    match v {
        1 => "player",
        2 => "npc",
        3 => "task",
        4 => "enemy",
        5 => "pet",
        6 => "summon",
        _ => "",
    }
    .to_string()
}

fn entity_from_npc_view(n: p::NpcView) -> Entity {
    let source_kind = entity_kind_label(n.entity_kind().0);
    let kind = if source_kind == "enemy" && n.state() == p::EntityState::Dead {
        "corpse".to_string()
    } else {
        source_kind
    };
    let player_sprite = (kind == "player").then(|| {
        let profession = match n.profession() {
            2 => "taoist",
            3 => "mage",
            _ => "warrior",
        };
        let gender = if n.gender() == 1 { "female" } else { "male" };
        let variant = format!("{profession}-{gender}");
        // These values are the compact runtime projection of the extracted
        // player manifest. NpcView is an incremental visibility packet, so it
        // must carry enough presentation information locally to behave like
        // the same player received in a full world snapshot.
        let (cy, first_frame_offset_y_by_direction) = match variant.as_str() {
            "warrior-male" => (160.0, vec![77.0, 78.0, 79.0, 79.0, 79.0, 79.0, 79.0, 78.0]),
            "warrior-female" => (160.0, vec![78.0, 79.0, 80.0, 82.0, 82.0, 80.0, 78.0, 77.0]),
            "taoist-male" => (160.0, vec![72.0, 72.0, 75.0, 77.0, 78.0, 78.0, 75.0, 73.0]),
            "taoist-female" => (160.0, vec![74.0, 74.0, 75.0, 77.0, 78.0, 77.0, 75.0, 74.0]),
            "mage-male" => (160.0, vec![72.0, 72.0, 72.0, 75.0, 77.0, 74.0, 72.0, 71.0]),
            "mage-female" => (162.0, vec![75.0, 74.0, 74.0, 76.0, 77.0, 75.0, 74.0, 74.0]),
            _ => (160.0, Vec::new()),
        };
        let actions = [
            ("站立", 10, 160),
            ("跑步", 10, 80),
            (xlqy_core::tr!("跳跃"), 10, 80),
            ("攻01", 10, 80),
            ("攻02", 10, 80),
            ("法术", 10, 80),
            ("死亡", 10, 80),
            ("打坐", 1, 160),
            ("采矿", 10, 80),
            ("采集", 10, 80),
        ]
        .into_iter()
        .map(|(name, frames, frame_ms)| SpriteAction {
            name: name.into(),
            frames,
            frame_ms,
            frame_base: String::new(),
            fw: 0.0,
            fh: 0.0,
            cx: 0.0,
            cy: 0.0,
            dirs: 0,
            first_frame_offset_y_by_direction: Vec::new(),
            ..Default::default()
        })
        .collect();
        let mut sprite = Sprite {
            frame_base: format!("player/{variant}"),
            fw: 320.0,
            fh: 240.0,
            dirs: 8,
            frames: 10,
            cx: 159.0,
            cy,
            frame_ms: 160,
            extra: {
                let (cloth, weapon) = (n.cloth_appearance(), n.weapon_appearance());
                let (c, w) =
                    appearance_extra::visible_classes(cloth, weapon, n.cloth_class(), n.weapon_class());
                appearance_extra::sprite_extra(cloth, weapon, c, w)
            },
            actions,
            first_frame_offset_y_by_direction,
            ..Default::default()
        };
        hydrate_player_overlay_metadata(&mut sprite);
        sprite
    });
    Entity {
        resource_delay_seconds: if n.entity_kind().0 == 3
            && n.interaction() == p::EntityInteraction::Item
        {
            n.speed()
        } else {
            0
        },
        id: s(n.id()),
        name: s(n.name()),
        x: n.x() as i64,
        y: n.y() as i64,
        kind,
        hp: n.hp() as i64,
        hp_max: n.hp_max() as i64,
        profession: profession_label(n.profession()),
        school: s(n.menpai()),
        guild_name: s(n.guild_name()),
        guild_title: s(n.guild_title()),
        active_title: s(n.active_title()),
        active_title_tier: n.active_title_tier(),
        page: 0,
        level: n.level() as i64,
        chr_file: s(n.chr_file()),
        direction: n.direction() as i64,
        state: n.state().0 as i64,
        appearance_action: 0,
        interaction: entity_interaction(n.interaction()),
        monster_grade: monster_grade(n.monster_grade()),
        boss_kind: boss_kind(n.boss_kind()),
        asc_class: ascension_class(n.asc_class()),
        honor: n.honor() as i64,
        pk: i64::from(n.pk()),
        owner_name: s(n.owner_name()),
        wu_xing: source_wu_xing(n.element()),
        on_sale: n.on_sale(),
        sale_ad: s(n.sale_ad()),
        hidden: n.hidden(),
        sprite: crate::mount_appearance::player_sprite(n, player_sprite),
        item_definition_id: String::new(),
        item_icon: String::new(),
    }
}

fn entity_visual(v: p::SnapEntityVisual) -> Option<(String, Sprite)> {
    let kind = entity_kind_label(v.entity_kind().0);
    let chr_file = s(v.chr_file());
    let sprite = sprite(v.sprite())?;
    if kind.is_empty() || chr_file.is_empty() {
        return None;
    }
    Some((entity_visual_key(&kind, &chr_file), sprite))
}

fn sparse_items_from_slots(
    slots: Option<flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<p::ItemSlot<'_>>>>,
) -> Vec<ItemInstance> {
    slots
        .map(|slots| {
            slots
                .iter()
                .enumerate()
                .filter_map(|(i, slot)| item_instance_from_slot(i, slot))
                .collect()
        })
        .unwrap_or_default()
}

fn skill_entry_from_live(e: p::SkillEntry) -> SkillEntry {
    SkillEntry {
        skill_id: s(e.skill_id()),
        name: s(e.name()),
        level: e.level() as i64,
        cooldown: e.cooldown_ticks() as i64,
        exp: i64::from(e.exp()),
    }
}

fn task_variables_from_task_snapshot(
    snapshot: p::S2cTaskSnapshot,
) -> std::collections::BTreeMap<String, i32> {
    snapshot
        .variables()
        .map(|variables| {
            variables
                .iter()
                .filter_map(|variable| {
                    variable
                        .key()
                        .map(|key| (key.to_string(), variable.value()))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn team_member_from_live(member: p::TeamMember, leader: &str) -> TeamMember {
    let name = s(member.name());
    TeamMember {
        is_leader: !leader.is_empty() && name == leader,
        name,
        level: member.level() as i64,
        prof: profession_label(member.profession().0),
        hp: [member.life() as i64, member.life_max() as i64],
        online_client: xlqy_core::OnlineClient::from_wire(member.online_client().0),
        gender: gender(member.gender().0),
    }
}

fn team_from_update(update: p::S2cTeamUpdate) -> TeamSnap {
    let leader = s(update.leader());
    TeamSnap {
        leader: leader.clone(),
        // The current player's identity is applied at the world boundary.
        is_leader: false,
        exp_mode: if update.exp_mode() == 1 {
            TeamExpMode::Shared
        } else {
            TeamExpMode::Exclusive
        },
        item_mode: match update.item_mode() {
            1 => TeamItemMode::Free,
            2 => TeamItemMode::RoundRobin,
            _ => TeamItemMode::Personal,
        },
        members: update
            .members()
            .map(|members| {
                members
                    .iter()
                    .map(|member| team_member_from_live(member, &leader))
                    .collect()
            })
            .unwrap_or_default(),
    }
}

fn userdata_from_team_inspection(inspection: p::TeamInspection) -> UserData {
    UserData {
        inspection_kind: match inspection.kind() {
            p::TeamInspectionKind::Attributes => TeamInspectionKind::Attributes,
            p::TeamInspectionKind::Coordinates => TeamInspectionKind::Coordinates,
            p::TeamInspectionKind::Equipment => TeamInspectionKind::Equipment,
            _ => TeamInspectionKind::Unspecified,
        },
        name: s(inspection.name()),
        favor: inspection.favor() as i64,
        level: inspection.level() as i64,
        fame: inspection.fame() as i64,
        partner: s(inspection.partner()),
        prof: profession_label(inspection.profession().0),
        guild: String::new(),
        relation: String::new(),
        location: s(inspection.map_id()),
        x: i64::from(inspection.x()),
        y: i64::from(inspection.y()),
        portrait: inspection.portrait() as i64,
        gender: gender(inspection.gender().0),
        asc_class: inspection.asc_class().0,
        asc_path: inspection.asc_path(),
        exp: inspection.exp(),
        numen: i64::from(inspection.numen()),
        honor: i64::from(inspection.honor()),
        rank: i64::from(inspection.rank()),
        flower: s(inspection.flower()),
        married: inspection.married(),
        master: s(inspection.master()),
        prentice: s(inspection.prentice()),
        details_visible: inspection.details_visible(),
        strength: i64::from(inspection.strength()),
        celerity: i64::from(inspection.celerity()),
        body: i64::from(inspection.body()),
        soul: i64::from(inspection.soul()),
        base_pts: i64::from(inspection.base_pts()),
        attack_wu_xing: i64::from(inspection.attack_wu_xing()),
        defend_wu_xing: i64::from(inspection.defend_wu_xing()),
        phys: [
            i64::from(inspection.phys_atk()),
            i64::from(inspection.phys_def()),
        ],
        magic: [
            i64::from(inspection.magic_atk()),
            i64::from(inspection.magic_def()),
        ],
        fire: [
            i64::from(inspection.fire_atk()),
            i64::from(inspection.fire_def()),
        ],
        thunder: [
            i64::from(inspection.lightning_atk()),
            i64::from(inspection.lightning_def()),
        ],
        ice: [
            i64::from(inspection.ice_atk()),
            i64::from(inspection.ice_def()),
        ],
        poison: [
            i64::from(inspection.poison_atk()),
            i64::from(inspection.poison_def()),
        ],
        accuracy: i64::from(inspection.accuracy()),
        dodge: i64::from(inspection.dodge()),
        life: [
            i64::from(inspection.life()),
            i64::from(inspection.life_max()),
        ],
        thew: [
            i64::from(inspection.thew()),
            i64::from(inspection.thew_max()),
        ],
        mana: [
            i64::from(inspection.mana()),
            i64::from(inspection.mana_max()),
        ],
        equip: sparse_items_from_slots(inspection.equip()),
        bag: sparse_items_from_slots(inspection.bag()),
        gold: i64::try_from(inspection.gold()).unwrap_or(i64::MAX),
    }
}

fn friend_from_live(friend: p::FriendEntry) -> FriendRow {
    FriendRow {
        name: s(friend.name()),
        online: friend.online(),
        favor: i64::from(friend.favor()),
        other_favor: i64::from(friend.other_favor()),
        online_client: xlqy_core::OnlineClient::from_wire(friend.online_client().0),
        ..Default::default()
    }
}

fn item_from_trade_offer(offer: p::TradeOfferItem) -> Option<ItemInstance> {
    offer.item().and_then(|item| {
        let mut instance = item_instance_from_slot(offer.slot() as usize, item)?;
        instance.i = offer.slot() as i64;
        Some(instance)
    })
}

fn trade_from_state(state: p::S2cTradeState) -> TradeSnap {
    if !state.active() {
        return TradeSnap {
            reason: s(state.reason()),
            ..Default::default()
        };
    }
    TradeSnap {
        partner: s(state.partner_name()),
        mine: TradeSideSnap {
            gold: state.self_gold() as i64,
            locked: state.self_locked() || state.self_confirmed(),
            confirmed: state.self_confirmed(),
            items: state
                .self_items()
                .map(|items| items.iter().filter_map(item_from_trade_offer).collect())
                .unwrap_or_default(),
        },
        theirs: TradeSideSnap {
            gold: state.partner_gold() as i64,
            locked: state.partner_locked() || state.partner_confirmed(),
            confirmed: state.partner_confirmed(),
            items: state
                .partner_items()
                .map(|items| items.iter().filter_map(item_from_trade_offer).collect())
                .unwrap_or_default(),
        },
        reason: s(state.reason()),
    }
}

fn dialogue_convo_from_node(node: p::S2cDialogueNode) -> Option<Convo> {
    if node.kind().0 == 3 {
        return None;
    }
    let choices = node
        .choices()
        .map(|choices| {
            choices
                .iter()
                .map(|choice| DialogueChoice {
                    id: s(choice.id()),
                    label: s(choice.label()),
                    columns: choice
                        .columns()
                        .map(|columns| columns.iter().map(str::to_string).collect())
                        .unwrap_or_default(),
                    source_ordinal: choice.source_ordinal(),
                })
                .collect()
        })
        .unwrap_or_default();
    let presentation = node
        .presentation()
        .map(|presentation| DialoguePresentation {
            portrait_kind: DialoguePortraitKind::from_u8(presentation.portrait_kind().0),
            speaker_text: s(presentation.speaker_text()),
            resolved_portrait: s(presentation.resolved_portrait()),
            portrait_loaded: presentation.portrait_loaded(),
            pages: presentation
                .pages()
                .map(|pages| {
                    pages
                        .iter()
                        .map(|page| DialoguePage {
                            source_start: page.source_start(),
                            source_end: page.source_end(),
                            plain_text: s(page.plain_text()),
                            glyphs: page
                                .glyphs()
                                .map(|glyphs| {
                                    glyphs
                                        .iter()
                                        .map(|glyph| DialogueGlyph {
                                            source_offset: glyph.source_offset(),
                                            x: glyph.x(),
                                            line: glyph.line(),
                                            advance: glyph.advance(),
                                            font_index: glyph.font_index(),
                                            color_rgb: glyph.color_rgb(),
                                        })
                                        .collect()
                                })
                                .unwrap_or_default(),
                        })
                        .collect()
                })
                .unwrap_or_default(),
        })
        .unwrap_or_default();
    Some(Convo {
        interaction_id: s(node.interaction_id()),
        node_id: s(node.node_id()),
        npc_id: s(node.npc_id()),
        kind: DialogueNodeKind::from_u8(node.kind().0),
        speaker: s(node.speaker()),
        portrait: s(node.portrait()),
        text: s(node.text()),
        choices,
        input_max_bytes: node.input_max_bytes(),
        requires_response: node.requires_response(),
        allow_cancel: node.allow_cancel(),
        password_input: node.password_input(),
        presentation,
    })
}

/// Map an optional fbs vector of `T` through `f`, or `Vec::new()` when absent.
fn conv_vec<'a, T, U>(
    o: Option<flatbuffers::Vector<'a, T>>,
    f: fn(<T as flatbuffers::Follow<'a>>::Inner) -> U,
) -> Vec<U>
where
    T: flatbuffers::Follow<'a>,
{
    o.map(|v| v.iter().map(f).collect()).unwrap_or_default()
}

// ── leaf tables ──
fn char_(c: p::SnapChar) -> CharSnap {
    CharSnap {
        name: s(c.name()),
        prof: s(c.prof()),
        level: c.level() as i64,
        title: s(c.title()),
        guild_name: s(c.guild_name()),
        guild_title: s(c.guild_title()),
        active_title: s(c.active_title()),
        active_title_tier: c.active_title_tier(),
        online_client: xlqy_core::OnlineClient::from_wire(c.online_client().0),
        portrait: c.portrait() as i64,
        gender: gender(c.gender().0),
        exp: c.exp() as i64,
        numen: c.numen() as i64,
        fame: c.fame() as i64,
        honor: c.honor() as i64,
        // SnapChar has no initial PK-mode field yet; the first authoritative
        // S2cPkUpdate reconciles this local default.
        pk_mode: 0,
        rank: c.rank() as i64,
        asc_class: ascension_class(c.asc_class()),
        asc_path: c.asc_path(),
        married: c.married(),
        rota: s(c.rota()),
        partner: s(c.partner()),
        favor: c.favor() as i64,
        master: s(c.master()),
        prentice: s(c.prentice()),
        attack_wu_xing: c.attack_wu_xing().0,
        defend_wu_xing: c.defend_wu_xing().0,
        str_: c.strength() as i64,
        cel: c.celerity() as i64,
        body: c.body() as i64,
        soul: c.soul() as i64,
        base_pts: c.base_pts() as i64,
        accuracy: c.accuracy() as i64,
        dodge: c.dodge() as i64,
        life: [c.life() as i64, c.life_max() as i64],
        thew: [c.thew() as i64, c.thew_max() as i64],
        mana: [c.mana() as i64, c.mana_max() as i64],
        dander: [c.dander() as i64, c.dander_max() as i64],
        phys: [c.phys_atk() as i64, c.phys_def() as i64],
        magic: [c.magic_atk() as i64, c.magic_def() as i64],
        fire: [c.fire_atk() as i64, c.fire_def() as i64],
        thunder: [c.thunder_atk() as i64, c.thunder_def() as i64],
        ice: [c.ice_atk() as i64, c.ice_def() as i64],
        poison: [c.poison_atk() as i64, c.poison_def() as i64],
        gold: i64::try_from(c.gold()).unwrap_or(i64::MAX),
        fight_pts: c.fight_pts() as i64,
        live_pts: c.live_pts() as i64,
        x: c.x() as i64,
        y: c.y() as i64,
        map: s(c.map()),
        direction: c.direction(),
        dead: c.dead(),
        speed: c.speed() as i64,
        mount: c.mount(),
        sprite: sprite(c.sprite()),
        mount_sprite: sprite(c.mount_sprite()),
        manage_time_seconds: None,
    }
}

fn item_req(r: p::SnapItemReq) -> ItemReq {
    ItemReq {
        gender: r.gender() as i64,
        profession: r.profession() as i64,
        level: r.level() as i64,
        numen: r.numen() as i64,
        strength: r.strength() as i64,
        celerity: r.celerity() as i64,
        body: r.body() as i64,
        soul: r.soul() as i64,
    }
}

fn item_stats(st: p::SnapItemStats) -> ItemStats {
    // Six6 = [物理,法术,火,电,冰,毒]; matches core attack/defend[0..6].
    let six = |o: Option<&p::Six6>| {
        o.map(|x| {
            [
                x.phys() as i64,
                x.magic() as i64,
                x.fire() as i64,
                x.lightning() as i64,
                x.ice() as i64,
                x.poison() as i64,
            ]
        })
        .unwrap_or_default()
    };
    let four = |values: Option<flatbuffers::Vector<'_, i32>>| {
        let mut result = [0; 4];
        if let Some(values) = values {
            for (index, value) in values.iter().take(4).enumerate() {
                result[index] = i64::from(value);
            }
        }
        result
    };
    ItemStats {
        attack: six(st.attack()),
        defend: six(st.defend()),
        accuracy: st.accuracy() as i64,
        dodge: st.dodge() as i64,
        life: st.life() as i64,
        thew: st.thew() as i64,
        mana: st.mana() as i64,
        enhance: four(st.enhance()),
        restore: four(st.restore()),
        fetch: four(st.fetch()),
        luck: st.luck() as i64,
        speed: st.speed() as i64,
        gem_max: st.gem_max() as i64,
        durability_max: st.durability_max() as i64,
    }
}

#[cfg(test)]
#[path = "assistant_item_metadata_tests.rs"]
mod assistant_item_metadata_tests;

mod item_definition;
use item_definition::item_def;

fn skill_entry(e: p::SnapSkillEntry) -> SkillEntry {
    SkillEntry {
        skill_id: s(e.skill_id()),
        name: s(e.name()),
        level: e.level() as i64,
        cooldown: e.cooldown() as i64,
        exp: i64::from(e.exp()),
    }
}

fn skill_level(l: p::SnapSkillLevel) -> SkillLevel {
    let six = |value: Option<&p::Six6>| {
        value.map_or([0; 6], |value| {
            [
                value.phys() as i64,
                value.magic() as i64,
                value.fire() as i64,
                value.lightning() as i64,
                value.ice() as i64,
                value.poison() as i64,
            ]
        })
    };
    SkillLevel {
        summon_chr: s(l.summon_chr()),
        fight_point_cost: l.fight_point_cost() as i64,
        req_level: l.req_level() as i64,
        req_numen: l.req_numen() as i64,
        mana: l.mana() as i64,
        thew: l.thew() as i64,
        life: l.life() as i64,
        dander: l.dander() as i64,
        numen: l.numen() as i64,
        req_item: s(l.req_item()),
        cooldown: l.cooldown(),
        duration: l.duration(),
        cast_delay: l.cast_delay(),
        aoe_range: l.aoe_range() as i64,
        max_distance: l.max_distance() as i64,
        projectile_speed: l.projectile_speed() as i64,
        is_ultimate: l.is_ultimate(),
        req_skill: s(l.req_skill()),
        req_skill_level: l.req_skill_level() as i64,
        attack: six(l.attack()),
        defend: six(l.defend()),
        bonus_life: l.bonus_life() as i64,
        bonus_thew: l.bonus_thew() as i64,
        bonus_mana: l.bonus_mana() as i64,
        bonus_accuracy: l.bonus_accuracy() as i64,
        bonus_dodge: l.bonus_dodge() as i64,
        effects: l
            .effects()
            .map(|values| {
                values
                    .iter()
                    .map(|value| (s(value.key()), value.value() as i64))
                    .collect()
            })
            .unwrap_or_default(),
    }
}

fn skill_automation(value: Option<p::SnapSkillAutomation>) -> SkillAutomation {
    value
        .map(|automation| SkillAutomation {
            profession: s(automation.profession()),
            school: s(automation.school()),
            req_profession: s(automation.req_profession()),
            activation: skill_activation(automation.activation()),
            function: skill_function(automation.function()),
            target: skill_target(automation.target()),
            delivery: skill_delivery(automation.delivery()),
            attack_range: automation.attack_range() as i64,
            move_code: automation.move_code() as i64,
            target_range_x: automation.target_range_x(),
            target_range_y: automation.target_range_y(),
            lock_distance: automation.lock_distance(),
        })
        .unwrap_or_default()
}

fn skill_def(d: p::SnapSkillDef) -> SkillDef {
    SkillDef {
        skill_id: s(d.skill_id()),
        name: s(d.name()),
        page: d.page() as i64,
        func: s(d.func()),
        max_level: d.max_level() as i64,
        unlock_req_level: d.unlock_req_level() as i64,
        unlock_req_numen: d.unlock_req_numen() as i64,
        levels: d
            .levels()
            .map(|v| v.iter().map(skill_level).collect())
            .unwrap_or_default(),
        automation: skill_automation(d.automation()),
        description: s(d.description()),
        req_profession: s(d.req_profession()),
        wu_xing: s(d.wu_xing()),
    }
}

fn quick_skill_ids(
    values: Option<flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<&str>>>,
) -> [String; 10] {
    let mut result: [String; 10] = Default::default();
    if let Some(values) = values {
        for (index, value) in values.iter().take(result.len()).enumerate() {
            result[index] = value.to_string();
        }
    }
    result
}

fn quest_obj(o: p::SnapQuestObj) -> QuestObj {
    QuestObj {
        kind: s(o.kind()),
        target: s(o.target()),
        progress: o.progress() as i64,
        required: o.required() as i64,
        // TODO(fbs): add complete/category/npc/reward to SnapQuest(Obj); JSON has them today
        ..Default::default()
    }
}

fn quest(q: p::SnapQuest) -> Quest {
    Quest {
        title: s(q.title()),
        status: s(q.status()),
        text: s(q.text()),
        objectives: q
            .objectives()
            .map(|v| v.iter().map(quest_obj).collect())
            .unwrap_or_default(),
        ..Default::default()
    }
}

fn query_row(r: p::SnapQueryRow) -> QueryRow {
    QueryRow {
        npc: s(r.npc()),
        task: s(r.task()),
        level: r.level() as i64,
        taken: r.taken(),
        destinations: r
            .destinations()
            .map(|values| {
                values
                    .iter()
                    .map(|destination| QueryDestination {
                        map: s(destination.map()),
                        x: i64::from(destination.x()),
                        y: i64::from(destination.y()),
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

fn nearby(n: p::SnapNearby) -> NearbyPlayer {
    NearbyPlayer {
        id: s(n.id()),
        name: s(n.name()),
        level: n.level() as i64,
        prof: s(n.prof()),
    }
}

fn team_member(m: p::SnapTeamMember) -> TeamMember {
    TeamMember {
        name: s(m.name()),
        level: m.level() as i64,
        prof: s(m.prof()),
        hp: [m.hp() as i64, m.hp_max() as i64],
        is_leader: m.is_leader(),
        online_client: Default::default(),
        gender: Gender::Male,
    }
}

fn team(t: p::SnapTeam) -> TeamSnap {
    let leader = t
        .members()
        .and_then(|members| members.iter().find(|member| member.is_leader()))
        .and_then(|member| member.name())
        .unwrap_or("")
        .to_string();
    TeamSnap {
        leader,
        is_leader: t.is_leader(),
        exp_mode: TeamExpMode::Exclusive,
        item_mode: match t.loot_rule().unwrap_or("") {
            "自由" => TeamItemMode::Free,
            "轮流" => TeamItemMode::RoundRobin,
            _ => TeamItemMode::Personal,
        },
        members: t
            .members()
            .map(|v| v.iter().map(team_member).collect())
            .unwrap_or_default(),
    }
}

fn friend(f: p::SnapFriend) -> FriendRow {
    FriendRow {
        name: s(f.name()),
        level: f.level() as i64,
        online: f.online(),
        favor: f.favor() as i64,
        ..Default::default()
    }
}

fn trade_side(t: p::SnapTradeSide) -> TradeSideSnap {
    TradeSideSnap {
        gold: i64::try_from(t.gold()).unwrap_or(i64::MAX),
        locked: t.locked(),
        confirmed: false,
        items: t
            .items()
            .map(|v| v.iter().map(item).collect())
            .unwrap_or_default(),
    }
}

fn trade(t: p::SnapTrade) -> TradeSnap {
    TradeSnap {
        partner: s(t.partner()),
        mine: t.mine().map(trade_side).unwrap_or_default(),
        theirs: t.theirs().map(trade_side).unwrap_or_default(),
        reason: String::new(),
    }
}

fn combat(o: Option<p::SnapCombat>) -> Option<Combat> {
    o.map(|c| Combat {
        target_id: s(c.target_id()),
        name: s(c.name()),
        hp: c.hp() as i64,
    })
}

fn portal(pl: p::SnapPortal) -> Portal {
    Portal {
        x: pl.x() as i64,
        y: pl.y() as i64,
        to: s(pl.to()),
    }
}

fn convo(o: Option<p::SnapConvo>) -> Option<Convo> {
    o.map(|c| Convo {
        speaker: s(c.speaker()),
        text: s(c.text()),
        choices: c
            .options()
            .map(|v| {
                v.iter()
                    .map(|label| DialogueChoice {
                        label: label.to_string(),
                        ..Default::default()
                    })
                    .collect()
            })
            .unwrap_or_default(),
        ..Default::default()
    })
}

fn userdata(u: p::SnapUserData) -> UserData {
    UserData {
        name: s(u.name()),
        favor: u.favor() as i64,
        level: u.level() as i64,
        fame: u.fame() as i64,
        partner: s(u.partner()),
        prof: s(u.prof()),
        guild: s(u.guild()),
        relation: s(u.relation()),
        location: s(u.location()),
        portrait: u.portrait() as i64,
        gender: gender(u.gender().0),
        ..Default::default()
    }
}

fn craft_ingredient(value: p::SnapCraftIngredientDef) -> CraftIngredientDef {
    CraftIngredientDef {
        item_id: s(value.item_id()),
        item_name: s(value.item_name()),
        quantity: value.quantity(),
        available: value.available(),
    }
}

fn craft_recipe(value: p::SnapCraftRecipeDef) -> CraftRecipeDef {
    CraftRecipeDef {
        action: value.action(),
        operation: s(value.operation()),
        recipe: s(value.recipe()),
        output_item_id: s(value.output_item_id()),
        output_item_name: s(value.output_item_name()),
        output_quantity: value.output_quantity(),
        required_skill: s(value.required_skill()),
        required_skill_level: value.required_skill_level(),
        ingredients: conv_vec(value.ingredients(), craft_ingredient),
        available: value.available(),
    }
}

// ── top-level ──
/// Convert a decoded fbs `S2cWorldSnapshot` into the owned typed snapshot.
/// Missing (null) sub-tables fall back to `Default` — a partial snapshot is a
/// valid partial world, never an error.
pub fn world_from_snapshot(snap: p::S2cWorldSnapshot) -> WorldSnapshot {
    WorldSnapshot {
        motion_versions: Default::default(),
        char: snap.char().map(char_).unwrap_or_default(),
        entities: conv_vec(snap.entities(), entity),
        bag: conv_vec(snap.bag(), item),
        equip: conv_vec(snap.equip(), item),
        quick_items: conv_vec(snap.quick_items(), item),
        craft: conv_vec(snap.craft(), item),
        store: Vec::new(),
        sale: Vec::new(),
        store_gold: 0,
        item_gold: 0,
        store_gold_known: false,
        shop: None,
        last_shop_result: None,
        vending: None,
        vending_words: None,
        on_sale: false,
        sale_ad: String::new(),
        cursor: None,
        // item_defs / skill_defs are NOT in the per-tick snapshot — they arrive once
        // via the separate S2cCatalogue frame (see `decode_catalogue_frame`); the
        // client fills these from its cached catalogue before rendering.
        item_defs: Default::default(),
        skills: conv_vec(snap.skills(), skill_entry),
        quick_skill_ids: quick_skill_ids(snap.quick_skill_ids()),
        skill_defs: Default::default(),
        craft_recipes: Default::default(),
        craft_result: None,
        craft_effect_start: None,
        enhance_prompt: None,
        craft_prompt: None,
        entity_visuals: Default::default(),
        quests: conv_vec(snap.quests(), quest),
        task_variables: std::collections::BTreeMap::new(),
        task_completion_counts: None,
        task_query: conv_vec(snap.task_query(), query_row),
        chat_log: Default::default(),
        // Client-only assistant state; platforms sync it before action results.
        assistant_running: false,
        nearby: conv_vec(snap.nearby(), nearby),
        team: snap.team().map(team).unwrap_or_default(),
        pending_team_invitation: None,
        pending_team_application: None,
        friends: conv_vec(snap.friends(), friend),
        enemies: conv_vec(snap.enemies(), friend),
        blocked: conv_vec(snap.blocked(), friend),
        pending_friend_invitation: None,
        trade: snap.trade().map(trade).unwrap_or_default(),
        pending_trade_invitation: None,
        guild: GuildSnap::default(),
        inspected_guild: None,
        userdata: snap.userdata().map(userdata).unwrap_or_default(),
        portals: conv_vec(snap.portals(), portal),
        // The login snapshot has no map PK mode; the following EnterMap does.
        map_pk_mode: 0,
        combat: combat(snap.combat()),
        convo: convo(snap.convo()),
        // Status effects are carried by the frequent typed state update, not
        // the heavyweight initial world snapshot.
        status_effects: Vec::new(),
        // Like the status strip, control countdowns arrive with StateUpdate.
        control: Default::default(),
        item_locked: false,
        autoplay: snap.autoplay(),
        ..WorldSnapshot::default()
    }
}

/// Verify + decode a raw fbs buffer whose root is `S2cWorldSnapshot`, producing a
/// `WorldSnapshot`. Returns `Err` only when the buffer fails flatbuffers verification.
pub fn decode_world_snapshot(buf: &[u8]) -> Result<WorldSnapshot, flatbuffers::InvalidFlatbuffer> {
    let snap = flatbuffers::root::<p::S2cWorldSnapshot>(buf)?;
    Ok(world_from_snapshot(snap))
}

/// Decode a full WS frame (a size-prefixed `S2cWrapper`, exactly as the server
/// pushes) into a `WorldSnapshot` — **only** when it carries an
/// `S2cWorldSnapshot`. Returns `None` for any other frame kind (the client keeps
/// its existing state / handles that message elsewhere) or a buffer that fails
/// flatbuffers verification. This is the client's live-stream entry point.
pub fn decode_s2c_frame(buf: &[u8]) -> Option<WorldSnapshot> {
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(buf).ok()?;
    // `msg_as_s2c_world_snapshot` yields Some only when msg_type matches — so this
    // both type-checks the union and extracts the table in one step.
    let snap = wrapper.msg_as_s2c_world_snapshot()?;
    Some(world_from_snapshot(snap))
}

/// Decode a WS frame carrying an `S2cCatalogue` (the static item/skill defs sent
/// ONCE at login) into `(item_defs, skill_defs)`. Returns `None` for any other
/// frame. The client caches the result and fills it into each rendered
/// `WorldSnapshot` (which itself no longer carries these static tables).
pub fn decode_catalogue_frame(
    buf: &[u8],
) -> Option<(
    Vec<ItemDef>,
    Vec<SkillDef>,
    std::collections::HashMap<String, Sprite>,
    Vec<QueryRow>,
    Vec<CraftRecipeDef>,
)> {
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(buf).ok()?;
    let cat = wrapper.msg_as_s2c_catalogue()?;
    let entity_visuals = cat
        .entity_visuals()
        .map(|visuals| visuals.iter().filter_map(entity_visual).collect())
        .unwrap_or_default();
    Some((
        conv_vec(cat.item_defs(), item_def),
        conv_vec(cat.skill_defs(), skill_def),
        entity_visuals,
        conv_vec(cat.task_query(), query_row),
        conv_vec(cat.craft_recipes(), craft_recipe),
    ))
}

// ── live fbs transport (real cutover) ───────────────────────────────────────
// The server frames each message as `[u32 LE len][plain C2s/S2c wrapper]` (see
// server ws.rs write_frame; over WS the len + payload may arrive as separate
// binary messages, so the caller reassembles a byte stream). These helpers work
// on the PLAIN (non-size-prefixed) wrapper payload — the caller strips the len.

use flatbuffers::FlatBufferBuilder;

pub(crate) fn finish_c2s(
    mut b: FlatBufferBuilder,
    msg_type: p::AnyC2s,
    msg: flatbuffers::WIPOffset<flatbuffers::UnionWIPOffset>,
) -> Vec<u8> {
    let w = p::C2sWrapper::create(
        &mut b,
        &p::C2sWrapperArgs {
            msg_type,
            msg: Some(msg),
        },
    );
    // decode_c2s uses size_prefixed_root → the payload itself must be size-prefixed
    // (the transport then wraps this in its own [u32 LE len] frame).
    b.finish_size_prefixed(w, None);
    b.finished_data().to_vec()
}

pub fn encode_chat(channel: u8, text: &str, to: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let text = b.create_string(text);
    let to = b.create_string(to);
    let message = p::C2sChat::create(
        &mut b,
        &p::C2sChatArgs {
            channel: p::Channel(channel),
            text: Some(text),
            to: Some(to),
        },
    );
    finish_c2s(b, p::AnyC2s::C2sChat, message.as_union_value())
}

/// C2s `Login` (dev server auto-registers on first login). Plain payload.
/// `client` names the client kind (graphical or web); a login from a known
/// client kind takes over a live session of the same account.
pub fn encode_login(
    account: &str,
    password: &str,
    version: u32,
    client: xlqy_core::OnlineClient,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let acc = b.create_string(account);
    let pw = b.create_string(password);
    let m = p::C2sLogin::create(
        &mut b,
        &p::C2sLoginArgs {
            account: Some(acc),
            password: Some(pw),
            version,
            client_kind: p::ClientKind(client.wire_value()), ..Default::default() // no locale = zh
        },
    );
    finish_c2s(b, p::AnyC2s::C2sLogin, m.as_union_value())
}

/// Fetch one authoritative map over the game transport. IDs are connection-
/// global and nonzero; the server validates the map against its catalogue.
pub fn encode_map_request(request_id: u64, map: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let map = b.create_string(map);
    let m = p::C2sMapRequest::create(
        &mut b,
        &p::C2sMapRequestArgs {
            request_id,
            map: Some(map),
        },
    );
    finish_c2s(b, p::AnyC2s::C2sMapRequest, m.as_union_value())
}

/// Query the authoritative source path on the same ordered game transport.
/// `strict_source` is required for remote actor manual paths, which must not
/// silently use the local click-to-walk straight-line fallback.
pub fn encode_path_request(
    request_id: u64,
    map: &str,
    start: (u16, u16),
    end: (u16, u16),
    mounted: bool,
    strict_source: bool,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let map = b.create_string(map);
    let start = p::MapCoord::new(i32::from(start.0), i32::from(start.1));
    let end = p::MapCoord::new(i32::from(end.0), i32::from(end.1));
    let m = p::C2sPathRequest::create(
        &mut b,
        &p::C2sPathRequestArgs {
            request_id,
            map: Some(map),
            start: Some(&start),
            end: Some(&end),
            mounted,
            strict_source,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sPathRequest, m.as_union_value())
}

/// C2s `Move` (walk to tile).
pub fn encode_move(dest_x: u16, dest_y: u16) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sMove::create(&mut b, &p::C2sMoveArgs { dest_x, dest_y });
    finish_c2s(b, p::AnyC2s::C2sMove, m.as_union_value())
}

/// C2s `Run`: starts the source-compatible movement lifecycle.
pub fn encode_run(x: u16, y: u16, dest_x: u16, dest_y: u16, speed: u8) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sRun::create(
        &mut b,
        &p::C2sRunArgs {
            x,
            y,
            dest_x,
            dest_y,
            speed,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sRun, m.as_union_value())
}

/// C2s `Stand`: ends the source-compatible movement lifecycle.
pub fn encode_stand(
    x: u16,
    y: u16,
    direction: u8,
    appearance_action: u8,
    contact_name: &str,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let contact_name = b.create_string(contact_name);
    let m = p::C2sStand::create(
        &mut b,
        &p::C2sStandArgs {
            x,
            y,
            direction: direction % 8,
            appearance_action,
            contact_name: Some(contact_name),
        },
    );
    finish_c2s(b, p::AnyC2s::C2sStand, m.as_union_value())
}

pub fn encode_set_mount(mounted: bool) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sSetMount::create(&mut b, &p::C2sSetMountArgs { mounted });
    finish_c2s(b, p::AnyC2s::C2sSetMount, m.as_union_value())
}

pub fn encode_sit() -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sSit::create(&mut b, &p::C2sSitArgs {});
    finish_c2s(b, p::AnyC2s::C2sSit, m.as_union_value())
}

pub fn encode_revive(method: u8) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sRevive::create(&mut b, &p::C2sReviveArgs { method });
    finish_c2s(b, p::AnyC2s::C2sRevive, m.as_union_value())
}

pub fn encode_set_pk_mode(mode: u8) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sSetPkMode::create(
        &mut b,
        &p::C2sSetPkModeArgs {
            mode: i32::from(mode),
        },
    );
    finish_c2s(b, p::AnyC2s::C2sSetPkMode, m.as_union_value())
}

pub fn encode_quit() -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sQuit::create(&mut b, &p::C2sQuitArgs {});
    finish_c2s(b, p::AnyC2s::C2sQuit, m.as_union_value())
}

pub fn encode_trust_manage() -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sTrustManage::create(&mut b, &p::C2sTrustManageArgs {});
    finish_c2s(b, p::AnyC2s::C2sTrustManage, m.as_union_value())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiActionEncodeError {
    InvalidIndex { action: String, value: u64 },
    InvalidArgument { action: String, value: String },
    UnsupportedAction { action: String },
}

impl From<CommandError> for UiActionEncodeError {
    fn from(error: CommandError) -> Self {
        match error {
            CommandError::InvalidIndex { verb, value } => Self::InvalidIndex {
                action: verb,
                value,
            },
            CommandError::InvalidArgument { verb, value } => Self::InvalidArgument {
                action: verb,
                value,
            },
            CommandError::UnsupportedAction { verb } => Self::UnsupportedAction { action: verb },
        }
    }
}

pub fn encode_alloc_stat(stat: &str, points: i32) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let stat = b.create_string(stat);
    let m = p::C2sAllocStat::create(
        &mut b,
        &p::C2sAllocStatArgs {
            stat: Some(stat),
            points,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sAllocStat, m.as_union_value())
}

pub fn encode_equip(bag_slot: u8) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sEquip::create(&mut b, &p::C2sEquipArgs { bag_slot });
    finish_c2s(b, p::AnyC2s::C2sEquip, m.as_union_value())
}

pub fn encode_unequip(equip_slot: u8) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sUnequip::create(&mut b, &p::C2sUnequipArgs { equip_slot });
    finish_c2s(b, p::AnyC2s::C2sUnequip, m.as_union_value())
}

pub fn encode_move_bag_item(from_slot: u8, to_slot: u8) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sMoveItem::create(
        &mut b,
        &p::C2sMoveItemArgs {
            from_container: p::ItemContainer::Bag,
            from_slot,
            to_container: p::ItemContainer::Bag,
            to_slot,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sMoveItem, m.as_union_value())
}

pub fn encode_move_item(
    from_container: u8,
    from_slot: u8,
    to_container: u8,
    to_slot: u8,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let message = p::C2sMoveItem::create(
        &mut b,
        &p::C2sMoveItemArgs {
            from_container: p::ItemContainer(from_container),
            from_slot,
            to_container: p::ItemContainer(to_container),
            to_slot,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sMoveItem, message.as_union_value())
}

pub fn encode_transfer_store_gold(amount: i64) -> Vec<u8> {
    let mut builder = FlatBufferBuilder::new();
    let message =
        p::C2sTransferStoreGold::create(&mut builder, &p::C2sTransferStoreGoldArgs { amount });
    finish_c2s(
        builder,
        p::AnyC2s::C2sTransferStoreGold,
        message.as_union_value(),
    )
}

pub fn encode_open_shop(shop_id: &str, npc_id: &str, cash_menu: bool) -> Vec<u8> {
    let mut builder = FlatBufferBuilder::new();
    let shop_id = builder.create_string(shop_id);
    let npc_id = builder.create_string(npc_id);
    let message = p::C2sOpenShop::create(
        &mut builder,
        &p::C2sOpenShopArgs {
            shop_id: Some(shop_id),
            npc_id: Some(npc_id),
            cash_menu,
        },
    );
    finish_c2s(builder, p::AnyC2s::C2sOpenShop, message.as_union_value())
}

pub fn encode_buy_item(shop_id: &str, npc_id: &str, item_name: &str, quantity: u16) -> Vec<u8> {
    let mut builder = FlatBufferBuilder::new();
    let shop_id = builder.create_string(shop_id);
    let npc_id = builder.create_string(npc_id);
    let item_name = builder.create_string(item_name);
    let message = p::C2sBuyItem::create(
        &mut builder,
        &p::C2sBuyItemArgs {
            item_name: Some(item_name),
            quantity,
            shop_id: Some(shop_id),
            npc_id: Some(npc_id),
        },
    );
    finish_c2s(builder, p::AnyC2s::C2sBuyItem, message.as_union_value())
}

pub fn encode_sell_item(shop_id: &str, npc_id: &str, bag_slot: u8, quantity: u16) -> Vec<u8> {
    let mut builder = FlatBufferBuilder::new();
    let shop_id = builder.create_string(shop_id);
    let npc_id = builder.create_string(npc_id);
    let message = p::C2sSellItem::create(
        &mut builder,
        &p::C2sSellItemArgs {
            bag_slot,
            quantity,
            shop_id: Some(shop_id),
            npc_id: Some(npc_id),
        },
    );
    finish_c2s(builder, p::AnyC2s::C2sSellItem, message.as_union_value())
}

pub fn encode_vending_command(
    command: VendingCommand,
    target_id: &str,
    slot: u8,
    unit_price: u64,
    advertisement: &str,
) -> Vec<u8> {
    let mut builder = FlatBufferBuilder::new();
    let target_id = builder.create_string(target_id);
    let advertisement = builder.create_string(advertisement);
    let message = p::C2sVendingCommand::create(
        &mut builder,
        &p::C2sVendingCommandArgs {
            command: p::VendingCommand(command as u8),
            target_id: Some(target_id),
            slot,
            unit_price,
            advertisement: Some(advertisement),
        },
    );
    finish_c2s(
        builder,
        p::AnyC2s::C2sVendingCommand,
        message.as_union_value(),
    )
}

pub fn encode_buy_vending_item(
    seller_id: &str,
    slot: u8,
    quantity: u16,
    expected_unit_price: u64,
) -> Vec<u8> {
    let mut builder = FlatBufferBuilder::new();
    let seller_id = builder.create_string(seller_id);
    let message = p::C2sBuyVendingItem::create(
        &mut builder,
        &p::C2sBuyVendingItemArgs {
            seller_id: Some(seller_id),
            slot,
            quantity,
            expected_unit_price,
        },
    );
    finish_c2s(
        builder,
        p::AnyC2s::C2sBuyVendingItem,
        message.as_union_value(),
    )
}

pub fn encode_item_service(
    service: ShopItemService,
    container: u8,
    slot: u8,
    all_items: bool,
    shop_id: &str,
    npc_id: &str,
) -> Vec<u8> {
    let mut builder = FlatBufferBuilder::new();
    let shop_id = builder.create_string(shop_id);
    let npc_id = builder.create_string(npc_id);
    let service = match service {
        ShopItemService::Identify => p::ItemService::Identify,
        ShopItemService::Repair => p::ItemService::Repair,
    };
    let message = p::C2sItemService::create(
        &mut builder,
        &p::C2sItemServiceArgs {
            service,
            container: p::ItemContainer(container),
            slot,
            all_items,
            shop_id: Some(shop_id),
            npc_id: Some(npc_id),
        },
    );
    finish_c2s(builder, p::AnyC2s::C2sItemService, message.as_union_value())
}

pub fn encode_craft(action: u8, recipe: &str, quantity: u8) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let recipe = b.create_string(recipe);
    let message = p::C2sCraft::create(
        &mut b,
        &p::C2sCraftArgs {
            action,
            recipe: Some(recipe),
            quantity,
            ..Default::default()
        },
    );
    finish_c2s(b, p::AnyC2s::C2sCraft, message.as_union_value())
}

/// The 炼化/升华 cost-confirm request (`C2sCraft.prompt`).
pub fn encode_craft_prompt(action: u8) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let message = p::C2sCraft::create(
        &mut b,
        &p::C2sCraftArgs {
            action,
            quantity: 1,
            prompt: true,
            ..Default::default()
        },
    );
    finish_c2s(b, p::AnyC2s::C2sCraft, message.as_union_value())
}

pub fn encode_drop_item(bag_slot: u8, quantity: u16) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sDropItem::create(&mut b, &p::C2sDropItemArgs { bag_slot, quantity });
    finish_c2s(b, p::AnyC2s::C2sDropItem, m.as_union_value())
}

pub fn encode_sort_bag() -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sSortBag::create(&mut b, &p::C2sSortBagArgs {});
    finish_c2s(b, p::AnyC2s::C2sSortBag, m.as_union_value())
}

pub fn encode_split_item(from_slot: u8, quantity: u16, to_slot: u8) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let args = p::C2sSplitItemArgs {
        from_slot,
        quantity,
        to_slot,
    };
    let m = p::C2sSplitItem::create(&mut b, &args);
    finish_c2s(b, p::AnyC2s::C2sSplitItem, m.as_union_value())
}

pub fn encode_item_command(command: u8, container: u8, slot: u8, value: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let value = (!value.is_empty()).then(|| b.create_string(value));
    let cmd = match command {
        1 => p::ItemCommand::Bind,
        2 => p::ItemCommand::RenamePet,
        3 => p::ItemCommand::Lock,
        4 => p::ItemCommand::Unlock,
        5 => p::ItemCommand::ReleasePet,
        6 => p::ItemCommand::Destroy,
        _ => p::ItemCommand::ItemCommandUnspecified,
    };
    let cont = match container {
        1 => p::ItemContainer::Equip,
        2 => p::ItemContainer::Cursor,
        _ => p::ItemContainer::Bag,
    };
    let m = p::C2sItemCommand::create(
        &mut b,
        &p::C2sItemCommandArgs {
            command: cmd,
            container: cont,
            slot,
            value,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sItemCommand, m.as_union_value())
}

pub fn encode_use_bag_item(slot: u8) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sUseItem::create(
        &mut b,
        &p::C2sUseItemArgs {
            slot,
            container: p::ItemContainer::Bag,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sUseItem, m.as_union_value())
}

pub fn encode_use_quick_item(slot: u8) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sUseItem::create(
        &mut b,
        &p::C2sUseItemArgs {
            slot,
            container: p::ItemContainer::Quick,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sUseItem, m.as_union_value())
}

/// Request one authoritative source portal by its catalogue identity.
///
/// Region traversal still requires the server-owned player position to be
/// inside the original trap quad; encoding the identity here does not bypass
/// any portal, task, currency, or destination validation.
pub fn encode_use_portal(portal_id: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let portal_id = b.create_string(portal_id);
    let message = p::C2sUsePortal::create(
        &mut b,
        &p::C2sUsePortalArgs {
            portal_id: Some(portal_id),
            ..Default::default()
        },
    );
    finish_c2s(b, p::AnyC2s::C2sUsePortal, message.as_union_value())
}

pub fn encode_set_portrait(portrait: u8) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let m = p::C2sSetPortrait::create(&mut b, &p::C2sSetPortraitArgs { portrait });
    finish_c2s(b, p::AnyC2s::C2sSetPortrait, m.as_union_value())
}

pub fn encode_upgrade_skill(skill_id: &str) -> Vec<u8> {
    encode_skill_command(p::SkillCommandKind::Upgrade, skill_id, 0)
}

pub fn encode_clear_quick_skill(skill_id: &str) -> Vec<u8> {
    encode_skill_command(p::SkillCommandKind::ClearQuick, skill_id, 0)
}

pub fn encode_assign_quick_skill(skill_id: &str, slot: u8) -> Vec<u8> {
    encode_skill_command(p::SkillCommandKind::AssignQuick, skill_id, slot)
}

fn encode_skill_command(kind: p::SkillCommandKind, skill_id: &str, slot: u8) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let skill_id = b.create_string(skill_id);
    let m = p::C2sSkillCommand::create(
        &mut b,
        &p::C2sSkillCommandArgs {
            kind,
            skill_id: Some(skill_id),
            slot,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sSkillCommand, m.as_union_value())
}

pub use crate::attack::{encode_attack, encode_forced_attack};

pub fn encode_pickup(drop_id: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let drop_id = b.create_string(drop_id);
    let message = p::C2sPickup::create(
        &mut b,
        &p::C2sPickupArgs {
            drop_id: Some(drop_id),
        },
    );
    finish_c2s(b, p::AnyC2s::C2sPickup, message.as_union_value())
}

pub fn encode_use_skill(skill_id: &str, target_id: &str, target_x: u16, target_y: u16) -> Vec<u8> {
    encode_use_skill_with_action_id(skill_id, target_id, target_x, target_y, 0)
}

pub fn encode_use_skill_with_action_id(
    skill_id: &str,
    target_id: &str,
    target_x: u16,
    target_y: u16,
    client_action_id: u64,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let skill_id = b.create_string(skill_id);
    let target_id = b.create_string(target_id);
    let empty = b.create_string("");
    let m = p::C2sUseSkill::create(
        &mut b,
        &p::C2sUseSkillArgs {
            skill_name: Some(empty),
            target_type: 0,
            target_id: Some(target_id),
            target_x,
            target_y,
            skill_id: Some(skill_id),
            client_action_id,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sUseSkill, m.as_union_value())
}

pub fn encode_debug_actor_bars(
    template_id: &str,
    pet_combat: bool,
    lethal_preview: bool,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let template_id = b.create_string(template_id);
    let message = p::C2sDebugActorBars::create(
        &mut b,
        &p::C2sDebugActorBarsArgs {
            template_id: Some(template_id),
            pet_combat,
            lethal_preview,
            engage_existing_actor: false,
            expected_actor_id: None,
            expected_actor_x: 0,
            expected_actor_y: 0,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sDebugActorBars, message.as_union_value())
}

/// Debug-only second phase: arm an existing standing showcase actor without
/// respawning it or changing the player, pet, or actor coordinates.
pub fn encode_debug_engage_existing_actor(actor_id: &str, x: u16, y: u16) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let actor_id = b.create_string(actor_id);
    let message = p::C2sDebugActorBars::create(
        &mut b,
        &p::C2sDebugActorBarsArgs {
            template_id: None,
            pet_combat: false,
            lethal_preview: false,
            engage_existing_actor: true,
            expected_actor_id: Some(actor_id),
            expected_actor_x: x,
            expected_actor_y: y,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sDebugActorBars, message.as_union_value())
}

pub fn encode_debug_skill_fixture(skill_id: &str, level: u8, player_dead: bool) -> Vec<u8> {
    encode_debug_skill_state_fixture(skill_id, level, player_dead, 90, true)
}

pub fn encode_debug_skill_state_fixture(
    skill_id: &str,
    level: u8,
    player_dead: bool,
    player_level: u8,
    learned: bool,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let skill_id = b.create_string(skill_id);
    let message = p::C2sDebugSkillFixture::create(
        &mut b,
        &p::C2sDebugSkillFixtureArgs {
            skill_id: Some(skill_id),
            level: level.max(1),
            player_dead,
            player_level: player_level.max(1),
            learned,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sDebugSkillFixture, message.as_union_value())
}

/// Test and UI control-plane command using the same production FlatBuffers
/// boundary as every other assistant client. The server remains authoritative
/// for validation and revision arbitration.
pub fn encode_assistant_combat_config(
    client_request_id: u64,
    expected_runtime_revision: u64,
    expected_config_revision: u64,
) -> Vec<u8> {
    let config = AssistantConfigState {
        medicine: Default::default(),
        meditation: Default::default(),
        escape: Default::default(),
        auto_mount: false,
        chat: Default::default(),
        auto_team: false,
        auto_repair: false,
        auto_identify: false,
        auto_open_package: false,
        efficiency: Default::default(),
        show_life: true,
        auto_capture: false,
        activities: vec![AssistantActivityConfigState {
            kind: p::AssistantActivityKind::Combat.0,
            enabled: true,
            filter: AssistantTargetFilterState {
                name_filter_enabled: Some(true),
                include_exact_names: vec!["七彩锦鸡".to_string()],
                ..Default::default()
            },
        }],
        attack_skills: vec![AssistantSkillSlotState {
            quick_slot: Some(0),
            min_interval_ms: 3_000,
            ..Default::default()
        }],
        support_skills: vec![AssistantSkillSlotState {
            quick_slot: Some(6),
            min_interval_ms: 30_000,
            ..Default::default()
        }],
    };
    encode_assistant_config(
        client_request_id,
        0,
        expected_runtime_revision,
        expected_config_revision,
        xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
        &config,
    )
}

fn assistant_string_vector<'a>(
    b: &mut FlatBufferBuilder<'a>,
    values: &[String],
) -> flatbuffers::WIPOffset<flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<&'a str>>> {
    let values = values
        .iter()
        .map(|value| b.create_string(value))
        .collect::<Vec<_>>();
    b.create_vector(&values)
}

fn build_assistant_config<'a>(
    b: &mut FlatBufferBuilder<'a>,
    config: &AssistantConfigState,
) -> flatbuffers::WIPOffset<p::AssistantConfig<'a>> {
    let mut activities = Vec::with_capacity(config.activities.len());
    for activity in &config.activities {
        let include_template_ids =
            assistant_string_vector(b, &activity.filter.include_template_ids);
        let exclude_template_ids =
            assistant_string_vector(b, &activity.filter.exclude_template_ids);
        let include_exact_names = assistant_string_vector(b, &activity.filter.include_exact_names);
        let exclude_exact_names = assistant_string_vector(b, &activity.filter.exclude_exact_names);
        let excluded_monster_grades = activity
            .filter
            .excluded_monster_grades
            .iter()
            .map(|value| p::MonsterGrade(*value))
            .collect::<Vec<_>>();
        let excluded_monster_grades = b.create_vector(&excluded_monster_grades);
        let mut preference_offsets = Vec::with_capacity(activity.filter.preferences.len());
        for preference in &activity.filter.preferences {
            let template_id = b.create_string(&preference.template_id);
            let exact_name = b.create_string(&preference.exact_name);
            preference_offsets.push(p::AssistantTargetPreference::create(
                b,
                &p::AssistantTargetPreferenceArgs {
                    template_id: Some(template_id),
                    exact_name: Some(exact_name),
                    monster_grade: p::MonsterGrade(preference.monster_grade),
                    boss_kind: p::BossKind(preference.boss_kind),
                    priority: preference.priority,
                },
            ));
        }
        let preferences = b.create_vector(&preference_offsets);
        let filter = p::AssistantTargetFilter::create(
            b,
            &p::AssistantTargetFilterArgs {
                name_filter_enabled: activity.filter.name_filter_enabled,
                include_template_ids: Some(include_template_ids),
                exclude_template_ids: Some(exclude_template_ids),
                include_exact_names: Some(include_exact_names),
                exclude_exact_names: Some(exclude_exact_names),
                excluded_monster_grades: Some(excluded_monster_grades),
                boss_policy: p::AssistantBossPolicy(activity.filter.boss_policy),
                preferences: Some(preferences),
            },
        );
        activities.push(p::AssistantActivityConfig::create(
            b,
            &p::AssistantActivityConfigArgs {
                kind: p::AssistantActivityKind(activity.kind),
                enabled: activity.enabled,
                filter: Some(filter),
            },
        ));
    }
    let activities = b.create_vector(&activities);
    let mut build_skill_slots = |slots: &[AssistantSkillSlotState]| {
        let mut offsets = Vec::with_capacity(slots.len());
        for slot in slots {
            let skill_id = b.create_string(&slot.skill_id);
            let require_buff_absent = b.create_string(&slot.condition.require_buff_absent);
            let condition = p::AssistantSkillCondition::create(
                b,
                &p::AssistantSkillConditionArgs {
                    min_nearby_targets: slot.condition.min_nearby_targets,
                    target_life_below_percent: slot.condition.target_life_below_percent,
                    actor_life_above_percent: slot.condition.actor_life_above_percent,
                    actor_mana_above_percent: slot.condition.actor_mana_above_percent,
                    actor_thew_above_percent: slot.condition.actor_thew_above_percent,
                    boss_only: slot.condition.boss_only,
                    require_buff_absent: Some(require_buff_absent),
                },
            );
            offsets.push(p::AssistantSkillSlot::create(
                b,
                &p::AssistantSkillSlotArgs {
                    disabled: slot.disabled,
                    quick_slot: slot.quick_slot.unwrap_or(255),
                    skill_id: Some(skill_id),
                    min_interval_ms: slot.min_interval_ms,
                    condition: Some(condition),
                },
            ));
        }
        b.create_vector(&offsets)
    };
    let attack_skills = build_skill_slots(&config.attack_skills);
    let support_skills = build_skill_slots(&config.support_skills);
    let medicine = crate::assistant_medicine::encode(b, &config.medicine);
    let meditation = crate::assistant_meditation::encode(b, &config.meditation);
    let escape = crate::assistant_escape::encode(b, &config.escape);
    let chat = crate::assistant_chat::encode(b, &config.chat);
    let efficiency = p::AssistantEfficiencyConfig::create(
        b,
        &p::AssistantEfficiencyConfigArgs {
            enabled: config.efficiency.enabled,
            interval_seconds: config.efficiency.interval_seconds,
        },
    );
    p::AssistantConfig::create(
        b,
        &p::AssistantConfigArgs {
            activities: Some(activities),
            attack_skills: Some(attack_skills),
            support_skills: Some(support_skills),
            medicine: Some(medicine),
            meditation: Some(meditation),
            escape: Some(escape),
            auto_mount: config.auto_mount,
            chat: Some(chat),
            auto_team: config.auto_team,
            auto_repair: config.auto_repair,
            auto_identify: config.auto_identify,
            auto_open_package: config.auto_open_package,
            efficiency: Some(efficiency),
            show_life: config.show_life,
            auto_capture: config.auto_capture,
        },
    )
}

pub fn encode_assistant_config(
    client_request_id: u64,
    run_id: u64,
    expected_runtime_revision: u64,
    expected_config_revision: u64,
    config_version: u32,
    config_state: &AssistantConfigState,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let config = build_assistant_config(&mut b, config_state);
    let message = p::C2sAssistantUpdateConfig::create(
        &mut b,
        &p::C2sAssistantUpdateConfigArgs {
            client_request_id,
            run_id,
            expected_runtime_revision,
            expected_config_revision,
            config_version,
            config: Some(config),
        },
    );
    finish_c2s(
        b,
        p::AnyC2s::C2sAssistantUpdateConfig,
        message.as_union_value(),
    )
}

pub fn encode_assistant_snapshot_request(client_request_id: u64) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let message = p::C2sAssistantSnapshotRequest::create(
        &mut b,
        &p::C2sAssistantSnapshotRequestArgs { client_request_id },
    );
    finish_c2s(
        b,
        p::AnyC2s::C2sAssistantSnapshotRequest,
        message.as_union_value(),
    )
}

pub fn encode_assistant_start(
    client_request_id: u64,
    expected_runtime_revision: u64,
    expected_config_revision: u64,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let message = p::C2sAssistantStart::create(
        &mut b,
        &p::C2sAssistantStartArgs {
            client_request_id,
            expected_runtime_revision,
            expected_config_revision,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sAssistantStart, message.as_union_value())
}

pub fn encode_assistant_stop(
    client_request_id: u64,
    run_id: u64,
    expected_runtime_revision: u64,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let message = p::C2sAssistantStop::create(
        &mut b,
        &p::C2sAssistantStopArgs {
            client_request_id,
            run_id,
            expected_runtime_revision,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sAssistantStop, message.as_union_value())
}

pub fn encode_assistant_exchange(command: xlqy_core::assistant::basic::ExchangeCommand) -> Vec<u8> {
    use xlqy_core::assistant::basic::{ExchangeCommand, ExchangeKind};
    let (kind, running) = match command {
        ExchangeCommand::Start(kind) => (kind, true),
        ExchangeCommand::Stop => (ExchangeKind::ImmortalDew, false),
    };
    let kind = match kind {
        ExchangeKind::ImmortalDew => p::AssistantExchangeKind::ImmortalDew,
        ExchangeKind::DemonSoul => p::AssistantExchangeKind::DemonSoul,
        ExchangeKind::TrialStone => p::AssistantExchangeKind::TrialStone,
    };
    let mut b = FlatBufferBuilder::new();
    let message =
        p::C2sAssistantExchange::create(&mut b, &p::C2sAssistantExchangeArgs { kind, running });
    finish_c2s(b, p::AnyC2s::C2sAssistantExchange, message.as_union_value())
}

pub fn encode_trade_action(intent: xlqy_core::TradeIntent) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let empty_target = b.create_string("");
    let empty_partner = b.create_string("");
    let (command, bag_slot, offer_slot, gold) = match intent {
        xlqy_core::TradeIntent::Lock => (p::TradeCommand::Lock, 0, 0, 0),
        xlqy_core::TradeIntent::Unlock => (p::TradeCommand::Unlock, 0, 0, 0),
        xlqy_core::TradeIntent::Confirm => (p::TradeCommand::Confirm, 0, 0, 0),
        xlqy_core::TradeIntent::Cancel => (p::TradeCommand::Cancel, 0, 0, 0),
        xlqy_core::TradeIntent::AddItem {
            bag_slot,
            offer_slot,
        } => (p::TradeCommand::AddItem, bag_slot, offer_slot, 0),
        xlqy_core::TradeIntent::RemoveItem { offer_slot } => {
            (p::TradeCommand::RemoveItem, 0, offer_slot, 0)
        }
        xlqy_core::TradeIntent::SetGold { gold } => (p::TradeCommand::SetGold, 0, 0, gold),
    };
    let message = p::C2sTradeCommand::create(
        &mut b,
        &p::C2sTradeCommandArgs {
            command,
            target_id: Some(empty_target),
            partner_name: Some(empty_partner),
            bag_slot,
            offer_slot,
            gold,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sTradeCommand, message.as_union_value())
}

fn encode_trade_command(command: p::TradeCommand, target_id: &str, partner_name: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let target_id = b.create_string(target_id);
    let partner_name = b.create_string(partner_name);
    let message = p::C2sTradeCommand::create(
        &mut b,
        &p::C2sTradeCommandArgs {
            command,
            target_id: Some(target_id),
            partner_name: Some(partner_name),
            bag_slot: 0,
            offer_slot: 0,
            gold: 0,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sTradeCommand, message.as_union_value())
}

pub fn encode_trade_request(target_id: &str) -> Vec<u8> {
    encode_trade_command(p::TradeCommand::Request, target_id, "")
}

pub fn encode_trade_invitation_decision(partner_name: &str, accept: bool) -> Vec<u8> {
    encode_trade_command(
        if accept {
            p::TradeCommand::Accept
        } else {
            p::TradeCommand::Decline
        },
        "",
        partner_name,
    )
}

pub fn encode_team_command(command: &xlqy_app::TeamCommand) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    match command {
        xlqy_app::TeamCommand::Invite { target } => {
            let target = b.create_string(target);
            let message = p::C2sTeamInvite::create(
                &mut b,
                &p::C2sTeamInviteArgs {
                    target: Some(target),
                },
            );
            finish_c2s(b, p::AnyC2s::C2sTeamInvite, message.as_union_value())
        }
        xlqy_app::TeamCommand::Accept { leader } => {
            let leader = b.create_string(leader);
            let message = p::C2sTeamAccept::create(
                &mut b,
                &p::C2sTeamAcceptArgs {
                    leader: Some(leader),
                },
            );
            finish_c2s(b, p::AnyC2s::C2sTeamAccept, message.as_union_value())
        }
        xlqy_app::TeamCommand::Leave => {
            let message = p::C2sTeamLeave::create(&mut b, &p::C2sTeamLeaveArgs {});
            finish_c2s(b, p::AnyC2s::C2sTeamLeave, message.as_union_value())
        }
        xlqy_app::TeamCommand::Kick { target } => {
            let target = b.create_string(target);
            let message = p::C2sTeamKick::create(
                &mut b,
                &p::C2sTeamKickArgs {
                    target: Some(target),
                },
            );
            finish_c2s(b, p::AnyC2s::C2sTeamKick, message.as_union_value())
        }
        xlqy_app::TeamCommand::Create
        | xlqy_app::TeamCommand::Reject { .. }
        | xlqy_app::TeamCommand::Apply { .. }
        | xlqy_app::TeamCommand::AcceptApplication { .. }
        | xlqy_app::TeamCommand::RejectApplication { .. }
        | xlqy_app::TeamCommand::TransferLeader { .. }
        | xlqy_app::TeamCommand::SetExpMode { .. }
        | xlqy_app::TeamCommand::SetItemMode { .. }
        | xlqy_app::TeamCommand::InspectAttributes { .. }
        | xlqy_app::TeamCommand::InspectCoordinates { .. }
        | xlqy_app::TeamCommand::InspectEquipment { .. } => {
            let (kind, target, mode) = match command {
                xlqy_app::TeamCommand::Create => (p::TeamControlKind::Create, "", 0),
                xlqy_app::TeamCommand::Reject { leader } => {
                    (p::TeamControlKind::RejectInvite, leader.as_str(), 0)
                }
                xlqy_app::TeamCommand::Apply { leader } => {
                    (p::TeamControlKind::Apply, leader.as_str(), 0)
                }
                xlqy_app::TeamCommand::AcceptApplication { applicant } => {
                    (p::TeamControlKind::AcceptApplication, applicant.as_str(), 0)
                }
                xlqy_app::TeamCommand::RejectApplication { applicant } => {
                    (p::TeamControlKind::RejectApplication, applicant.as_str(), 0)
                }
                xlqy_app::TeamCommand::TransferLeader { target } => {
                    (p::TeamControlKind::TransferLeader, target.as_str(), 0)
                }
                xlqy_app::TeamCommand::SetExpMode { mode } => {
                    (p::TeamControlKind::SetExpMode, "", *mode)
                }
                xlqy_app::TeamCommand::SetItemMode { mode } => {
                    (p::TeamControlKind::SetItemMode, "", *mode)
                }
                xlqy_app::TeamCommand::InspectAttributes { target } => {
                    (p::TeamControlKind::InspectAttributes, target.as_str(), 0)
                }
                xlqy_app::TeamCommand::InspectCoordinates { target } => {
                    (p::TeamControlKind::InspectCoordinates, target.as_str(), 0)
                }
                xlqy_app::TeamCommand::InspectEquipment { target } => {
                    (p::TeamControlKind::InspectEquipment, target.as_str(), 0)
                }
                _ => unreachable!(),
            };
            let target = b.create_string(target);
            let message = p::C2sTeamControl::create(
                &mut b,
                &p::C2sTeamControlArgs {
                    kind,
                    target: Some(target),
                    mode,
                },
            );
            finish_c2s(b, p::AnyC2s::C2sTeamControl, message.as_union_value())
        }
    }
}

pub fn encode_friend_add(name: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let name = b.create_string(name);
    let message = p::C2sFriendAdd::create(&mut b, &p::C2sFriendAddArgs { name: Some(name) });
    finish_c2s(b, p::AnyC2s::C2sFriendAdd, message.as_union_value())
}

pub fn encode_friend_remove(name: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let name = b.create_string(name);
    let message = p::C2sFriendRemove::create(&mut b, &p::C2sFriendRemoveArgs { name: Some(name) });
    finish_c2s(b, p::AnyC2s::C2sFriendRemove, message.as_union_value())
}

pub fn encode_friend_inspect(name: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let name = b.create_string(name);
    let message =
        p::C2sFriendInspect::create(&mut b, &p::C2sFriendInspectArgs { name: Some(name) });
    finish_c2s(b, p::AnyC2s::C2sFriendInspect, message.as_union_value())
}

pub fn encode_friend_decision(requester: &str, accept: bool) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let requester = b.create_string(requester);
    let message = p::C2sFriendDecision::create(
        &mut b,
        &p::C2sFriendDecisionArgs {
            requester: Some(requester),
            accept,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sFriendDecision, message.as_union_value())
}

pub fn encode_friend_relation_set(
    name: &str,
    kind: xlqy_app::FriendRelationKind,
    present: bool,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let name = b.create_string(name);
    let message = p::C2sFriendRelationSet::create(
        &mut b,
        &p::C2sFriendRelationSetArgs {
            name: Some(name),
            kind: match kind {
                xlqy_app::FriendRelationKind::Enemy => p::FriendRelationKind::Enemy,
                xlqy_app::FriendRelationKind::Blocked => p::FriendRelationKind::Blocked,
            },
            present,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sFriendRelationSet, message.as_union_value())
}

pub fn encode_task_command(
    task_id: &str,
    kind: xlqy_app::TaskCommandKind,
    expected_revision: u64,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let task_id = b.create_string(task_id);
    let message = p::C2sTaskCommand::create(
        &mut b,
        &p::C2sTaskCommandArgs {
            task_id: Some(task_id),
            kind: match kind {
                xlqy_app::TaskCommandKind::Reset => p::TaskCommandKind::Reset,
                xlqy_app::TaskCommandKind::Hint => p::TaskCommandKind::Hint,
            },
            expected_revision,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sTaskCommand, message.as_union_value())
}

pub fn encode_talk_to_npc(npc_id: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let npc_id = b.create_string(npc_id);
    let message = p::C2sTalkToNpc::create(
        &mut b,
        &p::C2sTalkToNpcArgs {
            npc_id: Some(npc_id),
        },
    );
    finish_c2s(b, p::AnyC2s::C2sTalkToNpc, message.as_union_value())
}

pub fn encode_resource_action(npc_id: &str, interaction: xlqy_app::ResourceInteraction) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let npc_id = b.create_string(npc_id);
    let interaction = match interaction {
        xlqy_app::ResourceInteraction::Item => p::EntityInteraction::Item,
        xlqy_app::ResourceInteraction::Dig => p::EntityInteraction::Dig,
        xlqy_app::ResourceInteraction::Gather => p::EntityInteraction::Gather,
    };
    let message = p::C2sResourceAction::create(
        &mut b,
        &p::C2sResourceActionArgs {
            npc_id: Some(npc_id),
            interaction,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sResourceAction, message.as_union_value())
}

fn fbs_dialogue_response_kind(kind: xlqy_app::DialogueResponseKind) -> p::DialogueResponseKind {
    match kind {
        xlqy_app::DialogueResponseKind::Continue => p::DialogueResponseKind::Continue,
        xlqy_app::DialogueResponseKind::Choose => p::DialogueResponseKind::Choose,
        xlqy_app::DialogueResponseKind::Close => p::DialogueResponseKind::Close,
        xlqy_app::DialogueResponseKind::SubmitInput => p::DialogueResponseKind::SubmitInput,
        xlqy_app::DialogueResponseKind::Cancel => p::DialogueResponseKind::Cancel,
    }
}

pub fn encode_dialogue_response(
    interaction_id: &str,
    node_id: &str,
    kind: xlqy_app::DialogueResponseKind,
    choice_id: &str,
    input_value: &str,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let interaction_id = b.create_string(interaction_id);
    let node_id = b.create_string(node_id);
    let choice_id = b.create_string(choice_id);
    let input_value = b.create_string(input_value);
    let message = p::C2sDialogueResponse::create(
        &mut b,
        &p::C2sDialogueResponseArgs {
            interaction_id: Some(interaction_id),
            node_id: Some(node_id),
            kind: fbs_dialogue_response_kind(kind),
            choice_id: Some(choice_id),
            input_value: Some(input_value),
        },
    );
    finish_c2s(b, p::AnyC2s::C2sDialogueResponse, message.as_union_value())
}

pub fn encode_screen_fade_complete(interaction_id: &str, fade_id: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let interaction_id = b.create_string(interaction_id);
    let fade_id = b.create_string(fade_id);
    let message = p::C2sScreenFadeComplete::create(
        &mut b,
        &p::C2sScreenFadeCompleteArgs {
            interaction_id: Some(interaction_id),
            fade_id: Some(fade_id),
        },
    );
    finish_c2s(
        b,
        p::AnyC2s::C2sScreenFadeComplete,
        message.as_union_value(),
    )
}

fn fbs_guild_decision(decision: xlqy_app::GuildDecision) -> p::GuildDecision {
    match decision {
        xlqy_app::GuildDecision::Reject => p::GuildDecision::Reject,
        xlqy_app::GuildDecision::Accept => p::GuildDecision::Accept,
    }
}

macro_rules! encode_guild_string_command {
    ($name:ident, $table:ident, $args:ident, $kind:ident, $field:ident) => {
        pub fn $name(client_request_id: u64, expected_revision: u64, value: &str) -> Vec<u8> {
            let mut b = FlatBufferBuilder::new();
            let value = b.create_string(value);
            let message = p::$table::create(
                &mut b,
                &p::$args {
                    client_request_id,
                    expected_revision,
                    $field: Some(value),
                },
            );
            finish_c2s(b, p::AnyC2s::$kind, message.as_union_value())
        }
    };
}

pub fn encode_guild_inspect(client_request_id: u64, target: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let target = b.create_string(target);
    let message = p::C2sGuildInspect::create(
        &mut b,
        &p::C2sGuildInspectArgs {
            client_request_id,
            target: Some(target),
        },
    );
    finish_c2s(b, p::AnyC2s::C2sGuildInspect, message.as_union_value())
}

encode_guild_string_command!(
    encode_guild_create,
    C2sGuildCreate,
    C2sGuildCreateArgs,
    C2sGuildCreate,
    name
);
encode_guild_string_command!(
    encode_guild_apply,
    C2sGuildApply,
    C2sGuildApplyArgs,
    C2sGuildApply,
    officer
);
encode_guild_string_command!(
    encode_guild_invite,
    C2sGuildInvite,
    C2sGuildInviteArgs,
    C2sGuildInvite,
    target
);
encode_guild_string_command!(
    encode_guild_publish_notice,
    C2sGuildPublishNotice,
    C2sGuildPublishNoticeArgs,
    C2sGuildPublishNotice,
    text
);

pub fn encode_guild_application_decision(
    client_request_id: u64,
    expected_revision: u64,
    applicant: &str,
    decision: xlqy_app::GuildDecision,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let applicant = b.create_string(applicant);
    let message = p::C2sGuildApplicationDecision::create(
        &mut b,
        &p::C2sGuildApplicationDecisionArgs {
            client_request_id,
            expected_revision,
            applicant: Some(applicant),
            decision: fbs_guild_decision(decision),
        },
    );
    finish_c2s(
        b,
        p::AnyC2s::C2sGuildApplicationDecision,
        message.as_union_value(),
    )
}

pub fn encode_guild_invitation_decision(
    client_request_id: u64,
    expected_revision: u64,
    guild_name: &str,
    decision: xlqy_app::GuildDecision,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let guild_name = b.create_string(guild_name);
    let message = p::C2sGuildInvitationDecision::create(
        &mut b,
        &p::C2sGuildInvitationDecisionArgs {
            client_request_id,
            expected_revision,
            guild_name: Some(guild_name),
            decision: fbs_guild_decision(decision),
        },
    );
    finish_c2s(
        b,
        p::AnyC2s::C2sGuildInvitationDecision,
        message.as_union_value(),
    )
}

pub fn encode_guild_delete_notice(
    client_request_id: u64,
    expected_revision: u64,
    notice_id: u64,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let message = p::C2sGuildDeleteNotice::create(
        &mut b,
        &p::C2sGuildDeleteNoticeArgs {
            client_request_id,
            expected_revision,
            notice_id,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sGuildDeleteNotice, message.as_union_value())
}

macro_rules! encode_guild_two_string_command {
    ($name:ident, $table:ident, $args:ident, $kind:ident, $first:ident, $second:ident) => {
        pub fn $name(
            client_request_id: u64,
            expected_revision: u64,
            first: &str,
            second: &str,
        ) -> Vec<u8> {
            let mut b = FlatBufferBuilder::new();
            let first = b.create_string(first);
            let second = b.create_string(second);
            let message = p::$table::create(
                &mut b,
                &p::$args {
                    client_request_id,
                    expected_revision,
                    $first: Some(first),
                    $second: Some(second),
                },
            );
            finish_c2s(b, p::AnyC2s::$kind, message.as_union_value())
        }
    };
}

encode_guild_two_string_command!(
    encode_guild_assign_rank,
    C2sGuildAssignRank,
    C2sGuildAssignRankArgs,
    C2sGuildAssignRank,
    target,
    rank
);
encode_guild_two_string_command!(
    encode_guild_assign_title,
    C2sGuildAssignTitle,
    C2sGuildAssignTitleArgs,
    C2sGuildAssignTitle,
    target,
    title
);
encode_guild_two_string_command!(
    encode_guild_kick,
    C2sGuildKick,
    C2sGuildKickArgs,
    C2sGuildKick,
    target,
    reason
);
encode_guild_two_string_command!(
    encode_guild_transfer_master,
    C2sGuildTransferMaster,
    C2sGuildTransferMasterArgs,
    C2sGuildTransferMaster,
    target,
    reason
);

encode_guild_string_command!(
    encode_guild_leave,
    C2sGuildLeave,
    C2sGuildLeaveArgs,
    C2sGuildLeave,
    reason
);
encode_guild_string_command!(
    encode_guild_dissolve,
    C2sGuildDissolve,
    C2sGuildDissolveArgs,
    C2sGuildDissolve,
    reason
);

pub fn encode_guild_donate(client_request_id: u64, expected_revision: u64, gold: u64) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let message = p::C2sGuildDonate::create(
        &mut b,
        &p::C2sGuildDonateArgs {
            client_request_id,
            expected_revision,
            gold,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sGuildDonate, message.as_union_value())
}

/// Encode the application layer's typed command. Every accepted command has one
/// FlatBuffers representation; unsupported actions fail before this boundary.
pub fn encode_client_command(command: &ClientCommand) -> Vec<u8> {
    match command {
        ClientCommand::AssistantLearning(d) => crate::assistant_learning::encode(*d),
        ClientCommand::AssistantExchange(command) => encode_assistant_exchange(*command),
        ClientCommand::AssistantStatistics(command) => crate::assistant_statistics::encode(command),
        ClientCommand::SetMount { mounted } => encode_set_mount(*mounted),
        ClientCommand::Sit => encode_sit(),
        ClientCommand::SetPkMode { mode } => encode_set_pk_mode(*mode),
        ClientCommand::Revive { method } => encode_revive(*method),
        ClientCommand::Quit => encode_quit(),
        ClientCommand::TrustManage => encode_trust_manage(),
        ClientCommand::Chat { channel, text, to } => encode_chat(*channel, text, to),
        ClientCommand::AllocateStat { stat, points } => {
            encode_alloc_stat(stat.field(), i32::from(*points))
        }
        ClientCommand::Equip { bag_slot } => encode_equip(*bag_slot),
        ClientCommand::Unequip { equip_slot } => encode_unequip(equip_slot.to_idx() as u8),
        ClientCommand::MoveBagItem { from, to } => encode_move_bag_item(*from, *to),
        ClientCommand::MoveItem {
            from_container,
            from,
            to_container,
            to,
        } => encode_move_item(*from_container, *from, *to_container, *to),
        ClientCommand::TransferStoreGold { amount } => encode_transfer_store_gold(*amount),
        ClientCommand::RequestRanking(category) => crate::ranking::encode(*category),
        ClientCommand::RequestPlayerLog(request) => crate::encode_player_log_request(*request),
        ClientCommand::Afk(request) => crate::encode_afk_request(*request),
        ClientCommand::SetLocale(locale) => crate::i18n_link::encode_set_locale(*locale),
        ClientCommand::Welfare(action) => crate::encode_welfare_request(action),
        ClientCommand::Mailbox(action) => crate::encode_mailbox_request(action),
        ClientCommand::V3(action) => crate::encode_v3_action(action),
        ClientCommand::OpenShop { shop_id, npc_id } => encode_open_shop(shop_id, npc_id, false),
        ClientCommand::OpenCashShopMenu => encode_open_shop("", "", true),
        ClientCommand::BuyItem {
            shop_id,
            npc_id,
            item_name,
            quantity,
        } => encode_buy_item(shop_id, npc_id, item_name, *quantity),
        ClientCommand::SellItem {
            shop_id,
            npc_id,
            bag_slot,
            quantity,
        } => encode_sell_item(shop_id, npc_id, *bag_slot, *quantity),
        ClientCommand::ItemService {
            service,
            container,
            slot,
            all_items,
            shop_id,
            npc_id,
        } => encode_item_service(*service, *container, *slot, *all_items, shop_id, npc_id),
        ClientCommand::Vending {
            command,
            target_id,
            slot,
            unit_price,
            advertisement,
        } => encode_vending_command(*command, target_id, *slot, *unit_price, advertisement),
        ClientCommand::BuyVendingItem {
            seller_id,
            slot,
            quantity,
            expected_unit_price,
        } => encode_buy_vending_item(seller_id, *slot, *quantity, *expected_unit_price),
        ClientCommand::Craft {
            action,
            recipe,
            quantity,
        } => encode_craft(*action, recipe, *quantity),
        ClientCommand::CraftPrompt { action } => encode_craft_prompt(*action),
        ClientCommand::SortBag => encode_sort_bag(),
        ClientCommand::SplitItem {
            from_slot,
            quantity,
            to_slot,
        } => encode_split_item(*from_slot, *quantity, *to_slot),
        ClientCommand::ItemCommand {
            command,
            container,
            slot,
            value,
        } => encode_item_command(*command, *container, *slot, value),
        ClientCommand::DropItem { bag_slot, quantity } => encode_drop_item(*bag_slot, *quantity),
        ClientCommand::UseBagItem { bag_slot } => encode_use_bag_item(*bag_slot),
        ClientCommand::UseQuickItem { quick_slot } => encode_use_quick_item(*quick_slot),
        ClientCommand::SetPortrait { index } => encode_set_portrait(*index),
        ClientCommand::UpgradeSkill { skill_id } => encode_upgrade_skill(skill_id),
        ClientCommand::AssignQuickSkill { skill_id, slot } => {
            encode_assign_quick_skill(skill_id, *slot)
        }
        ClientCommand::ClearQuickSkill { skill_id } => encode_clear_quick_skill(skill_id),
        ClientCommand::Companion(command) => crate::companions::command(command),
        ClientCommand::EquipmentUpgrade(request) => crate::equipment_upgrade::command(request),
        ClientCommand::EquipmentRefine(request) => crate::equipment_refine::command(request),
        ClientCommand::EquipmentInlay(request) => crate::equipment_inlay::command(request),
        ClientCommand::EquipmentRecycle(request) => crate::equipment_recycle::command(request),
        ClientCommand::Attack { target_id } => encode_attack(target_id),
        ClientCommand::ForcedAttack { x, y } => encode_forced_attack(*x, *y),
        ClientCommand::Pickup { drop_id } => encode_pickup(drop_id),
        ClientCommand::ResourceAction {
            npc_id,
            interaction,
        } => encode_resource_action(npc_id, *interaction),
        ClientCommand::UseSkill {
            skill_id,
            target_id,
            target_x,
            target_y,
            client_action_id,
        } => encode_use_skill_with_action_id(
            skill_id,
            target_id,
            *target_x,
            *target_y,
            *client_action_id,
        ),
        ClientCommand::Trade { intent } => encode_trade_action(*intent),
        ClientCommand::TradeRequest { target_id } => encode_trade_request(target_id),
        ClientCommand::TradeInvitationDecision {
            partner_name,
            accept,
        } => encode_trade_invitation_decision(partner_name, *accept),
        ClientCommand::Team(command) => encode_team_command(command),
        ClientCommand::FriendAdd { name } => encode_friend_add(name),
        ClientCommand::FriendRemove { name } => encode_friend_remove(name),
        ClientCommand::FriendInspect { name } => encode_friend_inspect(name),
        ClientCommand::FriendInvitationDecision { requester, accept } => {
            encode_friend_decision(requester, *accept)
        }
        ClientCommand::FriendRelationSet {
            name,
            kind,
            present,
        } => encode_friend_relation_set(name, *kind, *present),
        ClientCommand::TaskCommand {
            task_id,
            kind,
            expected_revision,
        } => encode_task_command(task_id, *kind, *expected_revision),
        ClientCommand::TalkToNpc { npc_id } => encode_talk_to_npc(npc_id),
        ClientCommand::DialogueResponse {
            interaction_id,
            node_id,
            kind,
            choice_id,
            input_value,
        } => encode_dialogue_response(interaction_id, node_id, *kind, choice_id, input_value),
        ClientCommand::GuildInspect {
            client_request_id,
            target,
        } => encode_guild_inspect(*client_request_id, target),
        ClientCommand::GuildCreate {
            client_request_id,
            expected_revision,
            name,
        } => encode_guild_create(*client_request_id, *expected_revision, name),
        ClientCommand::GuildApply {
            client_request_id,
            expected_revision,
            officer,
        } => encode_guild_apply(*client_request_id, *expected_revision, officer),
        ClientCommand::GuildApplicationDecision {
            client_request_id,
            expected_revision,
            applicant,
            decision,
        } => encode_guild_application_decision(
            *client_request_id,
            *expected_revision,
            applicant,
            *decision,
        ),
        ClientCommand::GuildInvite {
            client_request_id,
            expected_revision,
            target,
        } => encode_guild_invite(*client_request_id, *expected_revision, target),
        ClientCommand::GuildInvitationDecision {
            client_request_id,
            expected_revision,
            guild_name,
            decision,
        } => encode_guild_invitation_decision(
            *client_request_id,
            *expected_revision,
            guild_name,
            *decision,
        ),
        ClientCommand::GuildPublishNotice {
            client_request_id,
            expected_revision,
            text,
        } => encode_guild_publish_notice(*client_request_id, *expected_revision, text),
        ClientCommand::GuildDeleteNotice {
            client_request_id,
            expected_revision,
            notice_id,
        } => encode_guild_delete_notice(*client_request_id, *expected_revision, *notice_id),
        ClientCommand::GuildAssignRank {
            client_request_id,
            expected_revision,
            target,
            rank,
        } => encode_guild_assign_rank(*client_request_id, *expected_revision, target, rank),
        ClientCommand::GuildAssignTitle {
            client_request_id,
            expected_revision,
            target,
            title,
        } => encode_guild_assign_title(*client_request_id, *expected_revision, target, title),
        ClientCommand::GuildKick {
            client_request_id,
            expected_revision,
            target,
            reason,
        } => encode_guild_kick(*client_request_id, *expected_revision, target, reason),
        ClientCommand::GuildLeave {
            client_request_id,
            expected_revision,
            reason,
        } => encode_guild_leave(*client_request_id, *expected_revision, reason),
        ClientCommand::GuildTransferMaster {
            client_request_id,
            expected_revision,
            target,
            reason,
        } => encode_guild_transfer_master(*client_request_id, *expected_revision, target, reason),
        ClientCommand::GuildDissolve {
            client_request_id,
            expected_revision,
            reason,
        } => encode_guild_dissolve(*client_request_id, *expected_revision, reason),
        ClientCommand::GuildDonate {
            client_request_id,
            expected_revision,
            gold,
        } => encode_guild_donate(*client_request_id, *expected_revision, *gold),
    }
}

/// Typed adapter for the declarative UI vocabulary. Unsupported and malformed
/// actions are explicit errors; there is no legacy JSON transport.
pub fn encode_ui_action(
    action: &str,
    argument: &str,
    index: u64,
) -> Result<Vec<u8>, UiActionEncodeError> {
    let command = ClientCommand::try_from(xlqy_core::ServerAction::Act {
        verb: action.into(),
        arg: argument.into(),
        idx: index,
    })?;
    Ok(encode_client_command(&command))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveCommandKind {
    Start,
    Checkpoint,
    Stop,
    Cancel,
    TeleportRequest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveInputKind {
    Unknown,
    ClickToMove,
    Keyboard,
    AutoPath,
    Scripted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveAckKind {
    Ack,
    Stale,
    Correction,
    Resync,
    Rejected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveRejectReason {
    None,
    StaleSequence,
    InvalidMap,
    Blocked,
    SpeedLimit,
    TooFarFromConfirmed,
    SessionNotReady,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityMoveKind {
    Start,
    Checkpoint,
    Stop,
    Teleport,
    Despawn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MovePoint {
    pub x: u16,
    pub y: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveCommand {
    pub client_move_seq: u32,
    pub client_time_ms: u64,
    pub map_id: String,
    pub kind: MoveCommandKind,
    pub input: MoveInputKind,
    pub from: MovePoint,
    pub to: MovePoint,
    pub speed: u16,
    pub direction: u8,
    pub mounted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveAck {
    pub acked_client_move_seq: u32,
    pub server_move_seq: u32,
    pub server_time_ms: u64,
    pub map_id: String,
    pub kind: MoveAckKind,
    pub reason: MoveRejectReason,
    pub position: MovePoint,
    pub direction: u8,
    pub speed: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntityMovement {
    pub entity_id: String,
    pub map_id: String,
    pub server_move_seq: u32,
    pub server_time_ms: u64,
    pub kind: EntityMoveKind,
    pub from: MovePoint,
    pub to: MovePoint,
    pub speed: u16,
    pub direction: u8,
    pub mounted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantServerState {
    pub run_id: u64,
    pub runtime_revision: u64,
    pub config_revision: u64,
    pub started_at_server_ms: Option<u64>,
    pub phase: u8,
    pub run_checkbox_checked: bool,
    pub reason: u8,
    pub target_entity_id: String,
    pub current_skill_id: String,
    pub config_version: u32,
    pub validated_config: Option<AssistantConfigState>,
    pub statistics: Option<AssistantStatisticsState>,
}

/// `Default` lives in `assistant_config_default` (show_life defaults ON).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantConfigState {
    pub activities: Vec<AssistantActivityConfigState>,
    pub attack_skills: Vec<AssistantSkillSlotState>,
    pub support_skills: Vec<AssistantSkillSlotState>,
    pub medicine: xlqy_core::assistant::medicine::Config,
    pub meditation: xlqy_core::assistant::meditation::Config,
    pub escape: xlqy_core::assistant::escape::Config,
    pub auto_mount: bool,
    pub chat: xlqy_core::assistant::chat::Config,
    pub auto_team: bool,
    pub auto_repair: bool,
    pub auto_identify: bool,
    pub auto_open_package: bool,
    pub efficiency: xlqy_core::assistant::protection::EfficiencyConfig,
    /// Original CheckBox15 / `[基本设置]生命显示` (schema v12).
    pub show_life: bool,
    /// Remake-only 自动捕捉 (schema v13; no original control).
    pub auto_capture: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AssistantActivityConfigState {
    pub kind: u8,
    pub enabled: bool,
    pub filter: AssistantTargetFilterState,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AssistantTargetFilterState {
    pub name_filter_enabled: Option<bool>,
    pub include_template_ids: Vec<String>,
    pub exclude_template_ids: Vec<String>,
    pub include_exact_names: Vec<String>,
    pub exclude_exact_names: Vec<String>,
    pub excluded_monster_grades: Vec<u8>,
    pub boss_policy: u8,
    pub preferences: Vec<AssistantTargetPreferenceState>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AssistantTargetPreferenceState {
    pub template_id: String,
    pub exact_name: String,
    pub monster_grade: u8,
    pub boss_kind: u8,
    pub priority: u16,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AssistantSkillSlotState {
    pub disabled: bool,
    pub quick_slot: Option<u8>,
    pub skill_id: String,
    pub min_interval_ms: u32,
    pub condition: AssistantSkillConditionState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantSkillConditionState {
    pub min_nearby_targets: u16,
    pub target_life_below_percent: u8,
    pub actor_life_above_percent: u8,
    pub actor_mana_above_percent: u8,
    pub actor_thew_above_percent: u8,
    pub boss_only: bool,
    pub require_buff_absent: String,
}

impl Default for AssistantSkillConditionState {
    fn default() -> Self {
        Self {
            min_nearby_targets: 1,
            target_life_below_percent: 100,
            actor_life_above_percent: 0,
            actor_mana_above_percent: 0,
            actor_thew_above_percent: 0,
            boss_only: false,
            require_buff_absent: String::new(),
        }
    }
}

pub type AssistantStatisticsState = xlqy_core::assistant::statistics::Snapshot;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssistantControlResult {
    pub client_request_id: u64,
    pub run_id: u64,
    pub runtime_revision: u64,
    pub config_revision: u64,
    pub kind: u8,
    pub reason: String,
}

fn assistant_strings(
    values: Option<flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<&str>>>,
) -> Vec<String> {
    values
        .map(|values| values.iter().map(str::to_owned).collect())
        .unwrap_or_default()
}

pub(crate) fn assistant_config(config: p::AssistantConfig<'_>) -> AssistantConfigState {
    let activities = config
        .activities()
        .map(|activities| {
            activities
                .iter()
                .map(|activity| {
                    let filter = activity.filter();
                    AssistantActivityConfigState {
                        kind: activity.kind().0,
                        enabled: activity.enabled(),
                        filter: filter
                            .map(|filter| AssistantTargetFilterState {
                                name_filter_enabled: filter.name_filter_enabled(),
                                include_template_ids: assistant_strings(
                                    filter.include_template_ids(),
                                ),
                                exclude_template_ids: assistant_strings(
                                    filter.exclude_template_ids(),
                                ),
                                include_exact_names: assistant_strings(
                                    filter.include_exact_names(),
                                ),
                                exclude_exact_names: assistant_strings(
                                    filter.exclude_exact_names(),
                                ),
                                excluded_monster_grades: filter
                                    .excluded_monster_grades()
                                    .map(|values| values.iter().map(|value| value.0).collect())
                                    .unwrap_or_default(),
                                boss_policy: filter.boss_policy().0,
                                preferences: filter
                                    .preferences()
                                    .map(|preferences| {
                                        preferences
                                            .iter()
                                            .map(|preference| AssistantTargetPreferenceState {
                                                template_id: s(preference.template_id()),
                                                exact_name: s(preference.exact_name()),
                                                monster_grade: preference.monster_grade().0,
                                                boss_kind: preference.boss_kind().0,
                                                priority: preference.priority(),
                                            })
                                            .collect()
                                    })
                                    .unwrap_or_default(),
                            })
                            .unwrap_or_default(),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let decode_slots = |slots: Option<
        flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<p::AssistantSkillSlot<'_>>>,
    >| {
        slots
            .map(|slots| {
                slots
                    .iter()
                    .map(|slot| {
                        let condition = slot.condition();
                        AssistantSkillSlotState {
                            disabled: slot.disabled(),
                            quick_slot: (slot.quick_slot() != 255).then_some(slot.quick_slot()),
                            skill_id: s(slot.skill_id()),
                            min_interval_ms: slot.min_interval_ms(),
                            condition: condition
                                .map(|condition| AssistantSkillConditionState {
                                    min_nearby_targets: condition.min_nearby_targets(),
                                    target_life_below_percent: condition
                                        .target_life_below_percent(),
                                    actor_life_above_percent: condition.actor_life_above_percent(),
                                    actor_mana_above_percent: condition.actor_mana_above_percent(),
                                    actor_thew_above_percent: condition.actor_thew_above_percent(),
                                    boss_only: condition.boss_only(),
                                    require_buff_absent: s(condition.require_buff_absent()),
                                })
                                .unwrap_or_default(),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let efficiency = config
        .efficiency()
        .map(
            |efficiency| xlqy_core::assistant::protection::EfficiencyConfig {
                enabled: efficiency.enabled(),
                interval_seconds: efficiency.interval_seconds(),
            },
        )
        .unwrap_or_default();
    AssistantConfigState {
        activities,
        attack_skills: decode_slots(config.attack_skills()),
        support_skills: decode_slots(config.support_skills()),
        medicine: crate::assistant_medicine::decode(config.medicine()),
        meditation: crate::assistant_meditation::decode(config.meditation()),
        escape: crate::assistant_escape::decode(config.escape()),
        auto_mount: config.auto_mount(),
        chat: crate::assistant_chat::decode(config.chat()),
        auto_team: config.auto_team(),
        auto_repair: config.auto_repair(),
        auto_identify: config.auto_identify(),
        auto_open_package: config.auto_open_package(),
        efficiency,
        show_life: config.show_life(),
        auto_capture: config.auto_capture(),
    }
}

fn motion_plan_source(source: p::MotionPlanSource) -> xlqy_core::MotionPlanSource {
    match source {
        p::MotionPlanSource::Assistant => xlqy_core::MotionPlanSource::Assistant,
        p::MotionPlanSource::Scripted => xlqy_core::MotionPlanSource::Scripted,
        _ => xlqy_core::MotionPlanSource::Manual,
    }
}

fn motion_stop_reason(reason: p::MotionStopReason) -> xlqy_core::MotionStopReason {
    match reason {
        p::MotionStopReason::Arrived => xlqy_core::MotionStopReason::Arrived,
        p::MotionStopReason::ManualOverride => xlqy_core::MotionStopReason::ManualOverride,
        p::MotionStopReason::Replanned => xlqy_core::MotionStopReason::Replanned,
        p::MotionStopReason::Blocked => xlqy_core::MotionStopReason::Blocked,
        p::MotionStopReason::ActorStateChanged => xlqy_core::MotionStopReason::ActorStateChanged,
        p::MotionStopReason::MapChanged => xlqy_core::MotionStopReason::MapChanged,
        _ => xlqy_core::MotionStopReason::ActorStateChanged,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionOutcome {
    pub kind: u8,
    pub result: u8,
    pub actor_id: String,
    pub target_id: String,
    pub ability: String,
    pub item_name: String,
    pub quantity: u32,
    pub skill_id: String,
    pub client_action_id: u64,
    pub target_x: u16,
    pub target_y: u16,
    pub direction: u8,
    pub target_life: i32,
    pub target_life_max: i32,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenFade {
    pub interaction_id: String,
    pub fade_id: String,
    pub sequence: String,
    pub from_level: u8,
    pub target_level: u8,
    pub step_ms: u16,
    pub first_step_immediate: bool,
    pub requires_completion: bool,
}

fn fbs_move_command_kind(kind: MoveCommandKind) -> p::MoveCommandKind {
    match kind {
        MoveCommandKind::Start => p::MoveCommandKind::Start,
        MoveCommandKind::Checkpoint => p::MoveCommandKind::Checkpoint,
        MoveCommandKind::Stop => p::MoveCommandKind::Stop,
        MoveCommandKind::Cancel => p::MoveCommandKind::Cancel,
        MoveCommandKind::TeleportRequest => p::MoveCommandKind::TeleportRequest,
    }
}

fn fbs_move_input_kind(kind: MoveInputKind) -> p::MoveInputKind {
    match kind {
        MoveInputKind::Unknown => p::MoveInputKind::Unknown,
        MoveInputKind::ClickToMove => p::MoveInputKind::ClickToMove,
        MoveInputKind::Keyboard => p::MoveInputKind::Keyboard,
        MoveInputKind::AutoPath => p::MoveInputKind::AutoPath,
        MoveInputKind::Scripted => p::MoveInputKind::Scripted,
    }
}

fn move_ack_kind(kind: p::MoveAckKind) -> MoveAckKind {
    match kind {
        p::MoveAckKind::Ack => MoveAckKind::Ack,
        p::MoveAckKind::Stale => MoveAckKind::Stale,
        p::MoveAckKind::Correction => MoveAckKind::Correction,
        p::MoveAckKind::Resync => MoveAckKind::Resync,
        p::MoveAckKind::Rejected => MoveAckKind::Rejected,
        _ => MoveAckKind::Rejected,
    }
}

fn move_reject_reason(reason: p::MoveRejectReason) -> MoveRejectReason {
    match reason {
        p::MoveRejectReason::None => MoveRejectReason::None,
        p::MoveRejectReason::StaleSequence => MoveRejectReason::StaleSequence,
        p::MoveRejectReason::InvalidMap => MoveRejectReason::InvalidMap,
        p::MoveRejectReason::Blocked => MoveRejectReason::Blocked,
        p::MoveRejectReason::SpeedLimit => MoveRejectReason::SpeedLimit,
        p::MoveRejectReason::TooFarFromConfirmed => MoveRejectReason::TooFarFromConfirmed,
        p::MoveRejectReason::SessionNotReady => MoveRejectReason::SessionNotReady,
        _ => MoveRejectReason::SessionNotReady,
    }
}

fn entity_move_kind(kind: p::EntityMoveKind) -> EntityMoveKind {
    match kind {
        p::EntityMoveKind::Start => EntityMoveKind::Start,
        p::EntityMoveKind::Checkpoint => EntityMoveKind::Checkpoint,
        p::EntityMoveKind::Stop => EntityMoveKind::Stop,
        p::EntityMoveKind::Teleport => EntityMoveKind::Teleport,
        p::EntityMoveKind::Despawn => EntityMoveKind::Despawn,
        _ => EntityMoveKind::Checkpoint,
    }
}

fn move_point(point: Option<p::MovePoint<'_>>) -> MovePoint {
    point
        .map(|point| MovePoint {
            x: point.x(),
            y: point.y(),
        })
        .unwrap_or(MovePoint { x: 0, y: 0 })
}

/// C2s Movement Protocol v2 command. This is the owning-player prediction input
/// stream; legacy `Run`/`Stand` should disappear from the Bevy path.
pub fn encode_move_command(command: &MoveCommand) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let map_id = b.create_string(&command.map_id);
    let from = p::MovePoint::create(
        &mut b,
        &p::MovePointArgs {
            x: command.from.x,
            y: command.from.y,
        },
    );
    let to = p::MovePoint::create(
        &mut b,
        &p::MovePointArgs {
            x: command.to.x,
            y: command.to.y,
        },
    );
    let m = p::C2sMoveCommand::create(
        &mut b,
        &p::C2sMoveCommandArgs {
            client_move_seq: command.client_move_seq,
            client_time_ms: command.client_time_ms,
            map_id: Some(map_id),
            kind: fbs_move_command_kind(command.kind),
            input: fbs_move_input_kind(command.input),
            from: Some(from),
            to: Some(to),
            speed: command.speed,
            direction: command.direction % 8,
            mounted: command.mounted,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sMoveCommand, m.as_union_value())
}

/// What an inbound s2c frame carried — enough for the client's handshake + render.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct TaskSnapshotProjection {
    pub quests: Vec<Quest>,
    pub variables: std::collections::BTreeMap<String, i32>,
    pub completion_counts: std::collections::BTreeMap<String, u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LobbyCharacter {
    pub name: String,
    pub level: u8,
    /// Original creation-screen value: 0=武士, 1=法师, 2=道士.
    pub profession: u16,
    /// Original creation-screen value: 0=男, 1=女.
    pub gender: u16,
    pub map: String,
    pub portrait: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResourceErrorKind {
    InvalidRequest,
    Unauthorized,
    MapUnavailable,
    NoPath,
    ResponseTooLarge,
    RateLimited,
}

fn resource_error_kind(value: p::ResourceErrorKind) -> Option<ResourceErrorKind> {
    match value {
        p::ResourceErrorKind::InvalidRequest => Some(ResourceErrorKind::InvalidRequest),
        p::ResourceErrorKind::Unauthorized => Some(ResourceErrorKind::Unauthorized),
        p::ResourceErrorKind::MapUnavailable => Some(ResourceErrorKind::MapUnavailable),
        p::ResourceErrorKind::NoPath => Some(ResourceErrorKind::NoPath),
        p::ResourceErrorKind::ResponseTooLarge => Some(ResourceErrorKind::ResponseTooLarge),
        p::ResourceErrorKind::RateLimited => Some(ResourceErrorKind::RateLimited),
        _ => None,
    }
}

pub enum S2cKind {
    LoginOk(Vec<LobbyCharacter>),
    LoginFail(String),
    /// `S2cKick`: the server closes this session (e.g. a newer login of the
    /// same account took over). The client must not reconnect automatically.
    Kick(String),
    CreateCharResult {
        ok: bool,
        reason: String,
        character: Option<LobbyCharacter>,
    },
    SelectCharFail(String),
    /// `S2cDeleteCharResult`: the outcome of 删除角色 for `name`.
    DeleteCharResult {
        ok: bool,
        reason: String,
        name: String,
    },
    Catalogue(
        Vec<ItemDef>,
        Vec<SkillDef>,
        std::collections::HashMap<String, Sprite>,
        Vec<QueryRow>,
        Vec<CraftRecipeDef>,
    ),
    World(Box<WorldSnapshot>),
    EnterMap {
        map_id: String,
        x: u16,
        y: u16,
        direction: Option<u8>,
        entities: Vec<Entity>,
        /// Map-exit markers of the new map (empty from legacy servers).
        portals: Vec<Portal>,
        /// Source `KsMap::m_PkMode` of the new map.
        pk_mode: u8,
    },
    /// `NM_MAP_PK_MODE`: a script or GM changed a map's PK mode.
    MapPkMode { map_id: String, pk_mode: u8 },
    Heartbeat {
        server_time_ms: u64,
        sequence: u32,
        session_revision: u64,
    },
    /// `S2cPong` echo of a `C2sPing` nonce (latency probe).
    Pong { nonce: u32 },
    /// `S2cMapPresentation`, decoded by `crate::map_presentation`.
    MapPresentation {
        event_id: String,
        map_id: String,
        kind: xlqy_core::MapPresentationKind,
        definition_id: String,
    },
    LevelUp { level: u8, base_pts: i32 },
    StateUpdate {
        life: i32,
        life_max: i32,
        mana: i32,
        mana_max: i32,
        thew: i32,
        thew_max: i32,
        dander: i32,
        dander_max: i32,
        level: u8,
        exp: i64,
        speed: u8,
        mounted: bool,
        dead: bool,
        item_locked: bool,
        asc_class: AscensionClass,
        /// Source Task/仙魔 (`m_Action`) 0/1/2.
        asc_path: u8,
        profession: String,
        on_sale: bool,
        sale_ad: String,
        status_effects: Vec<StatusEffect>,
        /// Source `NM_SPC_STATEEFFECT` 变速/定身/眩晕 seconds.
        control: xlqy_core::ControlTimers,
        /// Source `m_ManageTime` (offline-trust seconds left).
        manage_time_seconds: i32,
    },
    AttrUpdate {
        strength: i32,
        celerity: i32,
        body: i32,
        soul: i32,
        base_pts: i32,
        phys_atk: i32,
        magic_atk: i32,
        phys_def: i32,
        magic_def: i32,
        accuracy: i32,
        dodge: i32,
        life_max: i32,
        mana_max: i32,
        thew_max: i32,
        fight_pts: i32,
        live_pts: i32,
        numen: i32,
        fame: i32,
        honor: i32,
        rank: i32,
        married: bool,
        rota: String,
        partner: String,
        favor: i32,
        master: String,
        prentice: String,
        attack_wu_xing: u8,
        defend_wu_xing: u8,
        fire_atk: i32,
        lightning_atk: i32,
        ice_atk: i32,
        poison_atk: i32,
        fire_def: i32,
        lightning_def: i32,
        ice_def: i32,
        poison_def: i32,
    },
    MountAppearance(Option<Sprite>),
    Inventory {
        bag: Vec<ItemInstance>,
        quick_items: Vec<ItemInstance>,
        equip: Vec<ItemInstance>,
        craft: Vec<ItemInstance>,
        store: Vec<ItemInstance>,
        sale: Vec<ItemInstance>,
        cursor: Option<ItemInstance>,
        gold: u64,
        store_gold: u64,
        item_gold: u64,
        cloth_appearance: u16,
        weapon_appearance: u16,
    },
    CraftResult(CraftResult),
    GoldUpdate {
        gold: u64,
        store_gold: u64,
    },
    PkUpdate {
        pk: i32,
        honor: i32,
        fame: i32,
    },
    SkillList {
        skills: Vec<SkillEntry>,
        quick_skill_ids: [String; 10],
    },
    NpcVisibility(Vec<Entity>),
    NpcChanged(Entity),
    NpcDespawned(String),
    NpcUpdate {
        id: String,
        hp: i32,
    },
    NpcDied {
        id: String,
        /// Source RecvNpcDie `AddHurtEffect(4, m_Life)`: the life held before
        /// the killing blow; 0 when an older server did not send it.
        life_before_death: i32,
    },
    FloorItem {
        entity: Entity,
        appeared: bool,
    },
    PlayerRun {
        id: String,
        x: u16,
        y: u16,
        dest_x: u16,
        dest_y: u16,
        speed: u8,
    },
    PlayerStand {
        id: String,
        x: u16,
        y: u16,
        direction: u8,
        appearance_action: u8,
        contact_name: String,
    },
    PlayerSit {
        id: String,
    },
    PlayerJump(xlqy_core::jump::PlayerJump),
    DialogueNode(Option<Convo>),
    Chat(ChatLine),
    TaskSnapshot(TaskSnapshotProjection),
    TaskPanel {
        kind: TaskPanelKind,
        value: String,
        npc_id: String,
    },
    RankingFailed {
        category: Option<xlqy_core::ranking::RankingCategory>,
        reason: String,
    },
    RankingList {
        category: xlqy_core::ranking::RankingCategory,
        rows: Vec<xlqy_core::ranking::RankingRow>,
    },
    ShopList(ShopSnap),
    ShopResult(ShopResult),
    VendingView(VendingSnap),
    VendingResult(VendingResult),
    VendingWords(VendingWordsSnap),
    TeamUpdate {
        team: TeamSnap,
        userdata: Option<UserData>,
    },
    TeamInvitation {
        leader: String,
        active: bool,
    },
    TeamApplication {
        applicant: String,
        active: bool,
    },
    FriendList(Vec<FriendRow>),
    FriendProfile(UserData),
    FriendInvitation {
        requester: String,
        active: bool,
    },
    FriendRelations {
        enemies: Vec<FriendRow>,
        blocked: Vec<FriendRow>,
    },
    TradeInvitation(TradeInvitation),
    TradeState(TradeSnap),
    GuildInfo(GuildSnap),
    GuildUpdate {
        name: String,
        level: i64,
        exp: i64,
        fame: i64,
        money: i64,
        member_count: i64,
    },
    GuildMemberDelta {
        guild_name: String,
        revision: u64,
        kind: GuildMemberDeltaKind,
        member: Option<GuildMember>,
        member_name: String,
    },
    GuildNoticeDelta {
        guild_name: String,
        revision: u64,
        kind: GuildNoticeDeltaKind,
        notice: Option<GuildNotice>,
        notice_id: u64,
    },
    GuildInvitation(GuildInvitation),
    GuildApplication(GuildApplication),
    GuildCommandResult(GuildCommandResult),
    MoveAck(MoveAck),
    EntityMovement(EntityMovement),
    ActorMotionPlan(xlqy_core::ActorMotionPlan),
    ActorRunReaffirmed(xlqy_core::ActorRunReaffirmed),
    ActorMotionStopped(xlqy_core::ActorMotionStopped),
    AssistantSnapshot(AssistantServerState),
    AssistantStateChanged(AssistantServerState),
    AssistantControlResult(AssistantControlResult),
    AssistantConfigChanged {
        config_revision: u64,
        config_version: u32,
        validated_config: AssistantConfigState,
    },
    ActionResult(ActionOutcome),
    SkillPresentation(SkillPresentation),
    ScreenFade(ScreenFade),
    MoveResult {
        x: u16,
        y: u16,
        accepted: bool,
    },
    MapResource(Box<MapResource>),
    PathResponse(PathResponse),
    CorrelatedPathResponse {
        request_id: u64,
        map: String,
        path: PathResponse,
    },
    ResourceError {
        request_id: u64,
        map: String,
        kind: ResourceErrorKind,
    },
    EquipmentUpgrade(xlqy_core::equipment_upgrade::EquipmentUpgradeReply),
    EquipmentRefine(xlqy_core::equipment_refine::EquipmentRefineSnapshot),
    EquipmentInlay(xlqy_core::equipment_inlay::EquipmentInlaySnapshot),
    EquipmentRecycle(xlqy_core::equipment_recycle::EquipmentRecycleSnapshot),
    Invalid(String),
    Other(u8),
}

impl S2cKind {
    /// Convert transport events needed by the assistant into its wire-agnostic
    /// observation vocabulary. Unsupported messages deliberately return None.
    pub fn assistant_observation(&self) -> Option<xlqy_core::AssistantObservation> {
        use xlqy_core::{
            AssistantActionKind, AssistantActionObservation, AssistantActionResultKind,
            AssistantObservation, AssistantSkillLoadoutObservation,
        };

        match self {
            Self::Catalogue(_, skill_defs, _, _, _) => {
                Some(AssistantObservation::SkillCatalogue(skill_defs.clone()))
            }
            Self::World(world) => Some(AssistantObservation::SkillLoadout(
                AssistantSkillLoadoutObservation {
                    skills: world.skills.clone(),
                    quick_skill_ids: world.quick_skill_ids.clone(),
                },
            )),
            Self::SkillList {
                skills,
                quick_skill_ids,
            } => Some(AssistantObservation::SkillLoadout(
                AssistantSkillLoadoutObservation {
                    skills: skills.clone(),
                    quick_skill_ids: quick_skill_ids.clone(),
                },
            )),
            Self::ActionResult(action) => {
                let kind = match action.kind {
                    value if value == p::ActionKind::BasicAttack.0 => {
                        AssistantActionKind::BasicAttack
                    }
                    value if value == p::ActionKind::Skill.0 => AssistantActionKind::Skill,
                    value if value == p::ActionKind::Pickup.0 => AssistantActionKind::Pickup,
                    value if value == p::ActionKind::ItemUse.0 => AssistantActionKind::UseItem,
                    value if value == p::ActionKind::Death.0 => AssistantActionKind::Death,
                    _ => AssistantActionKind::Unspecified,
                };
                let result = match action.result {
                    value if value == p::ActionResult::Accepted.0 => {
                        AssistantActionResultKind::Accepted
                    }
                    value if value == p::ActionResult::Rejected.0 => {
                        AssistantActionResultKind::Rejected
                    }
                    value if value == p::ActionResult::Hit.0 => AssistantActionResultKind::Hit,
                    value if value == p::ActionResult::Miss.0 => AssistantActionResultKind::Miss,
                    value if value == p::ActionResult::Killed.0 => {
                        AssistantActionResultKind::Killed
                    }
                    _ => AssistantActionResultKind::Unspecified,
                };
                Some(AssistantObservation::Action(AssistantActionObservation {
                    kind,
                    result,
                    actor_id: action.actor_id.clone(),
                    target_id: action.target_id.clone(),
                    skill_id: action.skill_id.clone(),
                    ability: action.ability.clone(),
                    client_action_id: action.client_action_id,
                    target_x: action.target_x,
                    target_y: action.target_y,
                    target_life: action.target_life,
                    target_life_max: action.target_life_max,
                    reason: action.reason.clone(),
                }))
            }
            Self::SkillPresentation(event) => {
                Some(AssistantObservation::SkillPresentation(event.clone()))
            }
            _ => None,
        }
    }
}

/// Decode ONE plain (already de-framed) s2c wrapper payload into an [`S2cKind`].
pub fn decode_s2c(payload: &[u8]) -> S2cKind {
    // server s2c payloads are size-prefixed (encode_s2c / encode_world_snapshot)
    let w = match flatbuffers::size_prefixed_root::<p::S2cWrapper>(payload) {
        Ok(wrapper) => wrapper,
        Err(error) => {
            let head = &payload[..payload.len().min(12)];
            return S2cKind::Invalid(format!(
                "len={} head={head:?} error={error:?}",
                payload.len()
            ));
        }
    };
    let message_kind = w.msg_type().0;
    match w.msg_type() {
        p::AnyS2c::S2cLoginOk => {
            let Some(login) = w.msg_as_s2c_login_ok() else {
                return S2cKind::Invalid("missing login result".into());
            };
            let chars = login
                .chars()
                .map(|values| values.iter().map(lobby_character).collect())
                .unwrap_or_else(|| Ok(Vec::new()));
            match chars {
                Ok(chars) => S2cKind::LoginOk(chars),
                Err(error) => S2cKind::Invalid(error),
            }
        }
        p::AnyS2c::S2cKick => S2cKind::Kick(
            w.msg_as_s2c_kick()
                .and_then(|kick| kick.reason())
                .unwrap_or("")
                .to_string(),
        ),
        p::AnyS2c::S2cLoginFail => S2cKind::LoginFail(
            w.msg_as_s2c_login_fail()
                .and_then(|o| o.reason())
                .unwrap_or("")
                .to_string(),
        ),
        p::AnyS2c::S2cEnterMap => match w.msg_as_s2c_enter_map() {
            Some(enter) => {
                if enter.direction().is_some_and(|value| value > 7) {
                    return S2cKind::Invalid("invalid placement direction".into());
                }
                let mut entities: Vec<Entity> = enter
                    .npcs()
                    .map(|npcs| npcs.iter().map(entity_from_npc_view).collect())
                    .unwrap_or_default();
                entities.extend(
                    enter
                        .items()
                        .map(|items| items.iter().map(floor_item_entity).collect::<Vec<_>>())
                        .unwrap_or_default(),
                );
                S2cKind::EnterMap {
                    map_id: s(enter.map_id()),
                    x: enter.x(),
                    y: enter.y(),
                    direction: enter.direction(),
                    entities,
                    portals: crate::lobby_link::enter_map_portals(&enter),
                    pk_mode: enter.pk_mode(),
                }
            }
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cMapPkMode => match w.msg_as_s2c_map_pk_mode() {
            Some(change) => S2cKind::MapPkMode {
                map_id: s(change.map_id()),
                pk_mode: change.pk_mode(),
            },
            None => S2cKind::Invalid("missing map PK mode".into()),
        },
        p::AnyS2c::S2cCreateCharResult => {
            let Some(result) = w.msg_as_s2c_create_char_result() else {
                return S2cKind::Invalid("missing character creation result".into());
            };
            let character = match result.character().map(lobby_character).transpose() {
                Ok(character) => character,
                Err(error) => return S2cKind::Invalid(error),
            };
            if result.ok() && character.is_none() {
                return S2cKind::Invalid(
                    "successful character creation result omitted character".into(),
                );
            }
            S2cKind::CreateCharResult {
                ok: result.ok(),
                reason: result.reason().unwrap_or("").to_string(),
                character,
            }
        }
        p::AnyS2c::S2cDeleteCharResult => crate::lobby_link::delete_char_result(&w),
        p::AnyS2c::S2cSelectCharFail => S2cKind::SelectCharFail(
            w.msg_as_s2c_select_char_fail()
                .and_then(|o| o.reason())
                .unwrap_or("")
                .to_string(),
        ),
        p::AnyS2c::S2cCatalogue => match w.msg_as_s2c_catalogue() {
            Some(c) => crate::i18n_link::install_catalogue_names(&c, S2cKind::Catalogue(
                conv_vec(c.item_defs(), item_def),
                conv_vec(c.skill_defs(), skill_def),
                c.entity_visuals()
                    .map(|visuals| visuals.iter().filter_map(entity_visual).collect())
                    .unwrap_or_default(),
                conv_vec(c.task_query(), query_row),
                conv_vec(c.craft_recipes(), craft_recipe),
            )),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cWorldSnapshot => match w.msg_as_s2c_world_snapshot() {
            Some(snap)
                if snap
                    .char()
                    .and_then(|value| value.direction())
                    .is_some_and(|value| value > 7) =>
            {
                S2cKind::Invalid("invalid placement direction".into())
            }
            Some(snap) => S2cKind::World(Box::new(world_from_snapshot(snap))),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cHeartbeat | p::AnyS2c::S2cPong => crate::latency::decode(&w),
        p::AnyS2c::S2cMapPresentation | p::AnyS2c::S2cLevelUp => crate::map_presentation::decode(&w),
        p::AnyS2c::S2cMapResource => match w.msg_as_s2c_map_resource() {
            Some(resource) => {
                S2cKind::MapResource(Box::new(crate::map_resource::map_resource(resource)))
            }
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cPathResponse => match w.msg_as_s2c_path_response() {
            Some(response) => {
                let request_id = response.request_id();
                let map = response.map().unwrap_or("");
                if request_id == 0 && map.is_empty() {
                    S2cKind::PathResponse(crate::map_resource::path_response(response))
                } else if request_id != 0 && !map.is_empty() && map.len() <= 128 {
                    S2cKind::CorrelatedPathResponse {
                        request_id,
                        map: map.to_owned(),
                        path: crate::map_resource::path_response(response),
                    }
                } else {
                    S2cKind::Invalid("invalid path response correlation".into())
                }
            }
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cResourceError => match w.msg_as_s2c_resource_error() {
            Some(error) => {
                let map = error.map().unwrap_or("");
                match resource_error_kind(error.kind()) {
                    Some(kind)
                        if error.request_id() != 0 && !map.is_empty() && map.len() <= 128 =>
                    {
                        S2cKind::ResourceError {
                            request_id: error.request_id(),
                            map: map.to_owned(),
                            kind,
                        }
                    }
                    _ => S2cKind::Invalid("invalid resource error correlation".into()),
                }
            }
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cStateUpdate => match w.msg_as_s2c_state_update() {
            Some(state) => S2cKind::StateUpdate {
                life: state.life(),
                life_max: state.life_max(),
                mana: state.mana(),
                mana_max: state.mana_max(),
                thew: state.thew(),
                thew_max: state.thew_max(),
                dander: state.dander(),
                dander_max: state.dander_max(),
                level: state.level(),
                exp: state.exp(),
                speed: state.speed(),
                mounted: state.mounted(),
                dead: state.dead(),
                item_locked: state.item_locked(),
                asc_class: ascension_class(state.asc_class()),
                asc_path: state.asc_path(),
                profession: profession_label(state.profession()),
                on_sale: state.on_sale(),
                sale_ad: s(state.sale_ad()),
                manage_time_seconds: state.manage_time_seconds(),
                status_effects: state
                    .status_effects()
                    .map(|effects| {
                        effects
                            .iter()
                            .map(|effect| StatusEffect {
                                kind: StatusEffectKind::from_wire(effect.kind()),
                                effect_id: s(effect.effect_id()),
                                level: effect.level(),
                                remaining_seconds: effect.remaining_seconds(),
                                hint: effect
                                    .hint()
                                    .map(|lines| lines.iter().map(str::to_string).collect())
                                    .unwrap_or_default(),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                control: control_timers::control_timers(&state),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cAttrUpdate => match w.msg_as_s2c_attr_update() {
            Some(attr) => S2cKind::AttrUpdate {
                strength: attr.strength(),
                celerity: attr.celerity(),
                body: attr.body(),
                soul: attr.soul(),
                base_pts: attr.base_pts(),
                phys_atk: attr.phys_atk(),
                magic_atk: attr.magic_atk(),
                phys_def: attr.phys_def(),
                magic_def: attr.magic_def(),
                accuracy: attr.accuracy(),
                dodge: attr.dodge(),
                life_max: attr.life_max(),
                mana_max: attr.mana_max(),
                thew_max: attr.thew_max(),
                fight_pts: attr.fight_pts(),
                live_pts: attr.live_pts(),
                numen: attr.numen(),
                fame: attr.fame(),
                honor: attr.honor(),
                rank: attr.rank(),
                married: attr.married(),
                rota: s(attr.flower()),
                partner: s(attr.partner()),
                favor: attr.favor(),
                master: s(attr.master()),
                prentice: s(attr.prentice()),
                attack_wu_xing: attr.attack_wu_xing().0,
                defend_wu_xing: attr.defend_wu_xing().0,
                fire_atk: attr.fire_atk(),
                lightning_atk: attr.lightning_atk(),
                ice_atk: attr.ice_atk(),
                poison_atk: attr.poison_atk(),
                fire_def: attr.fire_def(),
                lightning_def: attr.lightning_def(),
                ice_def: attr.ice_def(),
                poison_def: attr.poison_def(),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cMountAppearance => match w.msg_as_s2c_mount_appearance() {
            Some(update) => match update
                .sprite()
                .map(crate::mount_appearance::sprite)
                .transpose()
            {
                Ok(sprite) => S2cKind::MountAppearance(sprite),
                Err(error) => S2cKind::Invalid(error),
            },
            None => S2cKind::Invalid("missing mount appearance update".into()),
        },
        p::AnyS2c::S2cInventory => match w.msg_as_s2c_inventory() {
            Some(inventory) => {
                let (bag, quick_items, equip, craft, store, sale, cursor) = inventory
                    .inventory()
                    .map(|inv| {
                        (
                            sparse_items_from_slots(inv.bag()),
                            sparse_items_from_slots(inv.quick()),
                            sparse_items_from_slots(inv.equip()),
                            sparse_items_from_slots(inv.craft()),
                            sparse_items_from_slots(inv.store()),
                            sparse_items_from_slots(inv.sale()),
                            inv.cursor()
                                .and_then(|item| item_instance_from_slot(0, item)),
                        )
                    })
                    .unwrap_or_default();
                S2cKind::Inventory {
                    bag,
                    quick_items,
                    equip,
                    craft,
                    store,
                    sale,
                    cursor,
                    gold: inventory.gold(),
                    store_gold: inventory.store_gold(),
                    item_gold: inventory.item_gold(),
                    cloth_appearance: inventory.cloth_appearance(),
                    weapon_appearance: inventory.weapon_appearance(),
                }
            }
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cCraftResult => match w.msg_as_s2c_craft_result() {
            Some(result) => S2cKind::CraftResult(CraftResult {
                phase: match result.phase() {
                    p::CraftPhase::Pending => CraftPhase::Pending,
                    p::CraftPhase::Completed => CraftPhase::Completed,
                    p::CraftPhase::Confirm => CraftPhase::Confirm,
                    _ => CraftPhase::Unspecified,
                },
                ok: result.ok(),
                action: result.action(),
                operation: s(result.operation()),
                recipe: s(result.recipe()),
                output_item: s(result.output_item()),
                quantity: result.quantity(),
                consumed: result
                    .consumed()
                    .map(|values| values.iter().map(str::to_owned).collect())
                    .unwrap_or_default(),
                reason: s(result.reason()),
                delay_seconds: result.delay_seconds(),
                gold: result.gold(),
                numen: result.numen(),
                skill_name: s(result.skill_name()),
                skill_level: result.skill_level(),
                skill_exp: result.skill_exp(),
                remaining: result.remaining(),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cGoldUpdate => match w.msg_as_s2c_gold_update() {
            Some(gold) => S2cKind::GoldUpdate {
                gold: gold.gold(),
                store_gold: gold.store_gold(),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cPkUpdate => match w.msg_as_s2c_pk_update() {
            Some(update) => S2cKind::PkUpdate {
                pk: update.pk(),
                honor: update.honor(),
                fame: update.fame(),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cSkillList => match w.msg_as_s2c_skill_list() {
            Some(skills) => S2cKind::SkillList {
                skills: skills
                    .skills()
                    .map(|v| v.iter().map(skill_entry_from_live).collect())
                    .unwrap_or_default(),
                quick_skill_ids: quick_skill_ids(skills.quick_skill_ids()),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cNpcVisibility => match w.msg_as_s2c_npc_visibility() {
            Some(visibility) => S2cKind::NpcVisibility(
                visibility
                    .npcs()
                    .map(|v| v.iter().map(entity_from_npc_view).collect())
                    .unwrap_or_default(),
            ),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cNpcSpawned => match w.msg_as_s2c_npc_spawned() {
            Some(spawned) => match spawned.npc() {
                // Spawn and change share the same typed upsert path after the
                // server's per-session visibility filter has admitted them.
                Some(npc) => S2cKind::NpcChanged(entity_from_npc_view(npc)),
                None => S2cKind::Other(message_kind),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cNpcChanged => match w.msg_as_s2c_npc_changed() {
            Some(changed) => match changed.npc() {
                Some(npc) => S2cKind::NpcChanged(entity_from_npc_view(npc)),
                None => S2cKind::Other(message_kind),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cNpcDespawned => match w.msg_as_s2c_npc_despawned() {
            Some(despawned) => S2cKind::NpcDespawned(s(despawned.id())),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cNpcUpdate => match w.msg_as_s2c_npc_update() {
            Some(update) => S2cKind::NpcUpdate {
                id: s(update.id()),
                hp: update.hp(),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cNpcDied => match w.msg_as_s2c_npc_died() {
            Some(died) if died.life_before_death() < 0 => {
                S2cKind::Invalid("negative npc life before death".into())
            }
            Some(died) => S2cKind::NpcDied {
                id: s(died.id()),
                life_before_death: died.life_before_death(),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cFloorItem => match w.msg_as_s2c_floor_item() {
            Some(event) => match event.item() {
                Some(item) => S2cKind::FloorItem {
                    entity: floor_item_entity(item),
                    appeared: event.appeared(),
                },
                None => S2cKind::Other(message_kind),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cPlayerRun => match w.msg_as_s2c_player_run() {
            Some(run) => S2cKind::PlayerRun {
                id: s(run.id()),
                x: run.x(),
                y: run.y(),
                dest_x: run.dest_x(),
                dest_y: run.dest_y(),
                speed: run.speed(),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cPlayerStand => match w.msg_as_s2c_player_stand() {
            Some(stand) => S2cKind::PlayerStand {
                id: s(stand.id()),
                x: stand.x(),
                y: stand.y(),
                direction: stand.direction(),
                appearance_action: stand.appearance_action(),
                contact_name: s(stand.contact_name()),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cPlayerJump => crate::jump::decode(&w, message_kind),
        p::AnyS2c::S2cPlayerSit => match w.msg_as_s2c_player_sit() {
            Some(sit) => S2cKind::PlayerSit { id: s(sit.id()) },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cDialogueNode => match w.msg_as_s2c_dialogue_node() {
            Some(node) => S2cKind::DialogueNode(dialogue_convo_from_node(node)),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cChat => match w.msg_as_s2c_chat() {
            Some(message) => S2cKind::Chat(crate::social_lines::from_wire(message)),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cTaskSnapshot => match w.msg_as_s2c_task_snapshot() {
            Some(snapshot) => S2cKind::TaskSnapshot(TaskSnapshotProjection {
                quests: quests_from_task_snapshot(snapshot),
                variables: task_variables_from_task_snapshot(snapshot),
                completion_counts: crate::assistant_tasks::completion_counts(snapshot),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cTaskPanel => match w.msg_as_s2c_task_panel() {
            Some(panel) => match task_panel_kind(panel.kind()) {
                Some(kind) => S2cKind::TaskPanel {
                    kind,
                    value: s(panel.value()),
                    npc_id: s(panel.npc_id()),
                },
                None => S2cKind::Invalid(format!("unknown task panel kind {}", panel.kind().0)),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cTopTen => crate::ranking::decode(w.msg_as_s2c_top_ten()),
        p::AnyS2c::S2cShopList => match w.msg_as_s2c_shop_list() {
            Some(list) => {
                let Some(kind) = shop_kind(list.kind()) else {
                    return S2cKind::Invalid(format!("unknown shop kind {}", list.kind().0));
                };
                let items = list
                    .items()
                    .map(|items| {
                        items
                            .iter()
                            .map(shop_entry::shop_entry)
                            .collect::<Option<Vec<_>>>()
                    })
                    .unwrap_or(Some(Vec::new()));
                match items {
                    Some(items) => S2cKind::ShopList(ShopSnap {
                        shop_id: s(list.shop_id()),
                        kind,
                        npc_id: s(list.npc_id()),
                        npc_name: s(list.npc_name()),
                        items,
                        last_result: None,
                    }),
                    None => S2cKind::Invalid("malformed shop entry".into()),
                }
            }
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cShopResult => match w.msg_as_s2c_shop_result() {
            Some(result) => match shop_currency(result.currency()) {
                Some(currency) => S2cKind::ShopResult(ShopResult {
                    ok: result.ok(),
                    reason: s(result.reason()),
                    shop_id: s(result.shop_id()),
                    item_name: s(result.item_name()),
                    quantity: result.quantity(),
                    currency,
                    unit_price: result.unit_price(),
                    total_price: result.total_price(),
                    gold: result.gold(),
                    store_gold: result.store_gold(),
                    item_gold: result.item_gold(),
                }),
                None => S2cKind::Invalid(format!(
                    "unknown shop result currency {}",
                    result.currency().0
                )),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cVendingView => match w.msg_as_s2c_vending_view() {
            Some(view) => {
                let listings = view
                    .listings()
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(|listing| {
                                let slot = listing.slot();
                                let mut item =
                                    item_instance_from_slot(usize::from(slot), listing.item()?)?;
                                item.sale_price =
                                    i64::try_from(listing.unit_price()).unwrap_or(i64::MAX);
                                Some(VendingListing {
                                    slot,
                                    item,
                                    unit_price: listing.unit_price(),
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                S2cKind::VendingView(VendingSnap {
                    seller_id: s(view.seller_id()),
                    seller_name: s(view.seller_name()),
                    advertisement: s(view.advertisement()),
                    listings,
                    last_result: None,
                })
            }
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cVendingResult => match w.msg_as_s2c_vending_result() {
            Some(result) => S2cKind::VendingResult(VendingResult {
                command: vending_command(result.command()),
                ok: result.ok(),
                reason: s(result.reason()),
                seller_id: s(result.seller_id()),
                slot: result.slot(),
                item_name: s(result.item_name()),
                quantity: result.quantity(),
                unit_price: result.unit_price(),
                total_price: result.total_price(),
                gold: result.gold(),
                on_sale: result.on_sale(),
                advertisement: s(result.advertisement()),
                buyer_name: s(result.buyer_name()),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cEquipmentUpgradePreview | p::AnyS2c::S2cEquipmentUpgradeResult => {
            crate::equipment_upgrade::decode(&w)
        }
        p::AnyS2c::S2cEquipmentRefineState => crate::equipment_refine::decode(&w),
        p::AnyS2c::S2cEquipmentInlayState => crate::equipment_inlay::decode(&w),
        p::AnyS2c::S2cEquipmentRecycleState => crate::equipment_recycle::decode(&w),
        p::AnyS2c::S2cVendingWords => match w.msg_as_s2c_vending_words() {
            Some(snapshot) => S2cKind::VendingWords(VendingWordsSnap {
                seller_id: s(snapshot.seller_id()),
                seller_name: s(snapshot.seller_name()),
                words: snapshot
                    .words()
                    .map(|rows| {
                        rows.iter()
                            .map(|row| VendingWord {
                                author: s(row.author()),
                                word: s(row.word()),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cTeamUpdate => match w.msg_as_s2c_team_update() {
            Some(update) => {
                let team = team_from_update(update);
                let userdata = update.inspection().map(userdata_from_team_inspection);
                S2cKind::TeamUpdate { team, userdata }
            }
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cTeamInvitation => match w.msg_as_s2c_team_invitation() {
            Some(invitation) => S2cKind::TeamInvitation {
                leader: s(invitation.leader()),
                active: invitation.active(),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cTeamApplication => match w.msg_as_s2c_team_application() {
            Some(application) => S2cKind::TeamApplication {
                applicant: s(application.applicant()),
                active: application.active(),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cFriendList => match w.msg_as_s2c_friend_list() {
            Some(list) => S2cKind::FriendList(
                list.friends()
                    .map(|friends| friends.iter().map(friend_from_live).collect())
                    .unwrap_or_default(),
            ),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cFriendProfile => match w.msg_as_s2c_friend_profile() {
            Some(profile) => S2cKind::FriendProfile(UserData {
                name: s(profile.name()),
                favor: i64::from(profile.favor()),
                level: i64::from(profile.level()),
                fame: i64::from(profile.fame()),
                partner: s(profile.partner()),
                prof: s(profile.profession()),
                guild: s(profile.guild()),
                relation: s(profile.relation()),
                location: s(profile.location()),
                portrait: i64::from(profile.portrait()),
                gender: gender(profile.gender().0),
                married: profile.married(),
                ..Default::default()
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cFriendInvitation => match w.msg_as_s2c_friend_invitation() {
            Some(invitation) => S2cKind::FriendInvitation {
                requester: s(invitation.requester()),
                active: invitation.active(),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cFriendRelations => match w.msg_as_s2c_friend_relations() {
            Some(relations) => S2cKind::FriendRelations {
                enemies: relations
                    .enemies()
                    .map(|values| {
                        values
                            .iter()
                            .map(|name| FriendRow {
                                name: name.to_string(),
                                ..Default::default()
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                blocked: relations
                    .blocked()
                    .map(|values| {
                        values
                            .iter()
                            .map(|name| FriendRow {
                                name: name.to_string(),
                                ..Default::default()
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cTradeInvitation => match w.msg_as_s2c_trade_invitation() {
            Some(invitation) => S2cKind::TradeInvitation(TradeInvitation {
                requester_id: s(invitation.requester_id()),
                requester_name: s(invitation.requester_name()),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cTradeState => match w.msg_as_s2c_trade_state() {
            Some(state) => S2cKind::TradeState(trade_from_state(state)),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cGuildInfo => match w.msg_as_s2c_guild_info() {
            Some(info) => {
                let members: Vec<GuildMember> = info
                    .members()
                    .map(|members| {
                        members
                            .iter()
                            .map(|member| GuildMember {
                                name: s(member.name()),
                                rank: s(member.rank()),
                                title: s(member.title()),
                                level: i64::from(member.level()),
                                online: member.online(),
                                contribution: member.contribution(),
                                online_client: xlqy_core::OnlineClient::from_wire(
                                    member.online_client().0,
                                ),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let notices = info
                    .notices()
                    .map(|notices| {
                        notices
                            .iter()
                            .map(|notice| GuildNotice {
                                id: notice.id(),
                                author: s(notice.author()),
                                text: s(notice.text()),
                                created_at_unix_ms: notice.created_at_unix_ms(),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let Some(scope) = guild_view_scope(info.scope()) else {
                    return S2cKind::Invalid(format!(
                        "unknown guild view scope {}",
                        info.scope().0
                    ));
                };
                S2cKind::GuildInfo(GuildSnap {
                    revision: info.revision(),
                    scope,
                    name: s(info.name()),
                    master: s(info.master()),
                    level: i64::from(info.level()),
                    exp: info.exp(),
                    fame: i64::from(info.fame()),
                    money: info.money(),
                    member_count: members.len() as i64,
                    members,
                    notices,
                    pending_invitation: None,
                    pending_applications: Vec::new(),
                    last_command_result: None,
                })
            }
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cGuildMemberDelta => match w.msg_as_s2c_guild_member_delta() {
            Some(delta) => {
                let Some(kind) = guild_member_delta_kind(delta.kind()) else {
                    return S2cKind::Invalid(format!(
                        "unknown guild member delta kind {}",
                        delta.kind().0
                    ));
                };
                let member = delta.member().map(|member| GuildMember {
                    name: s(member.name()),
                    rank: s(member.rank()),
                    title: s(member.title()),
                    level: i64::from(member.level()),
                    online: member.online(),
                    contribution: member.contribution(),
                    online_client: xlqy_core::OnlineClient::from_wire(member.online_client().0),
                });
                S2cKind::GuildMemberDelta {
                    guild_name: s(delta.guild_name()),
                    revision: delta.revision(),
                    kind,
                    member,
                    member_name: s(delta.member_name()),
                }
            }
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cGuildNoticeDelta => match w.msg_as_s2c_guild_notice_delta() {
            Some(delta) => {
                let Some(kind) = guild_notice_delta_kind(delta.kind()) else {
                    return S2cKind::Invalid(format!(
                        "unknown guild notice delta kind {}",
                        delta.kind().0
                    ));
                };
                let notice = delta.notice().map(|notice| GuildNotice {
                    id: notice.id(),
                    author: s(notice.author()),
                    text: s(notice.text()),
                    created_at_unix_ms: notice.created_at_unix_ms(),
                });
                S2cKind::GuildNoticeDelta {
                    guild_name: s(delta.guild_name()),
                    revision: delta.revision(),
                    kind,
                    notice,
                    notice_id: delta.notice_id(),
                }
            }
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cGuildInvitation => match w.msg_as_s2c_guild_invitation() {
            Some(invitation) => S2cKind::GuildInvitation(GuildInvitation {
                request_id: invitation.request_id(),
                guild_name: s(invitation.guild_name()),
                inviter: s(invitation.inviter()),
                expires_at_unix_ms: invitation.expires_at_unix_ms(),
                guild_revision: invitation.guild_revision(),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cGuildApplication => match w.msg_as_s2c_guild_application() {
            Some(application) => S2cKind::GuildApplication(GuildApplication {
                request_id: application.request_id(),
                guild_name: s(application.guild_name()),
                applicant: s(application.applicant()),
                applicant_level: i64::from(application.applicant_level()),
                expires_at_unix_ms: application.expires_at_unix_ms(),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cGuildCommandResult => match w.msg_as_s2c_guild_command_result() {
            Some(result) => {
                let Some(operation) = guild_operation(result.operation()) else {
                    return S2cKind::Invalid(format!(
                        "unknown guild operation {}",
                        result.operation().0
                    ));
                };
                S2cKind::GuildCommandResult(GuildCommandResult {
                    client_request_id: result.client_request_id(),
                    operation,
                    ok: result.ok(),
                    reason: s(result.reason()),
                    guild_revision: result.guild_revision(),
                })
            }
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cGuildUpdate => match w.msg_as_s2c_guild_update() {
            Some(update) => S2cKind::GuildUpdate {
                name: s(update.name()),
                level: i64::from(update.level()),
                exp: update.exp(),
                fame: i64::from(update.fame()),
                money: update.money(),
                member_count: i64::from(update.member_count()),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cMoveAck => match w.msg_as_s2c_move_ack() {
            Some(ack) => S2cKind::MoveAck(MoveAck {
                acked_client_move_seq: ack.acked_client_move_seq(),
                server_move_seq: ack.server_move_seq(),
                server_time_ms: ack.server_time_ms(),
                map_id: s(ack.map_id()),
                kind: move_ack_kind(ack.kind()),
                reason: move_reject_reason(ack.reason()),
                position: move_point(ack.position()),
                direction: ack.direction(),
                speed: ack.speed(),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cEntityMovement => match w.msg_as_s2c_entity_movement() {
            Some(movement) => S2cKind::EntityMovement(EntityMovement {
                entity_id: s(movement.entity_id()),
                map_id: s(movement.map_id()),
                server_move_seq: movement.server_move_seq(),
                server_time_ms: movement.server_time_ms(),
                kind: entity_move_kind(movement.kind()),
                from: move_point(movement.from()),
                to: move_point(movement.to()),
                speed: movement.speed(),
                direction: movement.direction(),
                mounted: movement.mounted(),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cActorMotionPlan => match w.msg_as_s2c_actor_motion_plan() {
            Some(message) => match message.plan() {
                Some(plan) => S2cKind::ActorMotionPlan(xlqy_core::ActorMotionPlan {
                    movement_id: plan.movement_id(),
                    actor_id: s(plan.actor_id()),
                    map_id: s(plan.map_id()),
                    server_started_at_ms: plan.server_started_at_ms(),
                    from_x: plan.from().map_or(0, |point| point.x()),
                    from_y: plan.from().map_or(0, |point| point.y()),
                    waypoints: plan
                        .waypoints()
                        .map(|points| points.iter().map(|point| (point.x(), point.y())).collect())
                        .unwrap_or_default(),
                    speed: plan.speed(),
                    direction: plan.direction() % 8,
                    mounted: plan.mounted(),
                    source: motion_plan_source(plan.source()),
                    run_id: plan.run_id(),
                    assistant_runtime_revision: plan.assistant_runtime_revision(),
                    requested_destination: plan
                        .requested_destination()
                        .map(|point| (point.x(), point.y())),
                }),
                None => S2cKind::Other(message_kind),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cActorRunReaffirmed => match w.msg_as_s2c_actor_run_reaffirmed() {
            Some(event) => S2cKind::ActorRunReaffirmed(xlqy_core::ActorRunReaffirmed {
                movement_id: event.movement_id(),
                reaffirm_seq: event.reaffirm_seq(),
                actor_id: s(event.actor_id()),
                map_id: s(event.map_id()),
                server_time_ms: event.server_time_ms(),
                x: event.position().map_or(0, |point| point.x()),
                y: event.position().map_or(0, |point| point.y()),
                dest_x: event.destination().map_or(0, |point| point.x()),
                dest_y: event.destination().map_or(0, |point| point.y()),
                speed: event.speed(),
                run_id: event.run_id(),
                assistant_runtime_revision: event.assistant_runtime_revision(),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cActorMotionStopped => match w.msg_as_s2c_actor_motion_stopped() {
            Some(stopped) => S2cKind::ActorMotionStopped(xlqy_core::ActorMotionStopped {
                movement_id: stopped.movement_id(),
                actor_id: s(stopped.actor_id()),
                map_id: s(stopped.map_id()),
                server_time_ms: stopped.server_time_ms(),
                x: stopped.position().map_or(0, |point| point.x()),
                y: stopped.position().map_or(0, |point| point.y()),
                direction: stopped.direction() % 8,
                reason: motion_stop_reason(stopped.reason()),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cAssistantSnapshot => match w.msg_as_s2c_assistant_snapshot() {
            Some(message) => S2cKind::AssistantSnapshot(AssistantServerState {
                run_id: message.run_id(),
                runtime_revision: message.runtime_revision(),
                config_revision: message.config_revision(),
                started_at_server_ms: Some(message.started_at_server_ms()),
                phase: message.phase().0,
                run_checkbox_checked: message.run_checkbox_checked(),
                reason: message.reason().0,
                target_entity_id: s(message.target_entity_id()),
                current_skill_id: s(message.current_skill_id()),
                config_version: message.config_version(),
                validated_config: message.validated_config().map(assistant_config),
                statistics: message
                    .statistics()
                    .map(crate::assistant_statistics::decode),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cAssistantStateChanged => match w.msg_as_s2c_assistant_state_changed() {
            Some(message) => S2cKind::AssistantStateChanged(AssistantServerState {
                run_id: message.run_id(),
                runtime_revision: message.runtime_revision(),
                config_revision: message.config_revision(),
                started_at_server_ms: None,
                phase: message.phase().0,
                run_checkbox_checked: message.run_checkbox_checked(),
                reason: message.reason().0,
                target_entity_id: s(message.target_entity_id()),
                current_skill_id: s(message.current_skill_id()),
                config_version: 0,
                validated_config: None,
                statistics: None,
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cAssistantControlResult => match w.msg_as_s2c_assistant_control_result() {
            Some(message) => S2cKind::AssistantControlResult(AssistantControlResult {
                client_request_id: message.client_request_id(),
                run_id: message.run_id(),
                runtime_revision: message.runtime_revision(),
                config_revision: message.config_revision(),
                kind: message.kind().0,
                reason: s(message.reason()),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cAssistantConfigChanged => match w.msg_as_s2c_assistant_config_changed() {
            Some(message) => S2cKind::AssistantConfigChanged {
                config_revision: message.config_revision(),
                config_version: message.config_version(),
                validated_config: message
                    .validated_config()
                    .map(assistant_config)
                    .unwrap_or_default(),
            },
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cActionResult => match w.msg_as_s2c_action_result() {
            Some(result) => S2cKind::ActionResult(ActionOutcome {
                kind: result.kind().0,
                result: result.result().0,
                actor_id: s(result.actor_id()),
                target_id: s(result.target_id()),
                ability: s(result.ability()),
                item_name: s(result.item_name()),
                quantity: result.quantity(),
                skill_id: s(result.skill_id()),
                client_action_id: result.client_action_id(),
                target_x: result.target_x(),
                target_y: result.target_y(),
                direction: result.direction(),
                target_life: result.target_life(),
                target_life_max: result.target_life_max(),
                reason: s(result.reason()),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cSkillPresentation => match w.msg_as_s2c_skill_presentation() {
            Some(event) => S2cKind::SkillPresentation(SkillPresentation {
                kind: skill_presentation_kind(event.kind()),
                cast_id: s(event.cast_id()),
                geometry_seed: s(event.geometry_seed()),
                actor_id: s(event.actor_id()),
                target_id: s(event.target_id()),
                skill_id: s(event.skill_id()),
                level: event.level(),
                actor_x: event.actor_x(),
                actor_y: event.actor_y(),
                target_x: event.target_x(),
                target_y: event.target_y(),
                direction: event.direction(),
                geometry_phase: event.geometry_phase(),
                retire_x: event.retire_x(),
                retire_y: event.retire_y(),
                explode: event.explode(),
                map_id: s(event.map_id()),
                timer_carry: event.timer_carry(),
                duration_ms: event.duration_ms(),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cScreenFade => match w.msg_as_s2c_screen_fade() {
            Some(fade) => S2cKind::ScreenFade(ScreenFade {
                interaction_id: s(fade.interaction_id()),
                fade_id: s(fade.fade_id()),
                sequence: s(fade.sequence()),
                from_level: fade.from_level(),
                target_level: fade.target_level(),
                step_ms: fade.step_ms(),
                first_step_immediate: fade.first_step_immediate(),
                requires_completion: fade.requires_completion(),
            }),
            None => S2cKind::Other(message_kind),
        },
        p::AnyS2c::S2cMoveResult => match w.msg_as_s2c_move_result() {
            Some(result) => S2cKind::MoveResult {
                x: result.x(),
                y: result.y(),
                accepted: result.accepted(),
            },
            None => S2cKind::Other(message_kind),
        },
        _ => S2cKind::Other(message_kind),
    }
}

fn entity_visual_identity(entity: &Entity) -> Option<String> {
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

fn preserve_transport_only_entity_state(existing: &Entity, incoming: &mut Entity) {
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

fn upsert_entity(world: &mut WorldSnapshot, mut entity: Entity) {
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

fn update_entity(world: &mut WorldSnapshot, id: &str, f: impl FnOnce(&mut Entity)) {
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
fn hydrate_userdata_definition_ids(userdata: &mut UserData, definitions: &[ItemDef]) {
    hydrate_item_definition_ids(&mut userdata.equip, definitions);
    hydrate_item_definition_ids(&mut userdata.bag, definitions);
}

fn hydrate_item_definition_ids(items: &mut [ItemInstance], definitions: &[ItemDef]) {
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
    match event {
        S2cKind::World(snapshot) => {
            merge_world_snapshot(world, snapshot.as_ref().clone());
            true
        }
        S2cKind::EnterMap {
            map_id,
            x,
            y,
            direction,
            entities,
            portals,
            pk_mode,
        } => {
            world.char.map.clone_from(map_id);
            world.map_pk_mode = *pk_mode;
            world.motion_versions.clear();
            world.char.x = i64::from(*x);
            world.char.y = i64::from(*y);
            world.char.direction = *direction;
            world.entities.clone_from(entities);
            hydrate_entity_visuals(&mut world.entities, &world.entity_visuals);
            hydrate_floor_item_visuals(&mut world.entities, &world.item_defs);
            // EnterMap is the authoritative boundary for map-local state.  It
            // intentionally preserves character, inventory, skill, and task
            // domains while invalidating overlays owned by the old map.
            world.portals.clone_from(portals);
            world.nearby.clear();
            world.combat = None;
            world.convo = None;
            true
        }
        S2cKind::StateUpdate {
            life,
            life_max,
            mana,
            mana_max,
            thew,
            thew_max,
            dander,
            dander_max,
            level,
            exp,
            speed,
            mounted,
            dead,
            item_locked,
            asc_class,
            asc_path,
            profession,
            on_sale,
            sale_ad,
            status_effects,
            control,
            manage_time_seconds,
        } => {
            world.char.manage_time_seconds = Some(*manage_time_seconds);
            world.char.life = [i64::from(*life), i64::from(*life_max)];
            world.char.mana = [i64::from(*mana), i64::from(*mana_max)];
            world.char.thew = [i64::from(*thew), i64::from(*thew_max)];
            world.char.dander = [i64::from(*dander), i64::from(*dander_max)];
            world.char.level = i64::from(*level);
            world.char.exp = *exp;
            world.char.speed = i64::from(*speed);
            world.char.mount = *mounted;
            world.char.dead = *dead;
            world.item_locked = *item_locked;
            world.char.asc_class = *asc_class;
            world.char.asc_path = *asc_path;
            world.char.prof.clone_from(profession);
            world.on_sale = *on_sale;
            world.sale_ad.clone_from(sale_ad);
            // A complete server projection, not a delta: an empty vector
            // clears effects which expired since the previous update.
            world.status_effects.clone_from(status_effects);
            world.control = *control;
            true
        }
        S2cKind::AttrUpdate {
            strength,
            celerity,
            body,
            soul,
            base_pts,
            phys_atk,
            magic_atk,
            phys_def,
            magic_def,
            accuracy,
            dodge,
            life_max,
            mana_max,
            thew_max,
            fight_pts,
            live_pts,
            numen,
            fame,
            honor,
            rank,
            married,
            rota,
            partner,
            favor,
            master,
            prentice,
            attack_wu_xing,
            defend_wu_xing,
            fire_atk,
            lightning_atk,
            ice_atk,
            poison_atk,
            fire_def,
            lightning_def,
            ice_def,
            poison_def,
        } => {
            world.char.str_ = i64::from(*strength);
            world.char.cel = i64::from(*celerity);
            world.char.body = i64::from(*body);
            world.char.soul = i64::from(*soul);
            world.char.base_pts = i64::from(*base_pts);
            world.char.phys = [i64::from(*phys_atk), i64::from(*phys_def)];
            world.char.magic = [i64::from(*magic_atk), i64::from(*magic_def)];
            world.char.accuracy = i64::from(*accuracy);
            world.char.dodge = i64::from(*dodge);
            world.char.life[1] = i64::from(*life_max);
            world.char.mana[1] = i64::from(*mana_max);
            world.char.thew[1] = i64::from(*thew_max);
            world.char.fight_pts = i64::from(*fight_pts);
            world.char.live_pts = i64::from(*live_pts);
            world.char.numen = i64::from(*numen);
            world.char.fame = i64::from(*fame);
            world.char.honor = i64::from(*honor);
            world.char.rank = i64::from(*rank);
            world.char.married = *married;
            world.char.rota = rota.clone();
            world.char.partner = partner.clone();
            world.char.favor = i64::from(*favor);
            world.char.master = master.clone();
            world.char.prentice = prentice.clone();
            world.char.attack_wu_xing = *attack_wu_xing;
            world.char.defend_wu_xing = *defend_wu_xing;
            world.char.fire = [i64::from(*fire_atk), i64::from(*fire_def)];
            world.char.thunder = [i64::from(*lightning_atk), i64::from(*lightning_def)];
            world.char.ice = [i64::from(*ice_atk), i64::from(*ice_def)];
            world.char.poison = [i64::from(*poison_atk), i64::from(*poison_def)];
            true
        }
        S2cKind::MountAppearance(sprite) => {
            world.char.mount_sprite.clone_from(sprite);
            if let Some(mount) = world.char.mount_sprite.as_mut() {
                mount.extra = appearance_extra::refresh_own(&mount.extra, &world.equip);
            }
            true
        }
        S2cKind::Inventory {
            bag,
            quick_items,
            equip,
            craft,
            store,
            sale,
            cursor,
            gold,
            store_gold,
            item_gold,
            cloth_appearance,
            weapon_appearance,
        } => {
            world.bag = bag.clone();
            world.quick_items = quick_items.clone();
            world.equip = equip.clone();
            world.craft = craft.clone();
            world.store = store.clone();
            world.sale = sale.clone();
            world.cursor = cursor.clone();
            world.equipment_upgrade.inventory_changed();
            world.equipment_refine.inventory_changed();
            world.equipment_inlay.inventory_changed();
            world.equipment_recycle.inventory_changed();
            // Live ItemSlot.name is the protocol's canonical template key.
            // Rejoin it with the login catalogue so incremental inventory
            // events retain the same stable definition identity as SnapItem.
            hydrate_item_definition_ids(&mut world.bag, &world.item_defs);
            hydrate_item_definition_ids(&mut world.quick_items, &world.item_defs);
            hydrate_item_definition_ids(&mut world.equip, &world.item_defs);
            hydrate_item_definition_ids(&mut world.craft, &world.item_defs);
            hydrate_item_definition_ids(&mut world.store, &world.item_defs);
            hydrate_item_definition_ids(&mut world.sale, &world.item_defs);
            if let Some(cursor) = world.cursor.as_mut() {
                hydrate_item_definition_ids(std::slice::from_mut(cursor), &world.item_defs);
            }
            world.char.gold = *gold as i64;
            world.store_gold_known = true;
            world.store_gold = *store_gold as i64;
            world.item_gold = *item_gold as i64;
            let (cloth, weapon) = (*cloth_appearance, *weapon_appearance);
            let (c, w) = appearance_extra::own_classes(&world.equip, cloth, weapon);
            if let Some(sprite) = world.char.sprite.as_mut() {
                sprite.extra = appearance_extra::sprite_extra(cloth, weapon, c, w);
            }
            if let Some(mount) = world.char.mount_sprite.as_mut() {
                mount.extra = appearance_extra::refresh_own(&mount.extra, &world.equip);
            }
            true
        }
        S2cKind::CraftResult(result)
            if result.phase == CraftPhase::Confirm && matches!(result.action, 14 | 15) =>
        {
            // The 炼化/升华 cost confirm (or its refusal), asked once.
            world.craft_prompt = Some((result.action, result.ok, result.reason.clone()));
            true
        }
        S2cKind::CraftResult(result) if result.phase == CraftPhase::Confirm => {
            // The confirm is a prompt, not a craft state: the life-skill
            // window keeps its last result and the frame loop asks it once.
            world.enhance_prompt = Some(result.reason.clone());
            // 欧冶子 opened the box for 强化: offer 自动强化 too.
            world.auto_enhance.offer(&world.craft);
            true
        }
        S2cKind::CraftResult(result) => {
            world.craft_result_serial = world.craft_result_serial.wrapping_add(1);
            if result.phase == CraftPhase::Pending && result.ok {
                let serial = world
                    .craft_effect_start
                    .as_ref()
                    .map_or(1, |(serial, _)| serial.wrapping_add(1));
                world.craft_effect_start = Some((serial, result.clone()));
            }
            world.equipment_workshop.observe_craft_result(result);
            world.craft_result = Some(result.clone());
            world.char.gold = result.gold as i64;
            world.char.numen = i64::from(result.numen);
            true
        }
        S2cKind::GoldUpdate { gold, store_gold } => {
            world.char.gold = *gold as i64;
            world.store_gold_known = true;
            world.store_gold = *store_gold as i64;
            true
        }
        S2cKind::MapPkMode { map_id, pk_mode } => {
            if *map_id != world.char.map || world.map_pk_mode == *pk_mode {
                return false;
            }
            world.map_pk_mode = *pk_mode;
            true
        }
        S2cKind::PkUpdate { pk, honor, fame } => {
            world.char.pk_mode = (*pk).clamp(0, 2) as u8;
            world.char.honor = i64::from(*honor);
            world.char.fame = i64::from(*fame);
            true
        }
        S2cKind::SkillList {
            skills,
            quick_skill_ids,
        } => {
            world.skills = skills.clone();
            world.quick_skill_ids = quick_skill_ids.clone();
            true
        }
        S2cKind::NpcVisibility(entities) => {
            let mut entities = entities.clone();
            for entity in &mut entities {
                if let Some(existing) = world
                    .entities
                    .iter()
                    .find(|existing| existing.id == entity.id)
                {
                    preserve_transport_only_entity_state(existing, entity);
                }
            }
            world.entities = entities;
            crate::motion_application::retain_known(world);
            hydrate_entity_visuals(&mut world.entities, &world.entity_visuals);
            true
        }
        S2cKind::NpcChanged(entity) => {
            let mut entity = entity.clone();
            let previous_kind = world
                .entities
                .iter()
                .find(|existing| existing.id == entity.id)
                .map(|existing| existing.kind.clone());
            hydrate_entity_visual(&mut entity, &world.entity_visuals, previous_kind.as_deref());
            upsert_entity(world, entity);
            true
        }
        S2cKind::NpcDespawned(id) => {
            let old_len = world.entities.len();
            world.entities.retain(|entity| entity.id != *id);
            if world
                .combat
                .as_ref()
                .is_some_and(|combat| combat.target_id == *id)
            {
                world.combat = None;
            }
            crate::motion_application::retain_known(world);
            world.entities.len() != old_len
        }
        S2cKind::NpcUpdate { id, hp } => {
            update_entity(world, id, |entity| {
                entity.hp = i64::from(*hp);
            });
            if *hp <= 0
                && world
                    .combat
                    .as_ref()
                    .is_some_and(|combat| combat.target_id == *id)
            {
                world.combat = None;
            }
            true
        }
        S2cKind::NpcDied { id, .. } => {
            update_entity(world, id, |entity| {
                entity.hp = 0;
                entity.state = 8;
            });
            if world
                .combat
                .as_ref()
                .is_some_and(|combat| combat.target_id == *id)
            {
                world.combat = None;
            }
            true
        }
        S2cKind::FloorItem { entity, appeared } => {
            if *appeared {
                let mut entity = entity.clone();
                hydrate_floor_item_visuals(std::slice::from_mut(&mut entity), &world.item_defs);
                upsert_entity(world, entity);
                true
            } else {
                let old_len = world.entities.len();
                world.entities.retain(|candidate| candidate.id != entity.id);
                world.entities.len() != old_len
            }
        }
        S2cKind::PlayerRun { id, .. } => {
            update_entity(world, id, |entity| {
                // The source remote client runs a local path from its current
                // Mpc position. A Run packet is not an authoritative teleport
                // or a straight-line position update; presentation resolves
                // the typed path independently and fails closed if it cannot.
                // Facing also comes from the first waypoint, not a diagonal
                // toward the raw destination across unknown obstacles.
                entity.appearance_action = 0;
            });
            true
        }
        S2cKind::PlayerStand {
            id,
            x,
            y,
            direction,
            appearance_action,
            contact_name: _,
        } => {
            update_entity(world, id, |entity| {
                entity.x = i64::from(*x);
                entity.y = i64::from(*y);
                entity.direction = i64::from(*direction);
                // The source Mpc keeps its mount across DoStand and picks
                // the mounted standing action from that retained appearance.
                entity.state = if matches!(entity.state, 4 | 5) { 4 } else { 1 };
                entity.appearance_action = *appearance_action;
            });
            true
        }
        S2cKind::PlayerJump(jump) => crate::jump::apply(world, jump),
        S2cKind::PlayerSit { id } => {
            update_entity(world, id, |entity| {
                entity.state = 3;
                entity.appearance_action = 0;
            });
            true
        }
        S2cKind::DialogueNode(convo) => {
            world.convo = convo.clone();
            true
        }
        S2cKind::Chat(line) => {
            if !line.from.is_empty() && world.blocked.iter().any(|entry| entry.name == line.from) {
                return false;
            }
            world.equipment_workshop.observe_system_line(&line.text);
            crate::social_lines::push_line(world, line.clone());
            true
        }
        S2cKind::TaskSnapshot(snapshot) => {
            world.quests.clone_from(&snapshot.quests);
            world.task_variables.clone_from(&snapshot.variables);
            world.task_completion_counts = Some(snapshot.completion_counts.clone());
            let taken = world
                .quests
                .iter()
                .map(|quest| quest.title.as_str())
                .collect::<std::collections::HashSet<_>>();
            for row in &mut world.task_query {
                row.taken = taken.contains(row.task.as_str());
            }
            true
        }
        S2cKind::ShopList(shop) => {
            world.shop = Some(shop.clone());
            true
        }
        S2cKind::ShopResult(result) => {
            world.last_shop_result = Some(result.clone());
            world.char.gold = result.gold as i64;
            world.store_gold_known = true;
            world.store_gold = result.store_gold as i64;
            world.item_gold = result.item_gold as i64;
            if let Some(shop) = world.shop.as_mut() {
                shop.last_result = Some(result.clone());
            }
            true
        }
        S2cKind::VendingView(vending) => {
            let mut hydrated = vending.clone();
            for listing in &mut hydrated.listings {
                hydrate_item_definition_ids(
                    std::slice::from_mut(&mut listing.item),
                    &world.item_defs,
                );
            }
            world.vending = Some(hydrated);
            true
        }
        S2cKind::VendingResult(result) => {
            world.char.gold = result.gold as i64;
            world.on_sale = result.on_sale;
            world.sale_ad.clone_from(&result.advertisement);
            if let Some(vending) = world.vending.as_mut() {
                if result.ok && result.command == VendingCommand::Buy {
                    if let Some(listing) = vending
                        .listings
                        .iter_mut()
                        .find(|listing| listing.slot == result.slot)
                    {
                        listing.item.qty -= i64::from(result.quantity);
                    }
                    vending.listings.retain(|listing| listing.item.qty > 0);
                }
                vending.last_result = Some(result.clone());
            }
            true
        }
        S2cKind::VendingWords(snapshot) => {
            world.vending_words = Some(snapshot.clone());
            true
        }
        S2cKind::EquipmentUpgrade(reply) => {
            xlqy_core::equipment_workshop::receive_upgrade_reply(world, reply.clone())
        }
        S2cKind::EquipmentRefine(snapshot) => world.equipment_refine.receive(snapshot.clone()),
        S2cKind::EquipmentInlay(snapshot) => world.equipment_inlay.receive(snapshot.clone()),
        S2cKind::EquipmentRecycle(snapshot) => world.equipment_recycle.receive(snapshot.clone()),
        S2cKind::TeamUpdate { team, userdata } => {
            world.team = team.clone();
            world.team.is_leader =
                !world.team.leader.is_empty() && world.team.leader == world.char.name;
            if !team.members.is_empty() {
                world.pending_team_invitation = None;
            }
            if let Some(userdata) = userdata {
                world.userdata = userdata.clone();
                hydrate_userdata_definition_ids(&mut world.userdata, &world.item_defs);
            }
            true
        }
        S2cKind::TeamInvitation { leader, active } => {
            world.pending_team_invitation = active.then(|| TeamInvitation {
                leader: leader.clone(),
            });
            true
        }
        S2cKind::TeamApplication { applicant, active } => {
            let blocked = world.blocked.iter().any(|entry| entry.name == *applicant);
            world.pending_team_application = (*active && !blocked).then(|| TeamApplication {
                applicant: applicant.clone(),
            });
            true
        }
        S2cKind::FriendList(friends) => {
            let unread = world
                .friends
                .iter()
                .map(|friend| (friend.name.as_str(), friend.unread))
                .collect::<std::collections::HashMap<_, _>>();
            world.friends = friends
                .iter()
                .cloned()
                .map(|mut friend| {
                    friend.unread = unread.get(friend.name.as_str()).copied().unwrap_or(false);
                    friend
                })
                .collect();
            true
        }
        S2cKind::FriendProfile(profile) => {
            world.userdata = profile.clone();
            hydrate_userdata_definition_ids(&mut world.userdata, &world.item_defs);
            true
        }
        S2cKind::FriendInvitation { requester, active } => {
            world.pending_friend_invitation = active.then(|| FriendInvitation {
                requester: requester.clone(),
            });
            true
        }
        S2cKind::FriendRelations { enemies, blocked } => {
            world.enemies = enemies.clone();
            world.blocked = blocked.clone();
            true
        }
        S2cKind::TradeInvitation(invitation) => {
            world.pending_trade_invitation = Some(invitation.clone());
            true
        }
        S2cKind::TradeState(trade) => {
            world.trade = trade.clone();
            hydrate_item_definition_ids(&mut world.trade.mine.items, &world.item_defs);
            hydrate_item_definition_ids(&mut world.trade.theirs.items, &world.item_defs);
            world.pending_trade_invitation = None;
            true
        }
        S2cKind::GuildInfo(guild) => {
            if guild.scope == GuildViewScope::Other {
                world.inspected_guild = Some(guild.clone());
            } else {
                let local_title = guild
                    .members
                    .iter()
                    .find(|member| member.name == world.char.name)
                    .map(|member| member.title.clone())
                    .unwrap_or_default();
                let pending_invitation = world.guild.pending_invitation.take();
                let pending_applications = std::mem::take(&mut world.guild.pending_applications);
                let last_command_result = world.guild.last_command_result.take();
                world.guild = guild.clone();
                world.guild.pending_invitation = pending_invitation;
                world.guild.pending_applications = pending_applications;
                world.guild.last_command_result = last_command_result;
                world.char.guild_name.clone_from(&world.guild.name);
                world.char.guild_title = local_title;
            }
            true
        }
        S2cKind::GuildUpdate {
            name,
            level,
            exp,
            fame,
            money,
            member_count,
        } => {
            if world.char.guild_name != *name {
                world.char.guild_title.clear();
            }
            world.guild.name.clone_from(name);
            world.char.guild_name.clone_from(name);
            world.guild.level = *level;
            world.guild.exp = *exp;
            world.guild.fame = *fame;
            world.guild.money = *money;
            world.guild.member_count = *member_count;
            true
        }
        S2cKind::GuildMemberDelta {
            guild_name,
            revision,
            kind,
            member,
            member_name,
        } => {
            if world.guild.name != *guild_name || *revision <= world.guild.revision {
                return false;
            }
            match kind {
                GuildMemberDeltaKind::Upsert => {
                    let Some(member) = member else {
                        return false;
                    };
                    if member.name == world.char.name {
                        world.char.guild_name.clone_from(guild_name);
                        world.char.guild_title.clone_from(&member.title);
                    }
                    if let Some(existing) = world
                        .guild
                        .members
                        .iter_mut()
                        .find(|existing| existing.name == member.name)
                    {
                        *existing = member.clone();
                    } else {
                        world.guild.members.push(member.clone());
                    }
                }
                GuildMemberDeltaKind::Remove => {
                    if *member_name == world.char.name {
                        world.char.guild_name.clear();
                        world.char.guild_title.clear();
                    }
                    world
                        .guild
                        .members
                        .retain(|member| member.name != *member_name);
                }
            }
            world.guild.revision = *revision;
            world.guild.member_count = world.guild.members.len() as i64;
            true
        }
        S2cKind::GuildNoticeDelta {
            guild_name,
            revision,
            kind,
            notice,
            notice_id,
        } => {
            if world.guild.name != *guild_name || *revision <= world.guild.revision {
                return false;
            }
            match kind {
                GuildNoticeDeltaKind::Upsert => {
                    let Some(notice) = notice else {
                        return false;
                    };
                    if let Some(existing) = world
                        .guild
                        .notices
                        .iter_mut()
                        .find(|existing| existing.id == notice.id)
                    {
                        *existing = notice.clone();
                    } else {
                        world.guild.notices.push(notice.clone());
                    }
                }
                GuildNoticeDeltaKind::Remove => {
                    world.guild.notices.retain(|notice| notice.id != *notice_id);
                }
            }
            world.guild.revision = *revision;
            true
        }
        S2cKind::GuildInvitation(invitation) => {
            world.guild.pending_invitation = Some(invitation.clone());
            true
        }
        S2cKind::GuildApplication(application) => {
            if let Some(existing) = world
                .guild
                .pending_applications
                .iter_mut()
                .find(|existing| existing.request_id == application.request_id)
            {
                *existing = application.clone();
            } else {
                world.guild.pending_applications.push(application.clone());
            }
            true
        }
        S2cKind::GuildCommandResult(result) => {
            if result.ok && result.operation == GuildOperation::DecideInvitation {
                world.guild.pending_invitation = None;
            }
            if result.ok && result.operation == GuildOperation::DecideApplication {
                // The UI presents applications in authoritative arrival order
                // and can decide only the first visible capability. A
                // successful correlated decision consumes that capability so
                // the modal cannot reappear after the server accepted it.
                if !world.guild.pending_applications.is_empty() {
                    world.guild.pending_applications.remove(0);
                }
            }
            world.guild.last_command_result = Some(result.clone());
            true
        }
        S2cKind::MoveResult { x, y, accepted } => {
            if *accepted {
                false
            } else {
                world.char.x = i64::from(*x);
                world.char.y = i64::from(*y);
                true
            }
        }
        S2cKind::MoveAck(ack) => match ack.kind {
            MoveAckKind::Ack | MoveAckKind::Stale => false,
            MoveAckKind::Correction | MoveAckKind::Resync | MoveAckKind::Rejected => {
                world.char.x = i64::from(ack.position.x);
                world.char.y = i64::from(ack.position.y);
                true
            }
        },
        S2cKind::EntityMovement(movement) => {
            update_entity(world, &movement.entity_id, |entity| {
                entity.x = i64::from(movement.to.x);
                entity.y = i64::from(movement.to.y);
                entity.direction = i64::from(movement.direction);
                entity.state = match movement.kind {
                    EntityMoveKind::Start | EntityMoveKind::Checkpoint => 2,
                    EntityMoveKind::Stop => 1,
                    EntityMoveKind::Teleport => entity.state,
                    EntityMoveKind::Despawn => 8,
                };
            });
            true
        }
        S2cKind::ActorMotionPlan(plan) => crate::motion_application::apply_plan(world, plan),
        S2cKind::ActorRunReaffirmed(event) => {
            crate::motion_application::apply_reaffirm(world, event)
        }
        S2cKind::ActorMotionStopped(stopped) => {
            crate::motion_application::apply_stop(world, stopped)
        }
        S2cKind::ActionResult(result) if result.result == p::ActionResult::Rejected.0 => {
            if result.kind == p::ActionKind::Interact.0 {
                xlqy_core::action_feedback::record_interaction_rejection(
                    world,
                    &result.actor_id,
                    &result.skill_id,
                    &result.ability,
                    &result.reason,
                )
            } else {
                xlqy_core::action_feedback::record_rejection(
                    world,
                    &result.actor_id,
                    &result.reason,
                )
            }
        }
        S2cKind::ActionResult(result)
            if result.kind == p::ActionKind::BasicAttack.0
                && result.result != p::ActionResult::Rejected.0 =>
        {
            let Some(target) = world
                .entities
                .iter()
                .find(|entity| entity.id == result.target_id)
            else {
                if world
                    .combat
                    .as_ref()
                    .is_some_and(|combat| combat.target_id == result.target_id)
                {
                    world.combat = None;
                }
                return false;
            };
            if result.target_life <= 0
                || target.state == 8
                || target.kind == "corpse"
                || (target.kind == "enemy" && target.hp_max > 0 && target.hp <= 0)
            {
                world.combat = None;
                return true;
            }
            world.combat = Some(Combat {
                target_id: result.target_id.clone(),
                name: target.name.clone(),
                hp: i64::from(result.target_life.max(0)),
            });
            true
        }
        _ => false,
    }
}

fn direction_from_delta(dx: i32, dy: i32) -> i64 {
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

#[cfg(test)]
#[path = "treasure_readiness/mod.rs"]
mod treasure_readiness;

#[cfg(test)]
#[path = "corpse_fade_sprite_tests.rs"]
mod corpse_fade_sprite_tests;

#[cfg(test)]
#[path = "decode/team_application_tests.rs"]
mod team_application_tests;

#[cfg(test)]
#[path = "decode/task_log_tests.rs"]
mod task_log_tests;

#[cfg(test)]
#[path = "decode_tests.rs"]
mod tests;
