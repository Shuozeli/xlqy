use super::control_timers;
use super::enum_maps::*;
use super::item_instance::item_instance_from_slot;
use super::motion_kinds::LobbyCharacter;
use super::player_overlay::hydrate_player_overlay_metadata;
use super::snapshot_social::conv_vec;
use crate::appearance_extra;
use crate::proto::wrapper::xlqy3::proto as p;
use xlqy_core::world::*;

pub(crate) fn sprite(o: Option<p::SnapSprite>) -> Option<Sprite> {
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

pub(super) fn entity(e: p::SnapEntity) -> Entity {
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
        pet_species: s(e.pet_species()),
        transmog_skin: s(e.transmog_skin()),
        wu_xing: source_wu_xing(e.element()),
        on_sale: e.on_sale(),
        sale_ad: s(e.sale_ad()),
        hidden: e.hidden(),
        sprite: sprite(e.sprite()),
        item_definition_id: String::new(),
        item_icon: String::new(),
    }
}

pub(super) fn floor_item_entity(item: p::FloorItemView) -> Entity {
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

pub(super) fn profession_label(v: u8) -> String {
    match v {
        1 => "释家",
        2 => "道家",
        3 => "儒家",
        _ => "",
    }
    .to_string()
}

pub(super) fn source_creation_profession(v: p::Profession) -> Option<u16> {
    match v {
        // Semantic network values map back to the selected source's creation
        // screen order: 武士, 法师, 道士.
        p::Profession::Buddhist => Some(0),
        p::Profession::Scholar => Some(1),
        p::Profession::Taoist => Some(2),
        _ => None,
    }
}

pub(super) fn source_creation_gender(v: p::Gender) -> Option<u16> {
    match v {
        p::Gender::Male => Some(0),
        p::Gender::Female => Some(1),
        _ => None,
    }
}

pub(super) fn lobby_character(character: p::CharBrief<'_>) -> Result<LobbyCharacter, String> {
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

pub(super) fn entity_kind_label(v: u8) -> String {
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

pub(super) fn entity_from_npc_view(n: p::NpcView) -> Entity {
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
                appearance_extra::sprite_extra_tinted(cloth, weapon, c, w, n.aura_tint())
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
        pet_species: s(n.pet_species()),
        transmog_skin: s(n.transmog_skin()),
        wu_xing: source_wu_xing(n.element()),
        on_sale: n.on_sale(),
        sale_ad: s(n.sale_ad()),
        hidden: n.hidden(),
        sprite: crate::mount_appearance::player_sprite(n, player_sprite),
        item_definition_id: String::new(),
        item_icon: String::new(),
    }
}

pub(super) fn entity_visual(v: p::SnapEntityVisual) -> Option<(String, Sprite)> {
    let kind = entity_kind_label(v.entity_kind().0);
    let chr_file = s(v.chr_file());
    let sprite = sprite(v.sprite())?;
    if kind.is_empty() || chr_file.is_empty() {
        return None;
    }
    Some((entity_visual_key(&kind, &chr_file), sprite))
}

pub(super) fn sparse_items_from_slots(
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
