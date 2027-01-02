//! `S2cWorldSnapshot` / `S2cHeartbeat` encoders for the fbs client (xlqy-bevy).
//!
//! World snapshots are initial/resync baselines. Steady-state liveness uses
//! `S2cHeartbeat`; gameplay changes should flow through typed domain events.
//!
//! Lives in the server crate (not shared) so it can read the authoritative world
//! catalogues (`world.items` / `world.skills`) directly when filling the static
//! item/skill definition tables. Mirrors `xlqy-bevy/crates/wire::decode`.

use flatbuffers::{FlatBufferBuilder, WIPOffset};
use xlqy3_shared::models::{EntityKind, Gender, NpcView, PlayerState, Profession, S2cMsg};
use xlqy3_shared::proto::wrapper::xlqy3::proto as snap;
use xlqy3_shared::proto::wrapper::xlqy3::proto::{AnyS2c, S2cWrapper, S2cWrapperArgs};

fn snap_prof_label(p: Profession) -> &'static str {
    p.display_name()
}

fn snap_skill_page(source_kind: i32) -> i32 {
    if (1..=4).contains(&source_kind) {
        source_kind - 1
    } else {
        -1
    }
}

fn snap_ascension_class(value: xlqy3_shared::models::AscClass) -> snap::AscensionClass {
    match value {
        xlqy3_shared::models::AscClass::Mortal => snap::AscensionClass::Mortal,
        xlqy3_shared::models::AscClass::First => snap::AscensionClass::First,
        xlqy3_shared::models::AscClass::Second => snap::AscensionClass::Second,
        xlqy3_shared::models::AscClass::Third => snap::AscensionClass::Third,
        xlqy3_shared::models::AscClass::Fourth => snap::AscensionClass::Fourth,
        xlqy3_shared::models::AscClass::Fifth => snap::AscensionClass::Fifth,
    }
}

fn build_mount_sprite<'a>(
    b: &mut FlatBufferBuilder<'a>,
    mounts: Option<&crate::mount_render::MountRenderer>,
    profession: Profession,
    gender: Gender,
    mount_id: u8,
    cloth_appearance: u16,
    weapon_appearance: u16,
    effects: (u8, u8, u8),
) -> Option<WIPOffset<snap::SnapSprite<'a>>> {
    let descriptor = mounts?.descriptor(
        profession,
        gender,
        mount_id,
        cloth_appearance,
        weapon_appearance,
    )?;
    let frame_base = b.create_string(&descriptor.frame_base);
    let extra = b.create_string(&appearance_extra::appearance_extra(
        descriptor.cloth_appearance,
        descriptor.weapon_appearance,
        effects,
    ));
    let mut action_offsets = Vec::with_capacity(2);
    for (name, frame_ms, label_offsets) in [
        (
            "骑站",
            crate::mount_render::stand_frame_ms(),
            &descriptor.stand_first_frame_offset_y_by_direction,
        ),
        (
            xlqy3_shared::tr!("骑行"),
            crate::mount_render::run_frame_ms(),
            &descriptor.run_first_frame_offset_y_by_direction,
        ),
    ] {
        let name = b.create_string(name);
        // Rider 衣服 OffsetY in composite coordinates: the overhead name and
        // 帮派 labels follow the rider, not the composite canvas top.
        let label_offsets = b.create_vector(label_offsets);
        action_offsets.push(snap::SnapSpriteAction::create(
            b,
            &snap::SnapSpriteActionArgs {
                name: Some(name),
                frames: descriptor.frames_per_direction as i32,
                frame_ms: frame_ms as i32,
                first_frame_offset_y_by_direction: Some(label_offsets),
                ..Default::default()
            },
        ));
    }
    let actions = b.create_vector(&action_offsets);
    Some(snap::SnapSprite::create(
        b,
        &snap::SnapSpriteArgs {
            frame_base: Some(frame_base),
            fw: descriptor.frame_width as f32,
            fh: descriptor.frame_height as f32,
            dirs: descriptor.directions as i32,
            frames: descriptor.frames_per_direction as i32,
            cx: descriptor.center_x as f32,
            cy: descriptor.center_y as f32,
            frame_ms: crate::mount_render::stand_frame_ms() as i32,
            extra: Some(extra),
            actions: Some(actions),
            ..Default::default()
        },
    ))
}

mod appearance_extra;
pub(crate) mod sprite_catalogue;
use sprite_catalogue::*;
pub(crate) use sprite_catalogue::{
    initial as initial_sprite_catalogue, load as load_sprite_catalogue, ActorSpriteCatalogue,
};

fn entity_visual_catalogue(
    sprites: &ActorSpriteCatalogue,
    npc_templates: &std::collections::HashMap<
        String,
        std::sync::Arc<xlqy3_shared::models::NpcTemplate>,
    >,
    skills: &crate::skills::SkillCatalogue,
    script_hostile_npcs: &std::collections::BTreeSet<String>,
) -> std::collections::BTreeMap<(u8, String), SpriteDesc> {
    let mut visuals = std::collections::BTreeMap::new();
    // Sorted by id: the first template of a (kind, CHR) pair wins, and the
    // content-hashed catalogue must not depend on HashMap order.
    let mut sorted_templates: Vec<_> = npc_templates.iter().collect();
    sorted_templates.sort_unstable_by(|left, right| left.0.cmp(right.0));
    for (_, template) in &sorted_templates {
        if template.chr_file.trim().is_empty() {
            continue;
        }
        let kind = snap_entity_kind(template.entity_kind);
        let Some(sprite) = sprites.resolve(kind, &template.name, &template.chr_file) else {
            continue;
        };
        let chr_file = sprite_chr_key(&template.chr_file)
            .strip_prefix("chr:")
            .expect("sprite CHR keys carry their namespace")
            .to_string();
        visuals
            .entry((template.entity_kind as u8, chr_file))
            .or_insert(sprite);
    }
    // A script `NpcAttack` converts a talk NPC into an `Enemy` in place
    // (`World::activate_script_npc_attack`), and the client then looks the
    // visual up by the new kind. Publish the same CHR/sprite descriptors under
    // the enemy kind for every template such a script can name. Real enemy
    // templates were inserted above and keep precedence.
    for (_, template) in &sorted_templates {
        if template.entity_kind == EntityKind::Enemy
            || template.chr_file.trim().is_empty()
            || !script_hostile_npcs.contains(&template.name)
        {
            continue;
        }
        let kind = snap_entity_kind(template.entity_kind);
        let Some(sprite) = sprites.resolve(kind, &template.name, &template.chr_file) else {
            continue;
        };
        let chr_file = sprite_chr_key(&template.chr_file)
            .strip_prefix("chr:")
            .expect("sprite CHR keys carry their namespace")
            .to_string();
        visuals
            .entry((EntityKind::Enemy as u8, chr_file))
            .or_insert(sprite);
    }
    // Equipped pets and source summons are runtime-owned entities rather than
    // rows in the NPC template catalogue. Their full world snapshot can carry
    // an inline sprite, but subsequent EnterMap/NpcSpawned packets deliberately
    // rely on this one-shot visual registry. Publish every extracted
    // supplemental CHR for both owned kinds so a cross-map pet never degrades
    // to the client's 18x18 fallback square.
    for (chr_key, sprite) in sprites.supplemental() {
        let Some(chr_file) = chr_key.strip_prefix("chr:") else {
            continue;
        };
        for entity_kind in [EntityKind::Pet, EntityKind::Summon] {
            visuals
                .entry((entity_kind as u8, chr_file.to_string()))
                .or_insert_with(|| sprite.clone());
        }
    }
    // Learned source summons are not map templates and some of their CHRs are
    // evidence-backed aliases into the enemy manifest rather than standalone
    // rows in summons/manifest.json. Publish those resolved identities in the
    // one-shot catalogue or the later summon spawn can only render as a dot.
    for skill in skills.by_id.values() {
        for level in &skill.levels {
            let Some(chr_file) = crate::summons::player_skill_chr(skill, level) else {
                continue;
            };
            let Some(sprite) = sprites.resolve("summon", "", &chr_file) else {
                continue;
            };
            let normalized_chr = sprite_chr_key(&chr_file)
                .strip_prefix("chr:")
                .expect("sprite CHR keys carry their namespace")
                .to_string();
            visuals
                .entry((EntityKind::Summon as u8, normalized_chr))
                .or_insert(sprite);
        }
    }
    visuals
}

/// Test seam: does the production one-shot visual registry (built exactly as
/// the login catalogue builds it) carry an entry for `(kind, chr_file)`?
#[cfg(test)]
pub(crate) fn production_entity_visual_resolves(
    data: &std::path::Path,
    kind: EntityKind,
    chr_file: &str,
) -> bool {
    let templates = crate::world::load_npc_templates(data)
        .expect("production NPC templates")
        .into_iter()
        .map(|(id, template)| (id, std::sync::Arc::new(template)))
        .collect();
    let skills = crate::skills::SkillCatalogue::load(data);
    let task_ir = crate::task_ir::TaskIrCatalogue::load(data).expect("task IR");
    let sprites = sprite_catalogue::load(data).expect("production sprites");
    let visuals = entity_visual_catalogue(
        &sprites,
        &templates,
        &skills,
        &task_ir.script_npc_attack_targets(),
    );
    let chr_file = sprite_chr_key(chr_file)
        .strip_prefix("chr:")
        .expect("sprite CHR keys carry their namespace")
        .to_string();
    visuals.contains_key(&(kind as u8, chr_file))
}

/// EntityKind → the client's `kind` string (it branches on "enemy"/"npc").
fn snap_entity_kind(k: EntityKind) -> &'static str {
    match k {
        EntityKind::Player => "player",
        EntityKind::FriendlyNpc => "npc",
        EntityKind::TaskObject => "task",
        EntityKind::Enemy => "enemy",
        EntityKind::Pet => "pet",
        EntityKind::Summon => "summon",
        EntityKind::Unspecified => "",
    }
}

/// Build a sparse `[SnapItem]` vector (empty slots skipped; each item carries its
/// slot index `i`) for a bag/equip container.
fn build_snap_items<'a>(
    b: &mut FlatBufferBuilder<'a>,
    slots: &xlqy3_shared::slot_pages::SlotPages,
    items: &crate::items::ItemCatalogue,
) -> WIPOffset<flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<snap::SnapItem<'a>>>> {
    let mut offs = Vec::new();
    for (i, s) in slots.iter().enumerate() {
        if let Some(it) = s {
            let nm = b.create_string(&it.name);
            let pet_name = b.create_string(&it.pet_name);
            let definition_id = items
                .definition(&it.name)
                .map(|definition| b.create_string(&definition.id));
            let (spring_heal, spring_interval) = xlqy3_shared::encode::spring_heal_fields(it);
            let inlay_stacks = (!it.inlay_stacks.is_empty())
                .then(|| xlqy3_shared::equipment_refine::build_inlay_stacks(b, &it.inlay_stacks));
            let refine_lines = (!it.refine_lines.is_empty())
                .then(|| xlqy3_shared::equipment_refine::build_refine_lines(b, &it.refine_lines));
            let v3_innate_affixes = (!it.innate_affixes.is_empty()).then(|| {
                let strs: Vec<_> = it
                    .innate_affixes
                    .iter()
                    .map(|affix| b.create_string(&affix.line()))
                    .collect();
                b.create_vector(&strs)
            });
            let v3_enchant_label = (!it.v3_enchant_label.is_empty())
                .then(|| b.create_string(&it.v3_enchant_label));
            offs.push(snap::SnapItem::create(
                b,
                &snap::SnapItemArgs {
                    discard_guard: it.discard_guard(),
                    i: i as i32,
                    name: Some(nm),
                    definition_id,
                    qty: it.quantity as i32,
                    enchant: it.enchant as i32,
                    wear: it.wear,
                    wear_max: it.wear_max,
                    bound: it.bound,
                    quality: it.quality,
                    item_class: it.item_class,
                    wu_xing: snap::WuXing(it.wu_xing as u8),
                    appearance_flags: it.appearance_flags,
                    gem_count: it.gem_count,
                    pet_name: Some(pet_name),
                    pet_level: it.pet_level,
                    pet_exp: it.pet_exp,
                    pet_life: it.pet_life,
                    pet_faith: it.pet_faith,
                    sale_price: it.sale_price,
                    inlay_stacks,
                    refine_lines,
                    // The 灵泉值 pool is retired; the timed buff replaces it.
                    pet_spring: 0,
                    pet_aptitude: it.pet_aptitude,
                    mount_tier: it.mount_tier,
                    expires_at_day: it.expires_at_day,
                    pet_spring_expires_day: it.pet_spring_expires_day,
                    pet_spring_heal: spring_heal,
                    pet_spring_interval_secs: spring_interval,
                    v3_innate_affixes,
                    v3_enchant_label,
                    v3_enchant_remaining_secs: it.v3_enchant_remaining_secs,
                    // Equipment, mounts and pets; gems come right after them.
                    equippable: it.kind <= crate::items::SOURCE_EQUIPMENT_KIND_MAX,
                    equip_slot: it.kind as i32,
                    // kinds >= 11 are consumables (matches the JSON text_ui path)
                    // 符纸-kind (13) items are not usable (ITEM-02,
                    // KmEquip::UseItem Equip.cpp:626-678).
                    usable: (it.kind as i32) >= 11 && it.kind as i32 != 13,
                    ..Default::default()
                },
            ));
        }
    }
    b.create_vector(&offs)
}

/// Minimal projection of the active dialogue for the snapshot's convo overlay.
pub struct SnapConvoInput {
    pub speaker: String,
    pub text: String,
    pub options: Vec<String>,
}

/// Project an active `S2cMsg::DialogueNode` into the snapshot convo overlay
/// (the client shows speaker/text + choice buttons; empty options = 继续).
pub fn dialogue_convo(msg: &S2cMsg) -> Option<SnapConvoInput> {
    match msg {
        S2cMsg::DialogueNode {
            speaker,
            text,
            choices,
            ..
        } => Some(SnapConvoInput {
            speaker: speaker.clone(),
            text: text.clone(),
            options: choices.iter().map(|c| c.label.clone()).collect(),
        }),
        _ => None,
    }
}

/// Build a full `S2cWorldSnapshot` frame from the authoritative `PlayerState`,
/// the player-visible `npcs` (from `world.visible_entities_at(...)`), and the
/// active dialogue projection (if any). This is an initial/resync baseline, not a
/// periodic replacement frame.
pub fn encode_world_snapshot(
    player: &PlayerState,
    npcs: &[NpcView],
    convo_in: Option<&SnapConvoInput>,
    data: &crate::world::GameData,
    portals: &[xlqy3_shared::models::MapPortalView],
) -> Vec<u8> {
    let items = &data.items;
    let mut b = FlatBufferBuilder::with_capacity(4096);

    // ── char ──
    let name = b.create_string(&player.name);
    let prof = b.create_string(snap_prof_label(player.profession));
    let partner = b.create_string(&player.partner);
    let master = b.create_string(&player.master);
    let flower = b.create_string(&player.flower);
    let prentice = b.create_string(&player.prentice);
    let cmap = b.create_string(xlqy3_shared::map_key::base_map_name(&player.map));
    let guild_name = b.create_string(&player.guild_name);
    let guild_title = b.create_string(&player.guild_title);
    let active_title = b.create_string(&player.active_title);
    // A6c: player paper-doll sprite (composited by the /player/{variant} endpoint).
    let variant = {
        let p = match player.profession {
            Profession::Taoist => "taoist",
            Profession::Scholar => "mage",
            _ => "warrior", // Buddhist / 散人
        };
        let g = match player.gender {
            xlqy3_shared::models::Gender::Female => "female",
            _ => "male",
        };
        format!("{p}-{g}")
    };
    let pfb = b.create_string(&format!("player/{variant}"));
    let pextra = b.create_string(&appearance_extra::appearance_extra(
        player.cloth_appearance,
        player.weapon_appearance,
        (player.cloth_class, player.weapon_class, player.cosmetics.aura_tint),
    ));
    let player_metadata = data.sprites.player_metadata(&variant);
    let mut player_action_offsets = Vec::with_capacity(player_metadata.actions.len());
    for (action_name, frames, frame_ms) in &player_metadata.actions {
        let action_name = b.create_string(action_name);
        player_action_offsets.push(snap::SnapSpriteAction::create(
            &mut b,
            &snap::SnapSpriteActionArgs {
                name: Some(action_name),
                frames: *frames,
                frame_ms: *frame_ms,
                ..Default::default()
            },
        ));
    }
    let player_actions = b.create_vector(&player_action_offsets);
    let player_offsets = b.create_vector(&player_metadata.first_frame_offset_y_by_direction);
    let char_sprite = snap::SnapSprite::create(
        &mut b,
        &snap::SnapSpriteArgs {
            frame_base: Some(pfb),
            fw: 320.0,
            fh: 240.0,
            dirs: 8,
            frames: 10,
            cx: 159.0,
            cy: player_metadata.center_y,
            frame_ms: 160,
            extra: Some(pextra),
            actions: Some(player_actions),
            first_frame_offset_y_by_direction: Some(player_offsets),
            ..Default::default()
        },
    );
    // Keep equipped mount descriptor in baseline even while on foot.
    let mount_sprite = build_mount_sprite(
        &mut b,
        data.mount_render.as_deref(),
        player.profession,
        player.gender,
        player.mount_id,
        player.cloth_appearance,
        player.weapon_appearance,
        (player.cloth_class, player.weapon_class, player.cosmetics.aura_tint),
    );
    let ch = snap::SnapChar::create(
        &mut b,
        &snap::SnapCharArgs {
            name: Some(name),
            prof: Some(prof),
            level: player.level as i32,
            portrait: player.portrait as i32,
            sprite: Some(char_sprite),
            mount_sprite,
            gender: snap::Gender(match player.gender {
                xlqy3_shared::models::Gender::Male => 1,
                xlqy3_shared::models::Gender::Female => 2,
            }),
            exp: player.exp as i32,
            numen: player.numen,
            fame: player.fame,
            honor: player.honor_v2,
            rank: player.rank,
            asc_class: snap_ascension_class(player.asc_class),
            married: player.married,
            rota: Some(flower), // 花名 (fbs field is named `rota`)
            partner: Some(partner),
            favor: player.favor,
            master: Some(master),
            prentice: Some(prentice),
            attack_wu_xing: snap::WuXing(player.wu_xing_atk as u8),
            defend_wu_xing: snap::WuXing(player.wu_xing_def as u8),
            // displayed attributes fold equipment enhancement, matching AttrUpdate
            strength: player.strength.saturating_add(player.equipment_enhance[0]),
            celerity: player.celerity.saturating_add(player.equipment_enhance[1]),
            body: player.body.saturating_add(player.equipment_enhance[2]),
            soul: player.soul.saturating_add(player.equipment_enhance[3]),
            base_pts: player.base_pts,
            accuracy: player.accuracy,
            dodge: player.dodge,
            life: player.life,
            life_max: player.life_max,
            thew: player.thew,
            thew_max: player.thew_max,
            mana: player.mana,
            mana_max: player.mana_max,
            dander: player.dander,
            dander_max: player.dander_max,
            phys_atk: player.phys_atk,
            phys_def: player.phys_def,
            magic_atk: player.magic_atk,
            magic_def: player.magic_def,
            fire_atk: player.fire_atk,
            fire_def: player.fire_def,
            thunder_atk: player.lightning_atk,
            thunder_def: player.lightning_def,
            ice_atk: player.ice_atk,
            ice_def: player.ice_def,
            poison_atk: player.poison_atk,
            poison_def: player.poison_def,
            gold: player.gold,
            fight_pts: player.fight_pts,
            live_pts: player.live_pts,
            // world-render placement
            x: player.x as i32,
            y: player.y as i32,
            map: Some(cmap),
            direction: Some(player.move_direction),
            dead: player.dead,
            // The client claims this value in every Run (RecvSpcRun compares
            // it with m_Speed), so it must be the effective speed, including a
            // timed skill speed state, never the durable equipment base.
            speed: i32::from(crate::movement::authoritative_speed(player)),
            mount: player.mount_active,
            guild_name: Some(guild_name),
            guild_title: Some(guild_title),
            // 客户端在线/网页端在线 for the owning player's own indicator.
            online_client: snap::ClientKind(player.online_client as u8),
            asc_path: player.asc_path as u8,
            active_title: Some(active_title),
            active_title_tier: player.active_title_tier,
            body_transformed: crate::equipment::is_body_transformed(player.cloth_appearance),
            aura_tint: player.cosmetics.aura_tint,
            ..Default::default()
        },
    );

    // ── entities (player-visible NPCs / players / pets) ──
    let mut ent_offs = Vec::new();
    for n in npcs {
        let kind_str = snap_entity_kind(n.entity_kind);
        // A6b: resolve chr_file/name → source-qualified sprite sheet identity;
        // frame_base is a host-independent `sprite/{category}/{id}` ref (client prepends ASSET_BASE, then
        // appends ?d=&f=&fw=&fh= to hit the /sprite crop endpoint).
        let sprite = if n.entity_kind == EntityKind::Player && n.mounted {
            build_mount_sprite(
                &mut b,
                data.mount_render.as_deref(),
                Profession::from_u8(n.profession),
                if n.gender == Gender::Female as u8 {
                    Gender::Female
                } else {
                    Gender::Male
                },
                n.mount_id,
                n.cloth_appearance,
                n.weapon_appearance,
                (n.cloth_class, n.weapon_class, n.aura_tint),
            )
        } else if n.entity_kind == EntityKind::Player {
            let profession = match Profession::from_u8(n.profession) {
                Profession::Taoist => "taoist",
                Profession::Scholar => "mage",
                _ => "warrior",
            };
            let gender = if n.gender == xlqy3_shared::models::Gender::Female as u8 {
                "female"
            } else {
                "male"
            };
            let variant = format!("{profession}-{gender}");
            let metadata = data.sprites.player_metadata(&variant);
            let frame_base = b.create_string(&format!("player/{variant}"));
            let extra = b.create_string(&appearance_extra::appearance_extra(
                n.cloth_appearance,
                n.weapon_appearance,
                (n.cloth_class, n.weapon_class, n.aura_tint),
            ));
            let mut action_offsets = Vec::with_capacity(metadata.actions.len());
            for (action_name, frames, frame_ms) in &metadata.actions {
                let action_name = b.create_string(action_name);
                action_offsets.push(snap::SnapSpriteAction::create(
                    &mut b,
                    &snap::SnapSpriteActionArgs {
                        name: Some(action_name),
                        frames: *frames,
                        frame_ms: *frame_ms,
                        ..Default::default()
                    },
                ));
            }
            let actions = b.create_vector(&action_offsets);
            let offsets = b.create_vector(&metadata.first_frame_offset_y_by_direction);
            Some(snap::SnapSprite::create(
                &mut b,
                &snap::SnapSpriteArgs {
                    frame_base: Some(frame_base),
                    fw: 320.0,
                    fh: 240.0,
                    dirs: 8,
                    frames: 10,
                    cx: 159.0,
                    cy: metadata.center_y,
                    frame_ms: 160,
                    extra: Some(extra),
                    actions: Some(actions),
                    first_frame_offset_y_by_direction: Some(offsets),
                    ..Default::default()
                },
            ))
        } else {
            data.sprites
                .resolve(kind_str, &n.name, &n.chr_file)
                .map(|d| {
                    let fb = b.create_string(&sprite_frame_base(&d.category, &d.id));
                    let offsets = b.create_vector(&d.first_frame_offset_y_by_direction);
                    let mut action_offsets = Vec::with_capacity(d.actions.len());
                    for action in &d.actions {
                        let name = b.create_string(&action.name);
                        let frame_base =
                            b.create_string(&sprite_frame_base(&action.category, &action.id));
                        let first_frame_offsets =
                            b.create_vector(&action.first_frame_offset_y_by_direction);
                        action_offsets.push(snap::SnapSpriteAction::create(
                            &mut b,
                            &snap::SnapSpriteActionArgs {
                                name: Some(name),
                                frames: action.frames,
                                frame_ms: action.frame_ms,
                                frame_base: Some(frame_base),
                                fw: action.fw,
                                fh: action.fh,
                                cx: action.cx,
                                cy: action.cy,
                                dirs: action.dirs,
                                first_frame_offset_y_by_direction: Some(first_frame_offsets),
                                sheet_width: action.sheet_width,
                                sheet_height: action.sheet_height,
                                cell_width: action.cell_width,
                                cell_height: action.cell_height,
                            },
                        ));
                    }
                    let actions = b.create_vector(&action_offsets);
                    snap::SnapSprite::create(
                        &mut b,
                        &snap::SnapSpriteArgs {
                            frame_base: Some(fb),
                            fw: d.fw,
                            fh: d.fh,
                            dirs: d.dirs,
                            frames: d.frames,
                            cx: d.cx,
                            cy: d.cy,
                            frame_ms: d.frame_ms,
                            actions: Some(actions),
                            first_frame_offset_y_by_direction: Some(offsets),
                            sheet_width: d.sheet_width,
                            sheet_height: d.sheet_height,
                            cell_width: d.cell_width,
                            cell_height: d.cell_height,
                            corpse_fades: d.corpse_fades,
                            ..Default::default()
                        },
                    )
                })
        };
        let id = b.create_string(&n.id);
        let ename = b.create_string(&n.name);
        let ekind = b.create_string(kind_str);
        let eprof = b.create_string(snap_prof_label(Profession::from_u8(n.profession)));
        let chr = b.create_string(&n.chr_file);
        let sale_ad = b.create_string(&n.sale_ad);
        let (owner_name, ent_active_title) = (b.create_string(&n.owner_name), b.create_string(&n.active_title));
        let (pet_species, transmog_skin) = (b.create_string(&n.pet_species), b.create_string(&n.transmog_skin));
        ent_offs.push(snap::SnapEntity::create(
            &mut b,
            &snap::SnapEntityArgs {
                id: Some(id),
                name: Some(ename),
                x: n.x as i32,
                y: n.y as i32,
                kind: Some(ekind),
                hp: n.hp,
                hp_max: n.hp_max,
                profession: Some(eprof),
                level: n.level as i32,
                chr_file: Some(chr),
                direction: n.direction as i32,
                state: n.state as i32,
                interaction: snap::EntityInteraction(n.interaction as u8),
                monster_grade: snap::MonsterGrade(n.monster_grade as u8),
                boss_kind: snap::BossKind(n.boss_kind as u8),
                asc_class: snap_ascension_class(n.asc_class),
                honor: n.honor,
                on_sale: n.on_sale,
                sale_ad: Some(sale_ad),
                owner_name: Some(owner_name),
                element: snap::WuXing(n.element as u8),
                pk: n.pk,
                hidden: n.hidden,
                active_title: Some(ent_active_title), active_title_tier: n.active_title_tier,
                aura_tint: n.aura_tint, pet_species: Some(pet_species), transmog_skin: Some(transmog_skin),
                resource_delay_seconds: if n.entity_kind == EntityKind::TaskObject
                    && n.interaction == xlqy3_shared::models::EntityInteraction::Item
                {
                    n.speed
                } else {
                    0
                },
                sprite,
                ..Default::default()
            },
        ));
    }
    let entities = b.create_vector(&ent_offs);

    // ── bag + equip (sparse: each SnapItem carries its slot index `i`) ──
    let bag = build_snap_items(&mut b, &player.inventory.bag, items);
    let equip = build_snap_items(&mut b, &player.inventory.equip, items);
    let quick_items = build_snap_items(&mut b, &player.inventory.quick, items);
    let craft = build_snap_items(&mut b, &player.inventory.craft, items);

    // ── skills (learned) ──
    let mut skill_offs = Vec::new();
    for sk in &player.skills {
        let sid = b.create_string(&sk.skill_id);
        let snm = b.create_string(&sk.name);
        skill_offs.push(snap::SnapSkillEntry::create(
            &mut b,
            &snap::SnapSkillEntryArgs {
                skill_id: Some(sid),
                name: Some(snm),
                level: sk.level as i32,
                cooldown: sk.cooldown_ticks as i32,
                exp: sk.exp,
            },
        ));
    }
    let skills = b.create_vector(&skill_offs);
    let quick_skill_offsets = player
        .quick_skill_ids
        .iter()
        .map(|skill_id| b.create_string(skill_id))
        .collect::<Vec<_>>();
    let quick_skill_ids = b.create_vector(&quick_skill_offsets);

    // ── combat: the current basic-attack target, resolved against the visible
    // npcs (client uses name+hp to place damage floaters) ──
    let combat = if player.basic_attack_target.is_empty() {
        None
    } else {
        npcs.iter()
            .find(|n| n.id == player.basic_attack_target)
            .map(|n| {
                let nm = b.create_string(&n.name);
                let target_id = b.create_string(&n.id);
                snap::SnapCombat::create(
                    &mut b,
                    &snap::SnapCombatArgs {
                        name: Some(nm),
                        hp: n.hp,
                        target_id: Some(target_id),
                    },
                )
            })
    };

    // ── convo: active NPC dialogue overlay ──
    let convo = convo_in.map(|cv| {
        let spk = b.create_string(&cv.speaker);
        let txt = b.create_string(&cv.text);
        let opt_offs: Vec<_> = cv.options.iter().map(|o| b.create_string(o)).collect();
        let opts = b.create_vector(&opt_offs);
        snap::SnapConvo::create(
            &mut b,
            &snap::SnapConvoArgs {
                speaker: Some(spk),
                text: Some(txt),
                options: Some(opts),
            },
        )
    });

    // ── portals: map-exit markers of the current map (source transition traps) ──
    let portal_offs = portals
        .iter()
        .map(|portal| {
            let to = b.create_string(&portal.to);
            snap::SnapPortal::create(
                &mut b,
                &snap::SnapPortalArgs {
                    x: portal.x,
                    y: portal.y,
                    to: Some(to),
                },
            )
        })
        .collect::<Vec<_>>();
    let portals = b.create_vector(&portal_offs);

    let root = snap::S2cWorldSnapshot::create(
        &mut b,
        &snap::S2cWorldSnapshotArgs {
            char: Some(ch),
            portals: Some(portals),
            entities: Some(entities),
            combat,
            convo,
            bag: Some(bag),
            equip: Some(equip),
            quick_items: Some(quick_items),
            craft: Some(craft),
            skills: Some(skills),
            quick_skill_ids: Some(quick_skill_ids),
            kind: snap::SnapshotKind::Initial,
            pet_star_cap: data.crafting.pet_star_limit(),
            ..Default::default()
        },
    );
    // Frame it exactly like every other S2c push: a size-prefixed S2cWrapper whose
    // union member is the snapshot, so it shares the one WS frame dispatch.
    let wrapper = S2cWrapper::create(
        &mut b,
        &S2cWrapperArgs {
            msg_type: AnyS2c::S2cWorldSnapshot,
            msg: Some(root.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

#[cfg(test)]
/// Encode a heartbeat frame. It intentionally carries no gameplay/UI domains.
pub fn encode_heartbeat(sequence: u32, session_revision: u64) -> Vec<u8> {
    let server_time_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis().min(u128::from(u64::MAX)) as u64)
        .unwrap_or(0);
    encode_heartbeat_at(sequence, session_revision, server_time_ms)
}

pub fn encode_heartbeat_at(sequence: u32, session_revision: u64, server_time_ms: u64) -> Vec<u8> {
    let mut b = FlatBufferBuilder::with_capacity(128);
    let heartbeat = snap::S2cHeartbeat::create(
        &mut b,
        &snap::S2cHeartbeatArgs {
            server_time_ms,
            sequence,
            session_revision,
        },
    );
    let wrapper = S2cWrapper::create(
        &mut b,
        &S2cWrapperArgs {
            msg_type: AnyS2c::S2cHeartbeat,
            msg: Some(heartbeat.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

/// Encode the static reference catalogues (the WHOLE item + skill catalogue) into
/// one size-prefixed `S2cCatalogue` frame — sent ONCE at login; the client caches
/// it. Kept separate from the per-tick snapshot so per-tick stays lean and the
/// client never risks overwriting cached defs.
fn catalogue_skill_levels(
    template: &crate::skills::SkillTemplate,
) -> Vec<&crate::skills::SkillLevel> {
    if matches!(template.func.as_str(), "19" | "20") {
        // KmSkill::LoadFile keeps catch/life skills on their Init row for all
        // learned levels. These source files intentionally have no [Level N]
        // rows, so omitting Init produces an empty client definition and loses
        // the authoritative five-second resource preparation time.
        vec![&template.runtime_base]
    } else {
        template.levels.iter().collect()
    }
}

/// The Chinese login catalogue (tests; sessions use
/// [`encode_catalogue_localized`] with their locale).
#[cfg(test)]
pub fn encode_catalogue(
    items: &crate::items::ItemCatalogue,
    skills: &crate::skills::SkillCatalogue,
    crafting: &crate::crafting::CraftingCatalogue,
    npc_templates: &std::collections::HashMap<
        String,
        std::sync::Arc<xlqy3_shared::models::NpcTemplate>,
    >,
    task_ir: &crate::task_ir::TaskIrCatalogue,
    sprites: &ActorSpriteCatalogue,
) -> Vec<u8> {
    encode_catalogue_localized(
        items,
        skills,
        crafting,
        npc_templates,
        task_ir,
        sprites,
        xlqy3_shared::i18n::Locale::ZhCn,
    )
}

/// The login catalogue for a session in `locale`. Identity names stay
/// Chinese everywhere; non-Chinese sessions additionally get the
/// `display_names` table (items and NPC templates with a glossary entry).
/// Chinese sessions get exactly the bytes of [`encode_catalogue`].
pub fn encode_catalogue_localized(
    items: &crate::items::ItemCatalogue,
    skills: &crate::skills::SkillCatalogue,
    crafting: &crate::crafting::CraftingCatalogue,
    npc_templates: &std::collections::HashMap<
        String,
        std::sync::Arc<xlqy3_shared::models::NpcTemplate>,
    >,
    task_ir: &crate::task_ir::TaskIrCatalogue,
    sprites: &ActorSpriteCatalogue,
    locale: xlqy3_shared::i18n::Locale,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::with_capacity(1 << 16);

    // skill_defs: the whole skill catalogue
    let mut sk_offs = Vec::new();
    // Sorted by id: the frame is a content-hashed build asset, so its bytes
    // must not depend on HashMap order.
    let mut sorted_skills: Vec<_> = skills.by_id.iter().collect();
    sorted_skills.sort_unstable_by(|left, right| left.0.cmp(right.0));
    for (_, t) in sorted_skills {
        let sid = b.create_string(&t.id);
        let snm = b.create_string(&t.name);
        let func = b.create_string(&t.func_name);
        let profession = b.create_string(&t.profession);
        let school = b.create_string(&t.school);
        let req_profession = b.create_string(&t.req_profession);
        let description = b.create_string(&catalogue_description(
            locale,
            "skills.description",
            &t.description,
            &t.description,
        ));
        let wu_xing = b.create_string(&t.wu_xing);
        let mut lvl_offs = Vec::new();
        for l in catalogue_skill_levels(t) {
            let summon_chr =
                crate::summons::player_skill_chr(t, l).map(|chr| b.create_string(&chr));
            let req_item = b.create_string(&l.req_item);
            let req_skill = b.create_string(&l.req_skill);
            let mut effect_rows = l.effects.iter().collect::<Vec<_>>();
            effect_rows.sort_by_key(|(key, _)| key.as_str());
            let mut effect_offsets = Vec::with_capacity(effect_rows.len());
            for (key, value) in effect_rows {
                let key = b.create_string(key);
                effect_offsets.push(snap::SnapSkillEffect::create(
                    &mut b,
                    &snap::SnapSkillEffectArgs {
                        key: Some(key),
                        value: *value,
                    },
                ));
            }
            let effects = b.create_vector(&effect_offsets);
            let attack = l.attack.as_ref().map_or([0; 6], |value| {
                [
                    value.phys,
                    value.magic,
                    value.fire,
                    value.lightning,
                    value.ice,
                    value.poison,
                ]
            });
            let defend = l.defend.as_ref().map_or([0; 6], |value| {
                [
                    value.phys,
                    value.magic,
                    value.fire,
                    value.lightning,
                    value.ice,
                    value.poison,
                ]
            });
            let attack = snap::Six6::new(
                attack[0], attack[1], attack[2], attack[3], attack[4], attack[5],
            );
            let defend = snap::Six6::new(
                defend[0], defend[1], defend[2], defend[3], defend[4], defend[5],
            );
            lvl_offs.push(snap::SnapSkillLevel::create(
                &mut b,
                &snap::SnapSkillLevelArgs {
                    fight_point_cost: l.fight_point_cost,
                    req_level: l.req_level as i32,
                    req_numen: l.req_numen,
                    mana: l.costs.mana,
                    thew: l.costs.thew,
                    life: l.costs.life,
                    dander: l.costs.dander,
                    numen: l.costs.numen,
                    req_item: Some(req_item),
                    cooldown: l.timing.cooldown,
                    duration: l.timing.duration,
                    cast_delay: l.timing.cast_delay,
                    aoe_range: l.timing.aoe_range,
                    max_distance: l.timing.max_distance,
                    projectile_speed: l.timing.projectile_speed,
                    is_ultimate: l.timing.is_ultimate != 0,
                    req_skill: Some(req_skill),
                    req_skill_level: l.req_skill_level,
                    attack: Some(&attack),
                    defend: Some(&defend),
                    bonus_life: l.stat_bonus.bonus_life,
                    bonus_thew: l.stat_bonus.bonus_thew,
                    bonus_mana: l.stat_bonus.bonus_mana,
                    bonus_accuracy: l.stat_bonus.bonus_accuracy,
                    bonus_dodge: l.stat_bonus.bonus_dodge,
                    effects: Some(effects),
                    summon_chr,
                },
            ));
        }
        let levels = b.create_vector(&lvl_offs);
        let automation = snap::SnapSkillAutomation::create(
            &mut b,
            &snap::SnapSkillAutomationArgs {
                profession: Some(profession),
                school: Some(school),
                req_profession: Some(req_profession),
                activation: t.semantic.activation,
                function: t.semantic.function,
                target: t.semantic.target,
                delivery: t.semantic.delivery,
                attack_range: t.attack_range,
                move_code: t.move_code,
                target_range_x: crate::skills::SOURCE_MAGIC_TARGET_X,
                target_range_y: crate::skills::SOURCE_MAGIC_TARGET_Y,
                lock_distance: if t.move_code == 30 {
                    crate::skills::SOURCE_LOCK_REGION_DISTANCE
                } else {
                    0
                },
            },
        );
        sk_offs.push(snap::SnapSkillDef::create(
            &mut b,
            &snap::SnapSkillDefArgs {
                skill_id: Some(sid),
                name: Some(snm),
                // The selected C++ client names source pages 1..4, while the
                // typed UI model uses zero-based tabs. Normalize exactly once
                // at the catalogue boundary; hard-coding zero made every
                // combat skill appear on the first tab and left 生活技能 empty.
                page: snap_skill_page(t.kind),
                func: Some(func),
                max_level: t.max_level as i32,
                unlock_req_level: t.unlock.req_level as i32,
                unlock_req_numen: t.unlock.req_numen,
                levels: Some(levels),
                automation: Some(automation),
                description: Some(description),
                req_profession: Some(req_profession),
                wu_xing: Some(wu_xing),
            },
        ));
    }
    let skill_defs = b.create_vector(&sk_offs);

    // item_defs: the whole item catalogue
    let mut it_offs = Vec::new();
    for d in items.definitions() {
        let restore_pct = items.potion_scaling().pct_bp(&d.id);
        let definition_id = b.create_string(&d.id);
        let visual_asset_id = b.create_string(&d.visual_asset_id);
        let name = b.create_string(&d.name);
        let description = b.create_string(&catalogue_description(
            locale,
            "items.description",
            &format!("item:{}", d.name),
            &d.description,
        ));
        let req = snap::SnapItemReq::create(
            &mut b,
            &snap::SnapItemReqArgs {
                level: d.requirements.level,
                strength: d.requirements.strength,
                celerity: d.requirements.celerity,
                body: d.requirements.body,
                soul: d.requirements.soul,
                gender: d.requirements.gender,
                profession: d.requirements.profession,
                numen: d.requirements.numen,
            },
        );
        let a = d.stats.attack;
        let df = d.stats.defend;
        let atk = snap::Six6::new(a[0], a[1], a[2], a[3], a[4], a[5]);
        let def = snap::Six6::new(df[0], df[1], df[2], df[3], df[4], df[5]);
        let enhance = b.create_vector(&d.stats.enhance);
        let restore = b.create_vector(&d.stats.restore);
        let fetch = b.create_vector(&d.stats.fetch);
        let stats = snap::SnapItemStats::create(
            &mut b,
            &snap::SnapItemStatsArgs {
                attack: Some(&atk),
                defend: Some(&def),
                accuracy: d.stats.accuracy,
                dodge: d.stats.dodge,
                life: d.stats.life,
                thew: d.stats.thew,
                mana: d.stats.mana,
                enhance: Some(enhance),
                restore: Some(restore),
                fetch: Some(fetch),
                luck: d.stats.luck,
                speed: d.stats.speed,
                gem_max: d.stats.gem_max,
                durability_max: d.stats.durability_max,
            },
        );
        it_offs.push(snap::SnapItemDef::create(
            &mut b,
            &snap::SnapItemDefArgs {
                name: Some(name),
                definition_id: Some(definition_id),
                visual_asset_id: Some(visual_asset_id),
                description: Some(description),
                kind: snap::ItemKind(d.kind.source_id),
                equip_slot: d.kind.equip_slot.map(|s| s as i32).unwrap_or(-1),
                req: Some(req),
                stats: Some(stats),
                use_life: 0,
                use_thew: 0,
                use_mana: 0,
                can_drop: d.behavior.can_drop,
                can_trade: d.behavior.can_trade,
                can_player_sell: d.behavior.can_player_sell,
                duration_seconds: d.behavior.duration_seconds,
                source_cost: d.economy.base_price,
                source_cost_known: true,
                life_pct_bp: restore_pct[0],
                thew_pct_bp: restore_pct[1],
                mana_pct_bp: restore_pct[2],
            },
        ));
    }
    let item_defs = b.create_vector(&it_offs);

    // Entity visuals are static CHR-derived metadata. They belong in the
    // one-shot catalogue rather than every visibility/upsert packet.
    let mut visual_offsets = Vec::new();
    for ((entity_kind, chr_file), desc) in entity_visual_catalogue(
        sprites,
        npc_templates,
        skills,
        &task_ir.script_npc_attack_targets(),
    ) {
        let frame_base = b.create_string(&sprite_frame_base(&desc.category, &desc.id));
        let chr_file = b.create_string(&chr_file);
        let first_frame_offsets = b.create_vector(&desc.first_frame_offset_y_by_direction);
        let mut action_offsets = Vec::with_capacity(desc.actions.len());
        for action in &desc.actions {
            let name = b.create_string(&action.name);
            let action_frame_base =
                b.create_string(&sprite_frame_base(&action.category, &action.id));
            let action_first_frame_offsets =
                b.create_vector(&action.first_frame_offset_y_by_direction);
            action_offsets.push(snap::SnapSpriteAction::create(
                &mut b,
                &snap::SnapSpriteActionArgs {
                    name: Some(name),
                    frames: action.frames,
                    frame_ms: action.frame_ms,
                    frame_base: Some(action_frame_base),
                    fw: action.fw,
                    fh: action.fh,
                    cx: action.cx,
                    cy: action.cy,
                    dirs: action.dirs,
                    first_frame_offset_y_by_direction: Some(action_first_frame_offsets),
                    sheet_width: action.sheet_width,
                    sheet_height: action.sheet_height,
                    cell_width: action.cell_width,
                    cell_height: action.cell_height,
                },
            ));
        }
        let actions = b.create_vector(&action_offsets);
        let sprite = snap::SnapSprite::create(
            &mut b,
            &snap::SnapSpriteArgs {
                frame_base: Some(frame_base),
                fw: desc.fw,
                fh: desc.fh,
                dirs: desc.dirs,
                frames: desc.frames,
                cx: desc.cx,
                cy: desc.cy,
                frame_ms: desc.frame_ms,
                actions: Some(actions),
                first_frame_offset_y_by_direction: Some(first_frame_offsets),
                sheet_width: desc.sheet_width,
                sheet_height: desc.sheet_height,
                cell_width: desc.cell_width,
                cell_height: desc.cell_height,
                corpse_fades: desc.corpse_fades,
                ..Default::default()
            },
        );
        visual_offsets.push(snap::SnapEntityVisual::create(
            &mut b,
            &snap::SnapEntityVisualArgs {
                entity_kind: snap::EntityKind(entity_kind),
                chr_file: Some(chr_file),
                sprite: Some(sprite),
            },
        ));
    }
    let entity_visuals = b.create_vector(&visual_offsets);

    // SearchTask iterates every TaskNPC.ini slot in declaration order,
    // including the source's blank and unresolved task names (validated while
    // loading the server-owned presentation catalogue); the browser receives
    // no declaration files.
    let mut task_query_offsets = Vec::with_capacity(task_ir.query_rows().len());
    for row in task_ir.query_rows() {
        let npc = b.create_string(&row.npc);
        let task = b.create_string(&row.task_id);
        let mut destination_offsets = Vec::with_capacity(row.destinations.len());
        for destination in &row.destinations {
            let map = b.create_string(&destination.map);
            destination_offsets.push(snap::SnapQueryDestination::create(
                &mut b,
                &snap::SnapQueryDestinationArgs {
                    map: Some(map),
                    x: destination.x,
                    y: destination.y,
                },
            ));
        }
        let destinations = b.create_vector(&destination_offsets);
        task_query_offsets.push(snap::SnapQueryRow::create(
            &mut b,
            &snap::SnapQueryRowArgs {
                npc: Some(npc),
                task: Some(task),
                level: row.level,
                taken: false,
                destinations: Some(destinations),
            },
        ));
    }
    let task_query = b.create_vector(&task_query_offsets);

    let mut craft_recipe_offsets = Vec::new();
    for recipe in crafting.recipe_definitions() {
        let operation = b.create_string(&recipe.operation);
        let recipe_name = b.create_string(&recipe.recipe);
        let output_item_id = b.create_string(&recipe.output_item_id);
        let output_item_name = b.create_string(&recipe.output_item_name);
        let required_skill = b.create_string(&recipe.required_skill);
        let mut ingredient_offsets = Vec::with_capacity(recipe.ingredients.len());
        for ingredient in recipe.ingredients {
            let item_id = b.create_string(&ingredient.item_id);
            let item_name = b.create_string(&ingredient.item_name);
            ingredient_offsets.push(snap::SnapCraftIngredientDef::create(
                &mut b,
                &snap::SnapCraftIngredientDefArgs {
                    item_id: Some(item_id),
                    item_name: Some(item_name),
                    quantity: ingredient.quantity,
                    available: ingredient.available,
                },
            ));
        }
        let ingredients = b.create_vector(&ingredient_offsets);
        craft_recipe_offsets.push(snap::SnapCraftRecipeDef::create(
            &mut b,
            &snap::SnapCraftRecipeDefArgs {
                action: recipe.action,
                operation: Some(operation),
                recipe: Some(recipe_name),
                output_item_id: Some(output_item_id),
                output_item_name: Some(output_item_name),
                output_quantity: recipe.output_quantity,
                required_skill: Some(required_skill),
                required_skill_level: recipe.required_skill_level,
                ingredients: Some(ingredients),
                available: recipe.available,
            },
        ));
    }
    let craft_recipes = b.create_vector(&craft_recipe_offsets);
    let query_names: Vec<&str> = task_ir
        .query_rows()
        .iter()
        .flat_map(|row| [row.npc.as_str(), row.task_id.as_str()])
        .collect();
    let display_names =
        catalogue_display_names(&mut b, items, skills, npc_templates, &query_names, locale);

    let cat = snap::S2cCatalogue::create(
        &mut b,
        &snap::S2cCatalogueArgs {
            item_defs: Some(item_defs),
            skill_defs: Some(skill_defs),
            entity_visuals: Some(entity_visuals),
            task_query: Some(task_query),
            craft_recipes: Some(craft_recipes),
            display_names,
        },
    );
    let wrapper = S2cWrapper::create(
        &mut b,
        &S2cWrapperArgs {
            msg_type: AnyS2c::S2cCatalogue,
            msg: Some(cat.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

/// A catalogue description (pure display text) in `locale`: Chinese
/// sessions get `source` unchanged (byte-identical catalogue); English ones
/// the translation keyed by `key` in `domain`, or the Chinese text when there
/// is none (counted as missing).
fn catalogue_description<'s>(
    locale: xlqy3_shared::i18n::Locale,
    domain: &str,
    key: &str,
    source: &'s str,
) -> std::borrow::Cow<'s, str> {
    if source.is_empty() {
        return std::borrow::Cow::Borrowed(source);
    }
    xlqy3_shared::i18n::translate(locale, domain, key, source)
}

/// A `'static` name as a shorter-lived `&str` (iterator chains need one
/// item type).
fn shorten<'s>(name: &'static str) -> &'s str {
    name
}

type DisplayNamesOffset<'a> = flatbuffers::WIPOffset<
    flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<snap::TextPair<'a>>>,
>;

/// i18n name table of the login catalogue: item, NPC, skill, task and map
/// identity names (task titles stay Chinese in task records and the 任务查询
/// rows; clients show them through this table) with their display names in
/// `locale`; `None` (field absent) for Chinese.
fn catalogue_display_names<'a>(
    b: &mut FlatBufferBuilder<'a>,
    items: &crate::items::ItemCatalogue,
    skills: &crate::skills::SkillCatalogue,
    npc_templates: &std::collections::HashMap<
        String,
        std::sync::Arc<xlqy3_shared::models::NpcTemplate>,
    >,
    query_names: &[&str],
    locale: xlqy3_shared::i18n::Locale,
) -> Option<DisplayNamesOffset<'a>> {
    locale.catalog()?;
    let mut npc_names: Vec<&str> = npc_templates.values().map(|t| t.name.as_str()).collect();
    npc_names.sort_unstable();
    let mut skill_names: Vec<&str> = skills.by_id.values().map(|t| t.name.as_str()).collect();
    skill_names.sort_unstable();
    let rules = crate::v3_config::current();
    let names = items
        .definitions()
        .map(|d| d.name.as_str())
        .chain(npc_names)
        .chain(skill_names)
        .chain(query_names.iter().copied())
        .chain(rules.names())
        .chain(xlqy3_shared::i18n::glossary_names(locale, "task").map(shorten))
        // Map names: client messages and route labels (`没有通往{}的路线`).
        .chain(xlqy3_shared::i18n::glossary_names(locale, "map").map(shorten));
    let pairs = xlqy3_shared::i18n::display_name_table(locale, names)?;
    let offsets: Vec<_> = pairs
        .iter()
        .map(|(source, display)| {
            let source = b.create_string(source);
            let display = b.create_string(display);
            snap::TextPair::create(
                b,
                &snap::TextPairArgs {
                    source: Some(source),
                    display: Some(display),
                },
            )
        })
        .collect();
    Some(b.create_vector(&offsets))
}

#[cfg(test)]
mod i18n_catalogue_tests;
#[cfg(test)]
mod reviewed_source_123;
#[cfg(test)]
mod source_item_cost_tests;
#[cfg(test)]
mod summon_catalogue_tests;
#[cfg(test)]
mod corpse_fade_tests;
#[cfg(test)]
mod original_visual_tests;

#[cfg(test)]
mod portal_tests;
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atlas_geometry_separates_physical_cells_from_logical_display_size() {
        // Arrange
        let directions = 8;
        let frames = 10;

        // Act
        let geometry = atlas_geometry_from_dimensions(directions, frames, 3_200, 1_920);

        // Assert
        assert_eq!(
            geometry,
            AtlasGeometry {
                sheet_width: 3_200,
                sheet_height: 1_920,
                cell_width: 320,
                cell_height: 240,
            }
        );
    }

    #[test]
    fn sprite_chr_identity_is_slash_and_case_insensitive() {
        assert_eq!(
            sprite_chr_key("/Char/任务/关卡/幽冥鬼王.chr"),
            sprite_chr_key("char\\任务\\关卡\\幽冥鬼王.CHR")
        );
    }

    #[test]
    fn same_stem_enemy_and_pet_descriptors_keep_their_manifest_sheet_categories() {
        // Arrange: 无支祁 and 大猩猩 share a PNG stem but not source pixels.
        let Some(assets) = crate::map_transport::test_assets::optional_assets() else {
            return;
        };
        let enemies: serde_json::Value = serde_json::from_slice(
            &std::fs::read(assets.join("enemies/manifest.json")).expect("enemy manifest"),
        )
        .expect("valid enemy manifest");
        let pets: serde_json::Value = serde_json::from_slice(
            &std::fs::read(assets.join("pets/manifest.json")).expect("pet manifest"),
        )
        .expect("valid pet manifest");

        // Act
        let enemy = desc_from_visual(&assets, &enemies["visuals"]["/char/任务/无支祁.chr"], 120)
            .expect("enemy descriptor");
        let pet =
            desc_from_visual(&assets, &pets["visuals"]["/char/动物/092.chr"], 120).expect("pet descriptor");

        // Assert
        assert_eq!(enemy.id, "00baff85d5a8acab5b70");
        assert_eq!(pet.id, enemy.id);
        assert_eq!(enemy.category, "enemies");
        assert_eq!(pet.category, "pets");
        assert_eq!(
            sprite_frame_base(&enemy.category, &enemy.id),
            "sprite/enemies/00baff85d5a8acab5b70"
        );
        assert_eq!(
            sprite_frame_base(&pet.category, &pet.id),
            "sprite/pets/00baff85d5a8acab5b70"
        );
        assert!(enemy
            .actions
            .iter()
            .all(|action| action.category == "enemies"));
        assert!(pet.actions.iter().all(|action| action.category == "pets"));
        assert_eq!(
            sheet_identity("/static/pets/sheets/00baff85d5a8acab5b70.png"),
            Some(("pets", "00baff85d5a8acab5b70"))
        );
        assert!(sheet_identity("/static/../pets/sheets/00baff85d5a8acab5b70.png").is_none());
    }

    #[test]
    fn ancient_beast_uses_the_same_source_123_actions_as_the_resolved_divine_hound() {
        // Arrange
        let Some(assets) = crate::map_transport::test_assets::optional_assets() else {
            return;
        };
        let enemies: serde_json::Value = serde_json::from_slice(
            &std::fs::read(assets.join("enemies/manifest.json")).expect("enemy manifest"),
        )
        .expect("valid enemy manifest");
        let pets: serde_json::Value = serde_json::from_slice(
            &std::fs::read(assets.join("pets/manifest.json")).expect("pet manifest"),
        )
        .expect("valid pet manifest");
        let enemy = &enemies["visuals"]["/char/动物/123.chr"];
        let pet = &pets["visuals"]["/char/动物/123.chr"];

        // Act
        let descriptor = desc_from_visual(&assets, enemy, 120).expect("enemy 123 descriptor");

        // Assert
        assert_eq!(enemy["character_name"], "神犬");
        assert!(enemy["names"]
            .as_array()
            .is_some_and(|names| names.iter().any(|name| name == "远古神兽")));
        assert_eq!(descriptor.actions.len(), 4);
        for action in ["站立", "跑步", "攻击", "死亡"] {
            assert_eq!(
                enemy["actions"][action]["image_digest"], pet["actions"][action]["image_digest"],
                "{action} source image diverged",
            );
            let enemy_sheet = enemy["actions"][action]["sheet"]
                .as_str()
                .expect("enemy action sheet")
                .trim_start_matches("/static/");
            let pet_sheet = pet["actions"][action]["sheet"]
                .as_str()
                .expect("pet action sheet")
                .trim_start_matches("/static/");
            let enemy_bytes = std::fs::read(assets.join(enemy_sheet)).expect("enemy action png");
            let pet_bytes = std::fs::read(assets.join(pet_sheet)).expect("pet action png");
            super::reviewed_source_123::verify_rendered_pair(
                action,
                &enemy["actions"][action],
                &pet["actions"][action],
                &enemy_bytes,
                &pet_bytes,
            )
            .unwrap_or_else(|error| panic!("{action} source 123: {error}"));
        }
    }
    use std::path::Path;

    #[test]
    fn catalogue_keeps_the_source_init_timing_for_life_skills() {
        // Arrange
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let skills = crate::skills::SkillCatalogue::load(&data);
        let mining = skills.by_id.get("生活/挖矿").expect("mining skill");

        // Act
        let levels = catalogue_skill_levels(mining);

        // Assert
        assert!(mining.levels.is_empty());
        assert_eq!(levels.len(), 1);
        assert_eq!(levels[0].timing.cast_delay, 5);
    }

    #[test]
    fn snapshot_profession_labels_are_canonical() {
        assert_eq!(snap_prof_label(Profession::Buddhist), "释家");
        assert_eq!(snap_prof_label(Profession::Taoist), "道家");
        assert_eq!(snap_prof_label(Profession::Scholar), "儒家");
        assert_eq!(snap_prof_label(Profession::None), "");
    }

    #[test]
    fn source_skill_kinds_map_to_zero_based_typed_tabs() {
        assert_eq!(
            (1..=4).map(snap_skill_page).collect::<Vec<_>>(),
            vec![0, 1, 2, 3]
        );
        assert_eq!(
            snap_skill_page(0),
            -1,
            "malformed low values stay off every tab"
        );
        assert_eq!(
            snap_skill_page(5),
            -1,
            "malformed high values stay off every tab"
        );
    }

    #[test]
    fn player_manifest_exposes_source_cast_action_metadata() {
        let Some(assets) = crate::map_transport::test_assets::optional_assets() else {
            return;
        };
        let manifest = assets.join("player/manifest.json");
        let raw = std::fs::read_to_string(manifest).expect("production player manifest");
        let root: serde_json::Value = serde_json::from_str(&raw).expect("valid player manifest");
        let metadata = parse_player_sprite_metadata(&root);

        for variant in ["warrior-male", "taoist-male", "mage-male"] {
            let sprite = metadata.get(variant).expect("player variant metadata");
            assert_eq!(
                sprite
                    .actions
                    .iter()
                    .find(|(name, _, _)| name == "法术")
                    .map(|(_, frames, frame_ms)| (*frames, *frame_ms)),
                Some((10, 80)),
                "{variant} must expose the source cast action"
            );
        }
    }

    #[test]
    fn entity_visual_catalogue_covers_incrementally_visible_npcs_and_enemies() {
        let project_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let templates = crate::world::load_npc_templates(&project_root.join("data"))
            .expect("production NPC templates")
            .into_iter()
            .map(|(id, template)| (id, std::sync::Arc::new(template)))
            .collect();
        let skills = crate::skills::SkillCatalogue::load(&project_root.join("data"));
        let visuals = entity_visual_catalogue(
            sprite_catalogue::test_catalogue(),
            &templates,
            &skills,
            &Default::default(),
        );

        for (name, expected_kind) in [
            ("严老汉", EntityKind::FriendlyNpc),
            ("玲珑宝盒", EntityKind::FriendlyNpc),
            ("花蝴蝶", EntityKind::Enemy),
            ("剧毒蜂", EntityKind::Enemy),
            ("二级药草", EntityKind::TaskObject),
            ("莲花", EntityKind::TaskObject),
        ] {
            let template = templates
                .values()
                .find(|template| template.name == name && template.entity_kind == expected_kind)
                .unwrap_or_else(|| panic!("production template for {name}"));
            let normalized_chr = sprite_chr_key(&template.chr_file)
                .strip_prefix("chr:")
                .expect("normalized CHR key")
                .to_string();
            let sprite = visuals
                .get(&(expected_kind as u8, normalized_chr))
                .unwrap_or_else(|| panic!("typed visual registry entry for {name}"));
            assert!(!sprite.id.is_empty(), "{name} must resolve a sprite sheet");
            assert!(sprite.fw > 0.0 && sprite.fh > 0.0);
        }

        for (name, chr_file, expected_sheet_id) in [
            ("焦二", "/char/任务/焦二.chr", "9a2f53ca96ddf9124b79"),
            ("烟馆打手", "/Char/人物/002.chr", "01d700475be209c7069c"),
        ] {
            // Arrange
            let template = templates
                .values()
                .find(|template| template.name == name && template.chr_file == chr_file)
                .unwrap_or_else(|| panic!("production template for {name}"));
            let normalized_chr = sprite_chr_key(&template.chr_file)
                .strip_prefix("chr:")
                .expect("normalized CHR key")
                .to_string();

            // Act
            let sprite = visuals
                .get(&(EntityKind::Enemy as u8, normalized_chr))
                .unwrap_or_else(|| panic!("typed visual registry entry for {name}"));

            // Assert
            assert_eq!(sprite.id, expected_sheet_id, "wrong stand sheet for {name}");
        }

        let snow_tiger_chr = sprite_chr_key("/char/动物/121.chr")
            .strip_prefix("chr:")
            .expect("normalized pet CHR key")
            .to_string();
        let snow_tiger = visuals
            .get(&(EntityKind::Pet as u8, snow_tiger_chr))
            .expect("equipped 雪刃虎 visual must survive incremental map entry");
        assert!(!snow_tiger.id.is_empty());
        assert!(snow_tiger.fw > 0.0 && snow_tiger.fh > 0.0);
    }

    #[test]
    fn every_script_npc_attack_target_has_an_enemy_kind_visual() {
        // Arrange
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let templates: std::collections::HashMap<_, _> = crate::world::load_npc_templates(&data)
            .expect("production NPC templates")
            .into_iter()
            .map(|(id, template)| (id, std::sync::Arc::new(template)))
            .collect();
        let skills = crate::skills::SkillCatalogue::load(&data);
        let task_ir = crate::task_ir::TaskIrCatalogue::load(&data).expect("task IR");
        let targets = task_ir.script_npc_attack_targets();

        // Act
        let visuals = entity_visual_catalogue(
            sprite_catalogue::test_catalogue(),
            &templates,
            &skills,
            &targets,
        );

        // Assert
        assert!(
            targets.contains("钟兴"),
            "八仙 钟兴 is a script NpcAttack target"
        );
        let zhong_xing_chr = sprite_chr_key("/char/任务/钟兴.chr")
            .strip_prefix("chr:")
            .expect("normalized CHR key")
            .to_string();
        let friendly = visuals
            .get(&(EntityKind::FriendlyNpc as u8, zhong_xing_chr.clone()))
            .expect("钟兴 talk visual");
        let hostile = visuals
            .get(&(EntityKind::Enemy as u8, zhong_xing_chr))
            .expect("钟兴 must stay renderable after NpcAttack");
        assert_eq!(hostile, friendly, "hostile 钟兴 reuses the talk sprite");

        let mut covered = 0usize;
        for template in templates.values().filter(|template| {
            template.entity_kind != EntityKind::Enemy && targets.contains(&template.name)
        }) {
            let chr_file = sprite_chr_key(&template.chr_file)
                .strip_prefix("chr:")
                .expect("normalized CHR key")
                .to_string();
            if !visuals.contains_key(&(template.entity_kind as u8, chr_file.clone())) {
                continue;
            }
            assert!(
                visuals.contains_key(&(EntityKind::Enemy as u8, chr_file)),
                "{} ({}) has a talk visual but no hostile visual",
                template.name,
                template.chr_file
            );
            covered += 1;
        }
        assert!(
            covered >= 40,
            "only {covered} script-hostile templates covered"
        );
    }

    fn production_visual_fixture() -> (
        std::collections::HashMap<String, std::sync::Arc<xlqy3_shared::models::NpcTemplate>>,
        std::collections::BTreeMap<(u8, String), SpriteDesc>,
    ) {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let templates: std::collections::HashMap<_, _> = crate::world::load_npc_templates(&data)
            .expect("production NPC templates")
            .into_iter()
            .map(|(id, template)| (id, std::sync::Arc::new(template)))
            .collect();
        let skills = crate::skills::SkillCatalogue::load(&data);
        let task_ir = crate::task_ir::TaskIrCatalogue::load(&data).expect("task IR");
        let visuals = entity_visual_catalogue(
            sprite_catalogue::test_catalogue(),
            &templates,
            &skills,
            &task_ir.script_npc_attack_targets(),
        );
        (templates, visuals)
    }

    fn template_visual_key(template: &xlqy3_shared::models::NpcTemplate) -> (u8, String) {
        let chr_file = sprite_chr_key(&template.chr_file)
            .strip_prefix("chr:")
            .expect("normalized CHR key")
            .to_string();
        (template.entity_kind as u8, chr_file)
    }

    /// Template CHRs the original archives cannot draw either: the CHR is in
    /// no `.big` archive, or (田封) its `[衣服]` images are not. Regenerated
    /// by tools/export_missing_actor_visuals.py, which reports them as
    /// `chr-missing` / `image-missing`; everything else gets original art.
    /// These templates stay in NpcList but nothing may spawn them: the
    /// tower and script-spawn guards below carry no exemption (the tower's
    /// 牛头武士/羊头武士/玄冥妖王 were replaced, docs/dungeon-instances-and-tower.md).
    const SOURCE_UNDRAWABLE_CHRS: [&str; 8] = [
        "/Char/任务/关卡/牛头武士.chr",
        "/Char/任务/关卡/玄冥妖王.chr",
        "/Char/任务/关卡/羊头武士.chr",
        "/char/任务/田封.chr",
        "/char/任务/蜂.chr",
        "/char/任务/鹿.chr",
        "/char/地图/华东/太湖湖底/鳄鱼.chr",
        "/Char/地图/华中/巫山秘道/毒根怪.chr",
    ];

    #[test]
    fn every_renderable_npc_template_has_a_visual_descriptor() {
        // Arrange
        let (templates, visuals) = production_visual_fixture();
        let undrawable: std::collections::BTreeSet<String> = SOURCE_UNDRAWABLE_CHRS
            .iter()
            .map(|chr_file| sprite_chr_key(chr_file))
            .collect();

        // Act
        let mut missing: Vec<String> = templates
            .values()
            .filter(|template| !template.chr_file.trim().is_empty())
            .filter(|template| {
                matches!(
                    template.entity_kind,
                    EntityKind::FriendlyNpc | EntityKind::TaskObject | EntityKind::Enemy
                )
            })
            .filter(|template| !visuals.contains_key(&template_visual_key(template)))
            .filter(|template| !undrawable.contains(&sprite_chr_key(&template.chr_file)))
            .map(|template| {
                format!(
                    "{} ({:?}, {})",
                    template.template_id, template.entity_kind, template.chr_file
                )
            })
            .collect();
        missing.sort();

        let stale: Vec<_> = templates
            .values()
            .filter(|template| undrawable.contains(&sprite_chr_key(&template.chr_file)))
            .filter(|template| visuals.contains_key(&template_visual_key(template)))
            .map(|template| template.chr_file.clone())
            .collect();

        // Assert
        assert!(stale.is_empty(), "undrawable CHRs now have a visual: {stale:?}");
        assert!(
            missing.is_empty(),
            "{} renderable NPC templates publish no sprite descriptor:\n{}",
            missing.len(),
            missing.join("\n")
        );
    }

    #[test]
    fn every_tower_spawn_has_a_visual_descriptor() {
        // Arrange
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let (templates, visuals) = production_visual_fixture();
        let tower: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(data.join("dungeons/tower.json")).expect("tower.json"),
        )
        .expect("tower declaration");
        let floors = tower["floors"].as_array().expect("tower floors");
        let names: std::collections::BTreeSet<&str> = floors
            .iter()
            .flat_map(|floor| {
                std::iter::once(floor["boss"].as_str().expect("boss")).chain(
                    floor["adds"]
                        .as_array()
                        .expect("adds")
                        .iter()
                        .map(|add| add["monster"].as_str().expect("add monster")),
                )
            })
            .collect();

        // Act
        let missing: Vec<String> = names
            .iter()
            .filter(|name| {
                templates
                    .get(&crate::world::template_id_for_name(name))
                    .is_none_or(|template| !visuals.contains_key(&template_visual_key(template)))
            })
            .map(|name| (*name).to_string())
            .collect();

        // Assert
        assert_eq!(floors.len(), 30);
        assert!(missing.is_empty(), "tower monsters without a sprite descriptor: {missing:?}");
    }

    #[test]
    fn every_script_spawned_npc_has_a_visual_descriptor() {
        // Arrange
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let (templates, visuals) = production_visual_fixture();
        let task_ir = crate::task_ir::TaskIrCatalogue::load(&data).expect("task IR");
        let death_scripts =
            crate::death_scripts::SourceDeathScriptCatalogue::load(&data).expect("death scripts");
        let mut names = task_ir.script_spawned_npc_names();
        names.extend(death_scripts.spawned_npc_names());
        // Server-selected 怪物攻城 waves (World::run_source_monster_siege_minute).
        names.extend(
            ["鬼兵头目", "鬼兵精锐", "幽冥鬼王分身", "鬼王援兵"].map(str::to_string),
        );

        // Act
        let mut spawned = 0usize;
        let mut missing = Vec::new();
        for name in &names {
            // World::spawn_source_script_npcs skips (and warns about) a name
            // without a template; only spawnable NPCs must be renderable.
            let Some(template) = templates.get(&crate::world::template_id_for_name(name)) else {
                continue;
            };
            spawned += 1;
            if !template.chr_file.trim().is_empty()
                && !visuals.contains_key(&template_visual_key(template))
            {
                missing.push(format!(
                    "{name} ({:?}, {})",
                    template.entity_kind, template.chr_file
                ));
            }
        }

        // Assert
        assert!(names.contains("荒废的农田"), "仙霞岭 荒废的农田.txt spawns its field");
        assert!(spawned >= 100, "only {spawned} script-spawned templates walked");
        assert!(
            missing.is_empty(),
            "script-spawned NPCs without a sprite descriptor:\n{}",
            missing.join("\n")
        );
    }

    #[test]
    fn world_snapshot_encodes_from_player_and_round_trips() {
        let mut player = PlayerState::default();
        player.name = "李逍遥".into();
        player.profession = Profession::Taoist;
        player.level = 12;
        player.gender = xlqy3_shared::models::Gender::Female;
        player.strength = 20;
        player.equipment_enhance[0] = 3;
        player.life = 100;
        player.life_max = 120;
        player.phys_atk = 30;
        player.gold = 777;
        player.map = "杭州城".into();
        player.x = 42;
        player.y = 17;
        player.move_direction = 5;
        player.speed = 5;
        player.mount_active = true;
        player.mount_id = 8;
        player.basic_attack_target = "npc.7".into();
        player.partner = "赵灵儿".into();
        player.master = "酒剑仙".into();
        player.prentice = "阿奴".into();
        player.flower = "醉仙".into();
        player.favor = 88;
        player.asc_class = xlqy3_shared::models::AscClass::Third;
        player.married = true;
        player.guild_name = "临安盟".into();
        player.guild_title = "护法".into();
        player.wu_xing_atk = xlqy3_shared::wu_xing::WuXing::Fire;
        player.wu_xing_def = xlqy3_shared::wu_xing::WuXing::Water;
        player.inventory.bag = vec![
            None,
            Some(xlqy3_shared::models::ItemSlot {
                name: "轩辕剑".into(),
                quantity: 1,
                enchant: 5,
                kind: 7,
                ..xlqy3_shared::models::ItemSlot::default()
            }),
        ].into();
        player.inventory.quick[3] = Some(xlqy3_shared::models::ItemSlot {
            name: "尺素仙笺".into(),
            quantity: 8,
            ..xlqy3_shared::models::ItemSlot::default()
        });
        player.skills = vec![xlqy3_shared::models::SkillEntry {
            skill_id: "s.sword".into(),
            name: "御剑术".into(),
            level: 3,
            cooldown_ticks: 2,
            exp: 399,
            ..xlqy3_shared::models::SkillEntry::default()
        }].into();
        player.quick_skill_ids[0] = "s.sword".into();

        let npcs = vec![
            NpcView {
                id: "npc.7".into(),
                name: "山贼".into(),
                entity_kind: EntityKind::Enemy,
                x: 30,
                y: 12,
                hp: 80,
                hp_max: 100,
                level: 9,
                profession: 2,
                direction: 3,
                chr_file: "/char/怪物/山贼.chr".into(),
                ..Default::default()
            },
            NpcView {
                id: "entity/player/摊主甲".into(),
                name: "摊主甲".into(),
                entity_kind: EntityKind::Player,
                profession: Profession::Taoist as u8,
                gender: xlqy3_shared::models::Gender::Female as u8,
                cloth_appearance: 2,
                weapon_appearance: 4,
                on_sale: true,
                sale_ad: "物美价廉".into(),
                ..Default::default()
            },
            NpcView {
                id: "entity/player/骑手乙".into(),
                name: "骑手乙".into(),
                entity_kind: EntityKind::Player,
                profession: Profession::Taoist as u8,
                gender: xlqy3_shared::models::Gender::Female as u8,
                cloth_appearance: 2,
                weapon_appearance: 4,
                mounted: true,
                mount_id: 8,
                ..Default::default()
            },
        ];
        let convo = SnapConvoInput {
            speaker: "山贼".into(),
            text: "此路是我开！".into(),
            options: vec!["交钱".into(), "动手".into()],
        };

        let items = crate::items::ItemCatalogue::load(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data"),
        )
        .expect("production item catalogue");
        player.inventory.bag[1].as_mut().unwrap().name = "尺素仙笺".into();
        let buf = encode_world_snapshot(
            &player,
            &npcs,
            Some(&convo),
            &crate::world::test_data_with_items(items),
            &[],
        );
        let wrap = flatbuffers::size_prefixed_root::<S2cWrapper>(&buf).expect("wrapper");
        assert_eq!(wrap.msg_type(), AnyS2c::S2cWorldSnapshot);
        let w = wrap.msg_as_s2c_world_snapshot().expect("snapshot union");
        assert_eq!(w.kind(), snap::SnapshotKind::Initial);

        let c = w.char().unwrap();
        assert_eq!(c.name().unwrap(), "李逍遥");
        assert_eq!(c.prof().unwrap(), "道家");
        assert_eq!(c.gender().0, 2);
        assert_eq!(c.strength(), 23); // 20 + 3 enhancement
        assert_eq!(c.rota().unwrap(), "醉仙"); // 花名
        assert_eq!(c.prentice().unwrap(), "阿奴");
        assert_eq!(c.master().unwrap(), "酒剑仙");
        assert_eq!(c.asc_class(), snap::AscensionClass::Third);
        assert!(c.married());
        assert_eq!(c.attack_wu_xing(), snap::WuXing::Fire);
        assert_eq!(c.defend_wu_xing(), snap::WuXing::Water);
        assert_eq!(c.guild_name(), Some("临安盟"));
        assert_eq!(c.guild_title(), Some("护法"));
        assert_eq!(c.x(), 42);
        assert_eq!(c.direction(), Some(5));
        assert!(c.mount());
        let local_mount = c.mount_sprite().expect("local source mounted sprite");
        assert_eq!(local_mount.frame_base(), Some("mount/道士-8-女"));
        assert_eq!(local_mount.extra(), Some("cloth=1&weapon=0"));
        // KmObj::DrawName: label top = y - m_Z(60) - 衣服 CenterY(160) +
        // 骑站 frame OffsetY, never the composite canvas top (y - cy).
        let stand = local_mount
            .actions()
            .expect("mounted actions")
            .iter()
            .find(|action| action.name() == Some("骑站"))
            .expect("骑站");
        let label_tops = stand
            .first_frame_offset_y_by_direction()
            .expect("rider OffsetY")
            .iter()
            .map(|offset| offset - local_mount.cy() as i32)
            .collect::<Vec<_>>();
        assert_eq!(
            label_tops,
            [79, 78, 76, 76, 76, 78, 79, 80].map(|source| source - 60 - 160)
        );

        let quick_skill_ids = w.quick_skill_ids().expect("quick skill ids");
        assert_eq!(quick_skill_ids.len(), 10);
        assert_eq!(quick_skill_ids.get(0), "s.sword");
        assert_eq!(w.skills().unwrap().get(0).exp(), 399);

        let ents = w.entities().unwrap();
        assert_eq!(ents.len(), 3);
        assert_eq!(ents.get(0).kind().unwrap(), "enemy");
        assert_eq!(ents.get(0).chr_file().unwrap(), "/char/怪物/山贼.chr");
        let remote_player = ents.get(1);
        assert_eq!(remote_player.kind(), Some("player"));
        assert!(remote_player.on_sale());
        assert_eq!(remote_player.sale_ad(), Some("物美价廉"));
        let remote_sprite = remote_player.sprite().expect("remote player paper doll");
        assert_eq!(remote_sprite.frame_base(), Some("player/taoist-female"));
        assert_eq!(remote_sprite.extra(), Some("cloth=2&weapon=4"));

        let mounted_player = ents.get(2);
        assert_eq!(mounted_player.kind(), Some("player"));
        assert!(!mounted_player.on_sale());
        let remote_sprite = mounted_player.sprite().expect("remote mounted paper doll");
        assert_eq!(remote_sprite.frame_base(), Some("mount/道士-8-女"));
        assert_eq!(remote_sprite.extra(), Some("cloth=2&weapon=4"));

        assert_eq!(w.bag().unwrap().len(), 1);
        assert_eq!(w.bag().unwrap().get(0).i(), 1); // sparse slot index
        assert_eq!(
            w.bag().unwrap().get(0).definition_id(),
            Some("item/a5ef31245c97f7a7")
        );
        let quick_items = w.quick_items().expect("quick items");
        assert_eq!(quick_items.len(), 1);
        assert_eq!(quick_items.get(0).i(), 3);
        assert_eq!(quick_items.get(0).qty(), 8);

        let cb = w.combat().expect("combat");
        assert_eq!(cb.target_id(), Some("npc.7"));
        assert_eq!(cb.name().unwrap(), "山贼");
        assert_eq!(cb.hp(), 80);

        let cv = w.convo().expect("convo");
        assert_eq!(cv.speaker().unwrap(), "山贼");
        assert_eq!(cv.options().unwrap().len(), 2);
    }

    #[test]
    fn heartbeat_encodes_without_gameplay_domains() {
        let buf = encode_heartbeat(7, 123);
        let wrap = flatbuffers::size_prefixed_root::<S2cWrapper>(&buf).expect("wrapper");
        assert_eq!(wrap.msg_type(), AnyS2c::S2cHeartbeat);
        let heartbeat = wrap.msg_as_s2c_heartbeat().expect("heartbeat union");
        assert_eq!(heartbeat.sequence(), 7);
        assert_eq!(heartbeat.session_revision(), 123);
        assert!(heartbeat.server_time_ms() > 0);
    }
}
