//! Shared FlatBuffers table builders and readers for items, NPCs, teams, and shops.

use super::enum_maps::*;
use crate::map_key::base_map_name as client_map_name;
use flatbuffers::{FlatBufferBuilder, WIPOffset};

pub(super) fn build_npc_views<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    npcs: &[ModelNpcView],
) -> Vec<WIPOffset<GenNpcView<'fbb>>> {
    let mut out = Vec::with_capacity(npcs.len());
    for n in npcs {
        let id = fbb.create_shared_string(&n.id);
        let template_id = fbb.create_shared_string(&n.template_id);
        let spawn_id = fbb.create_shared_string(&n.spawn_id);
        let chr_file = fbb.create_shared_string(&n.chr_file);
        let name = fbb.create_shared_string(&n.name);
        let menpai = fbb.create_shared_string(&n.menpai);
        let guild_name = fbb.create_shared_string(&n.guild_name);
        let guild_title = fbb.create_shared_string(&n.guild_title);
        let sale_ad = fbb.create_shared_string(&n.sale_ad);
        let owner_name = fbb.create_shared_string(&n.owner_name);
        let active_title = fbb.create_shared_string(&n.active_title);
        let pet_species = fbb.create_shared_string(&n.pet_species);
        let transmog_skin = fbb.create_shared_string(&n.transmog_skin);
        let mount_appearance = n
            .mount_appearance
            .as_ref()
            .map(|sprite| crate::mount_appearance::encode_descriptor(fbb, sprite));
        out.push(GenNpcView::create(
            fbb,
            &NpcViewArgs {
                id: Some(id),
                name: Some(name),
                x: n.x,
                y: n.y,
                level: n.level,
                hp: n.hp,
                hp_max: n.hp_max,
                element: wu_xing_to_gen(&n.element),
                monster_grade: GenMonsterGrade(n.monster_grade as u8),
                boss_kind: GenBossKind(n.boss_kind as u8),
                template_id: Some(template_id),
                spawn_id: Some(spawn_id),
                entity_kind: GenEntityKind(n.entity_kind as u8),
                chr_file: Some(chr_file),
                direction: n.direction,
                state: GenEntityState(n.state as u8),
                interaction: GenEntityInteraction(n.interaction as u8),
                anchor_x: n.anchor_x,
                anchor_y: n.anchor_y,
                has_anchor: n.has_anchor,
                home_x: n.home_x,
                home_y: n.home_y,
                profession: n.profession,
                gender: n.gender,
                asc_class: ascension_class_to_gen(n.asc_class),
                menpai: Some(menpai),
                guild_name: Some(guild_name),
                guild_title: Some(guild_title),
                pk: n.pk,
                honor: n.honor,
                mounted: n.mounted,
                mount_id: n.mount_id,
                speed: n.speed,
                flying: n.flying,
                on_sale: n.on_sale,
                sale_ad: Some(sale_ad),
                owner_name: Some(owner_name),
                cloth_appearance: n.cloth_appearance,
                weapon_appearance: n.weapon_appearance,
                cloth_class: n.cloth_class,
                weapon_class: n.weapon_class,
                mount_appearance,
                hidden: n.hidden,
                active_title: Some(active_title),
                active_title_tier: n.active_title_tier,
                aura_tint: n.aura_tint,
                pet_species: Some(pet_species),
                transmog_skin: Some(transmog_skin),
            },
        ));
    }
    out
}

pub(super) fn build_status_effects<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    effects: &[ModelActiveStatusEffect],
) -> Vec<WIPOffset<GenActiveStatusEffect<'fbb>>> {
    let mut out = Vec::with_capacity(effects.len());
    for effect in effects {
        let effect_id = fbb.create_string(&effect.effect_id);
        let hint_lines = effect
            .hint
            .iter()
            .map(|line| fbb.create_string(line))
            .collect::<Vec<_>>();
        let hint = fbb.create_vector(&hint_lines);
        out.push(GenActiveStatusEffect::create(
            fbb,
            &GenActiveStatusEffectArgs {
                kind: effect.kind as u8,
                effect_id: Some(effect_id),
                level: effect.level,
                remaining_seconds: effect.remaining_seconds,
                hint: Some(hint),
            },
        ));
    }
    out
}

pub(super) fn build_item_slots<'fbb, 'a>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    slots: impl IntoIterator<Item=&'a Option<ModelItemSlot>>,
) -> Vec<WIPOffset<GenItemSlot<'fbb>>> {
    // Every empty slot refers to one shared empty ItemSlot table: a player's
    // fixed slots are mostly empty, and FlatBuffers vectors may point
    // at the same table, so readers decode exactly the same values.
    let mut empty = None;
    let slots = slots.into_iter();
    let mut out = Vec::with_capacity(slots.size_hint().0);
    for slot in slots {
        match slot {
            Some(item) => out.push(build_item_slot(fbb, item)),
            None => {
                let shared = *empty
                    .get_or_insert_with(|| build_item_slot(fbb, &ModelItemSlot::default()));
                out.push(shared);
            }
        }
    }
    out
}

/// The declared 灵泉 heal carried beside a pet's buff expiry (zero without
/// a buff, or before the server installed its rules).
pub fn spring_heal_fields(item: &ModelItemSlot) -> (i32, u16) {
    if item.pet_spring_expires_day == 0 {
        return (0, 0);
    }
    crate::pet_mount::spring_display()
        .map_or((0, 0), |display| (display.heal, display.interval_secs))
}

pub(crate) fn build_item_slot<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    item: &ModelItemSlot,
) -> WIPOffset<GenItemSlot<'fbb>> {
    let name = fbb.create_string(&item.name);
    let pet_name = fbb.create_string(&item.pet_name);
    let (inlay_stacks, refine_lines) = crate::equipment_refine::build_item_progression(fbb, item);
    let (spring_heal, spring_interval) = spring_heal_fields(item);
    let v3_innate_affixes = (!item.innate_affixes.is_empty()).then(|| {
        let strs: Vec<_> = item
            .innate_affixes
            .iter()
            .map(|affix| fbb.create_string(&affix.line()))
            .collect();
        fbb.create_vector(&strs)
    });
    let v3_enchant_label = (!item.v3_enchant_label.is_empty())
        .then(|| fbb.create_string(&item.v3_enchant_label));
    GenItemSlot::create(
        fbb,
        &GenItemSlotArgs {
            discard_guard: item.discard_guard(),
            name: Some(name),
            quantity: item.quantity,
            enchant: item.enchant,
            bound: item.bound,
            kind: GenItemKind(item.kind),
            wear: item.wear,
            wear_max: item.wear_max,
            expires_at_day: item.expires_at_day,
            item_class: item.item_class,
            quality: item.quality,
            cash_shop: item.cash_shop,
            wu_xing: wu_xing_to_gen(&item.wu_xing),
            appearance_flags: item.appearance_flags,
            gem_count: item.gem_count,
            pet_name: Some(pet_name),
            pet_level: item.pet_level,
            pet_exp: item.pet_exp,
            pet_life: item.pet_life,
            pet_faith: item.pet_faith,
            sale_price: item.sale_price,
            inlay_stacks,
            refine_lines,
            // The 灵泉值 pool is retired: the timed buff below replaces it.
            pet_spring: 0,
            pet_aptitude: item.pet_aptitude,
            mount_tier: item.mount_tier,
            pet_spring_expires_day: item.pet_spring_expires_day,
            pet_spring_heal: spring_heal,
            pet_spring_interval_secs: spring_interval,
            v3_innate_affixes,
            v3_enchant_label,
            v3_enchant_remaining_secs: item.v3_enchant_remaining_secs,
            // Not used: 灵泉 is `pet_spring_expires_day`.
            v3_pet_spring_remaining_secs: 0,
        },
    )
}

pub(super) fn build_vending_listings<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    listings: &[ModelVendingListing],
) -> Vec<WIPOffset<GenVendingListing<'fbb>>> {
    let mut out = Vec::with_capacity(listings.len());
    for listing in listings {
        let item = build_item_slot(fbb, &listing.item);
        out.push(GenVendingListing::create(
            fbb,
            &GenVendingListingArgs {
                slot: listing.slot,
                item: Some(item),
                unit_price: listing.unit_price,
            },
        ));
    }
    out
}

pub(super) fn build_trade_offer_items<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    offers: &[ModelTradeOfferItem],
) -> Vec<WIPOffset<TradeOfferItem<'fbb>>> {
    let mut out = Vec::with_capacity(offers.len());
    for offer in offers {
        let item = build_item_slot(fbb, &offer.item);
        out.push(TradeOfferItem::create(
            fbb,
            &TradeOfferItemArgs {
                slot: offer.slot,
                item: Some(item),
            },
        ));
    }
    out
}

pub(super) fn build_skill_entries<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    skills: &[ModelSkillEntry],
) -> Vec<WIPOffset<GenSkillEntry<'fbb>>> {
    let mut out = Vec::with_capacity(skills.len());
    for skill in skills {
        let name = fbb.create_string(&skill.name);
        let skill_id = fbb.create_string(&skill.skill_id);
        out.push(GenSkillEntry::create(
            fbb,
            &GenSkillEntryArgs {
                name: Some(name),
                level: skill.level,
                cooldown_ticks: skill.cooldown_ticks,
                exp: skill.exp,
                skill_id: Some(skill_id),
            },
        ));
    }
    out
}

pub(super) fn model_item_slot(value: WrapperItemSlot<'_>) -> Option<ModelItemSlot> {
    let name = value.name().unwrap_or("");
    if name.is_empty() {
        return None;
    }
    Some(ModelItemSlot {
        source_instance_id: 0,
        name: name.to_string(),
        quantity: value.quantity(),
        enchant: value.enchant(),
        bound: value.bound(),
        kind: value.kind().0,
        wear: value.wear(),
        wear_max: value.wear_max(),
        expires_at_day: value.expires_at_day(),
        item_class: value.item_class(),
        quality: value.quality(),
        cash_shop: value.cash_shop(),
        wu_xing: RustWuXing::from_u8(value.wu_xing().0),
        appearance_flags: value.appearance_flags(),
        gem_count: value.gem_count(),
        pet_name: value.pet_name().unwrap_or("").to_string(),
        pet_level: value.pet_level(),
        pet_exp: value.pet_exp(),
        pet_life: value.pet_life(),
        pet_faith: value.pet_faith(),
        sale_price: value.sale_price(),
        // Server-only durability accumulator; never on the wire.
        hurt: 0,
        inlay_stacks: crate::equipment_refine::inlay_stacks_from_wire(value.inlay_stacks()),
        refine_lines: crate::equipment_refine::refine_lines_from_wire(value.refine_lines()),
        pet_spring: value.pet_spring(),
        pet_spring_expires_day: value.pet_spring_expires_day(),
        pet_aptitude: value.pet_aptitude(),
        mount_tier: value.mount_tier(),
        item_uid: 0,
        expires_at_ms: 0,
        // The message has only their text, for people to read.
        innate_affixes: Vec::new(),
        v3_enchant_id: String::new(),
        v3_enchant_value: 0,
        v3_enchant_label: value.v3_enchant_label().unwrap_or("").to_owned(),
        v3_enchant_expires_ms: 0,
        v3_enchant_remaining_secs: value.v3_enchant_remaining_secs(),
    })
}

pub(super) fn model_inventory(value: WrapperInventory<'_>) -> ModelInventory {
    ModelInventory {
        source_item_receipts: Vec::new(),
        source_receipt_context: Default::default(),
        equip: value
            .equip()
            .map(|items| items.iter().map(model_item_slot).collect())
            .unwrap_or_default(),
        bag: {
            let mut slots: crate::slot_pages::SlotPages = value
                .bag()
                .into_iter()
                .flat_map(|v| v.iter().map(model_item_slot))
                .collect();
            slots.resize(slots.len().max(ModelInventory::BAG_SLOTS), None);
            slots.into()
        },
        quick: value
            .quick()
            .map(|items| items.iter().map(model_item_slot).collect())
            .unwrap_or_default(),
        bag_traversal_order: Vec::new().into(),
        quick_traversal_order: Vec::new().into(),
        craft_traversal_order: Vec::new().into(),
        next_source_instance_id: 1,
        craft: value
            .craft()
            .map(|items| items.iter().map(model_item_slot).collect())
            .unwrap_or_default(),
        sale: value
            .sale()
            .map(|items| items.iter().map(model_item_slot).collect())
            .unwrap_or_default(),
        store: {
            let mut slots: crate::slot_pages::SlotPages = value
                .store()
                .into_iter()
                .flat_map(|v| v.iter().map(model_item_slot))
                .collect();
            slots.resize(slots.len().max(ModelInventory::STORE_SLOTS), None);
            slots.into()
        },
        trade: value
            .trade()
            .map(|items| items.iter().map(model_item_slot).collect())
            .unwrap_or_default(),
        cursor: value.cursor().and_then(model_item_slot),
        // Older overwritten source pick-list nodes are server-private. The
        // browser receives only the Windows client's one visible cursor.
        pending_pick_items: Default::default(),
    }
}

pub(super) fn model_floor_item(value: WrapperFloorItemView<'_>) -> ModelFloorItem {
    let name = value.name().unwrap_or("").to_string();
    let item = value
        .item()
        .and_then(model_item_slot)
        .unwrap_or_else(|| ModelItemSlot {
            name: name.clone(),
            quantity: 1,
            ..ModelItemSlot::default()
        });
    ModelFloorItem {
        id: value.id().unwrap_or("").to_string(),
        name,
        x: value.x(),
        y: value.y(),
        owner: value.owner().unwrap_or("").to_string(),
        item,
    }
}

pub(super) fn model_npc_view(n: WrapperNpcView<'_>) -> ModelNpcView {
    ModelNpcView {
        id: n.id().unwrap_or("").to_string(),
        template_id: n.template_id().unwrap_or("").to_string(),
        spawn_id: n.spawn_id().unwrap_or("").to_string(),
        entity_kind: ModelEntityKind::from_u8(n.entity_kind().0),
        chr_file: n.chr_file().unwrap_or("").to_string(),
        direction: n.direction(),
        state: ModelEntityState::from_u8(n.state().0),
        interaction: ModelEntityInteraction::from_u8(n.interaction().0),
        monster_grade: ModelMonsterGrade::from_u8(n.monster_grade().0),
        boss_kind: ModelBossKind::from_u8(n.boss_kind().0),
        anchor_x: n.anchor_x(),
        anchor_y: n.anchor_y(),
        has_anchor: n.has_anchor(),
        home_x: n.home_x(),
        home_y: n.home_y(),
        name: n.name().unwrap_or("").to_string(),
        x: n.x(),
        y: n.y(),
        level: n.level(),
        hp: n.hp(),
        hp_max: n.hp_max(),
        element: RustWuXing::from_u8(n.element().0),
        profession: n.profession(),
        gender: n.gender(),
        asc_class: ascension_class_from_gen(n.asc_class()).unwrap_or_default(),
        menpai: n.menpai().unwrap_or("").to_string(),
        guild_name: n.guild_name().unwrap_or("").to_string(),
        guild_title: n.guild_title().unwrap_or("").to_string(),
        pk: n.pk(),
        honor: n.honor(),
        mounted: n.mounted(),
        mount_id: n.mount_id(),
        speed: n.speed(),
        flying: n.flying(),
        owner_name: n.owner_name().unwrap_or("").to_string(),
        on_sale: n.on_sale(),
        sale_ad: n.sale_ad().unwrap_or("").to_string(),
        cloth_appearance: n.cloth_appearance(),
        weapon_appearance: n.weapon_appearance(),
        cloth_class: n.cloth_class(),
        weapon_class: n.weapon_class(),
        mount_appearance: n.mount_appearance().map(crate::mount_appearance::decode),
        hidden: n.hidden(),
        active_title: n.active_title().unwrap_or("").to_string(),
        active_title_tier: n.active_title_tier(),
        aura_tint: n.aura_tint(),
        pet_species: n.pet_species().unwrap_or("").to_string(),
        transmog_skin: n.transmog_skin().unwrap_or("").to_string(),
    }
}

pub(super) fn build_floor_items<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    items: &[ModelFloorItem],
) -> Vec<WIPOffset<FloorItemView<'fbb>>> {
    let mut out = Vec::with_capacity(items.len());
    for i in items {
        let id = fbb.create_shared_string(&i.id);
        let name = fbb.create_shared_string(&i.name);
        let owner = fbb.create_shared_string(&i.owner);
        let item = build_item_slot(fbb, &i.item);
        out.push(FloorItemView::create(
            fbb,
            &FloorItemViewArgs {
                id: Some(id),
                name: Some(name),
                x: i.x,
                y: i.y,
                owner: Some(owner),
                item: Some(item),
            },
        ));
    }
    out
}

pub(super) fn build_char_brief<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    c: &ModelCharBrief,
) -> WIPOffset<CharBrief<'fbb>> {
    let name = fbb.create_string(&c.name);
    let map = fbb.create_string(client_map_name(&c.map));
    CharBrief::create(
        fbb,
        &CharBriefArgs {
            name: Some(name),
            level: c.level,
            profession: Profession(c.profession as u8),
            // Rust stores the original game's zero-based 0=male/1=female
            // values; the wire schema reserves 0 and uses 1=male/2=female.
            gender: Gender(match c.gender {
                ModelGender::Male => 1,
                ModelGender::Female => 2,
            }),
            map: Some(map),
            portrait: c.portrait,
        },
    )
}

pub(super) fn build_char_briefs<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    chars: &[ModelCharBrief],
) -> Vec<WIPOffset<CharBrief<'fbb>>> {
    let mut out = Vec::with_capacity(chars.len());
    for c in chars {
        out.push(build_char_brief(fbb, c));
    }
    out
}

pub(super) fn model_char_brief(c: WrapperCharBrief<'_>) -> ModelCharBrief {
    ModelCharBrief {
        name: c.name().unwrap_or("").to_string(),
        level: c.level(),
        profession: crate::models::Profession::from_u8(c.profession().0),
        gender: if c.gender().0 == 2 {
            ModelGender::Female
        } else {
            ModelGender::Male
        },
        map: c.map().unwrap_or("").to_string(),
        portrait: c.portrait(),
    }
}

pub(super) fn build_team_members<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    members: &[ModelTeamMember],
) -> Vec<WIPOffset<TeamMember<'fbb>>> {
    let mut out = Vec::with_capacity(members.len());
    for m in members {
        let name = fbb.create_string(&m.name);
        out.push(TeamMember::create(
            fbb,
            &TeamMemberArgs {
                name: Some(name),
                level: m.level,
                profession: Profession(m.profession as u8),
                life: m.life,
                life_max: m.life_max,
                online_client: assistant_gen::ClientKind(m.online_client as u8),
                gender: gender_to_gen(m.gender),
            },
        ));
    }
    out
}

pub(super) fn build_team_inspection<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    inspection: &ModelTeamInspection,
) -> WIPOffset<GenTeamInspection<'fbb>> {
    let equip_offsets = build_item_slots(fbb, &inspection.equip);
    let equip = fbb.create_vector(&equip_offsets);
    let bag_offsets = build_item_slots(fbb, &inspection.bag);
    let bag = fbb.create_vector(&bag_offsets);
    let name = fbb.create_string(&inspection.name);
    let map_id = fbb.create_string(client_map_name(&inspection.map_id));
    let flower = fbb.create_string(&inspection.flower);
    let partner = fbb.create_string(&inspection.partner);
    let master = fbb.create_string(&inspection.master);
    let prentice = fbb.create_string(&inspection.prentice);
    GenTeamInspection::create(
        fbb,
        &TeamInspectionArgs {
            kind: GenTeamInspectionKind(inspection.kind as u8),
            name: Some(name),
            map_id: Some(map_id),
            x: inspection.x,
            y: inspection.y,
            gender: gender_to_gen(inspection.gender),
            portrait: inspection.portrait,
            profession: Profession(inspection.profession as u8),
            asc_class: source_ascension_class_to_gen(inspection.asc_class),
            asc_path: inspection.asc_path,
            level: inspection.level,
            exp: inspection.exp,
            numen: inspection.numen,
            fame: inspection.fame,
            honor: inspection.honor,
            rank: inspection.rank,
            flower: Some(flower),
            married: inspection.married,
            partner: Some(partner),
            favor: inspection.favor,
            master: Some(master),
            prentice: Some(prentice),
            details_visible: inspection.details_visible,
            strength: inspection.strength,
            celerity: inspection.celerity,
            body: inspection.body,
            soul: inspection.soul,
            base_pts: inspection.base_pts,
            attack_wu_xing: inspection.attack_wu_xing as u8,
            defend_wu_xing: inspection.defend_wu_xing as u8,
            phys_atk: inspection.phys_atk,
            phys_def: inspection.phys_def,
            magic_atk: inspection.magic_atk,
            magic_def: inspection.magic_def,
            fire_atk: inspection.fire_atk,
            fire_def: inspection.fire_def,
            lightning_atk: inspection.lightning_atk,
            lightning_def: inspection.lightning_def,
            ice_atk: inspection.ice_atk,
            ice_def: inspection.ice_def,
            poison_atk: inspection.poison_atk,
            poison_def: inspection.poison_def,
            accuracy: inspection.accuracy,
            dodge: inspection.dodge,
            life: inspection.life,
            life_max: inspection.life_max,
            thew: inspection.thew,
            thew_max: inspection.thew_max,
            mana: inspection.mana,
            mana_max: inspection.mana_max,
            equip: Some(equip),
            bag: Some(bag),
            gold: inspection.gold,
        },
    )
}

pub(super) fn model_team_inspection(value: WrapperTeamInspection<'_>) -> ModelTeamInspection {
    ModelTeamInspection {
        kind: ModelTeamInspectionKind::from_u8(value.kind().0),
        name: value.name().unwrap_or("").to_string(),
        map_id: value.map_id().unwrap_or("").to_string(),
        x: value.x(),
        y: value.y(),
        gender: if value.gender().0 == 2 {
            ModelGender::Female
        } else {
            ModelGender::Male
        },
        portrait: value.portrait(),
        profession: crate::models::Profession::from_u8(value.profession().0),
        asc_class: ascension_class_from_gen(value.asc_class())
            .map(|value| value as u8)
            .unwrap_or_default(),
        asc_path: value.asc_path(),
        level: value.level(),
        exp: value.exp(),
        numen: value.numen(),
        fame: value.fame(),
        honor: value.honor(),
        rank: value.rank(),
        flower: value.flower().unwrap_or("").to_string(),
        married: value.married(),
        partner: value.partner().unwrap_or("").to_string(),
        favor: value.favor(),
        master: value.master().unwrap_or("").to_string(),
        prentice: value.prentice().unwrap_or("").to_string(),
        details_visible: value.details_visible(),
        strength: value.strength(),
        celerity: value.celerity(),
        body: value.body(),
        soul: value.soul(),
        base_pts: value.base_pts(),
        attack_wu_xing: RustWuXing::from_u8(value.attack_wu_xing()),
        defend_wu_xing: RustWuXing::from_u8(value.defend_wu_xing()),
        phys_atk: value.phys_atk(),
        phys_def: value.phys_def(),
        magic_atk: value.magic_atk(),
        magic_def: value.magic_def(),
        fire_atk: value.fire_atk(),
        fire_def: value.fire_def(),
        lightning_atk: value.lightning_atk(),
        lightning_def: value.lightning_def(),
        ice_atk: value.ice_atk(),
        ice_def: value.ice_def(),
        poison_atk: value.poison_atk(),
        poison_def: value.poison_def(),
        accuracy: value.accuracy(),
        dodge: value.dodge(),
        life: value.life(),
        life_max: value.life_max(),
        thew: value.thew(),
        thew_max: value.thew_max(),
        mana: value.mana(),
        mana_max: value.mana_max(),
        equip: value
            .equip()
            .map(|items| items.iter().map(model_item_slot).collect())
            .unwrap_or_default(),
        bag: value
            .bag()
            .map(|items| items.iter().map(model_item_slot).collect())
            .unwrap_or_default(),
        gold: value.gold(),
    }
}

pub(super) fn build_shop_items<'fbb>(
    fbb: &mut FlatBufferBuilder<'fbb>,
    items: &[ModelShopItemView],
) -> Vec<WIPOffset<ShopEntry<'fbb>>> {
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let item_id = fbb.create_string(&item.item_id);
        let item_name = fbb.create_string(&item.item_name);
        out.push(ShopEntry::create(
            fbb,
            &ShopEntryArgs {
                item_id: Some(item_id),
                item_name: Some(item_name),
                unit_price: item.unit_price,
                currency: GenShopCurrency(item.currency as u8),
                stock: item.stock,
                available: item.available,
                hud_x: item.hud_x,
                hud_y: item.hud_y,
                configured_quantity: item.configured_quantity,
                item_class: item.item_class,
                quality: item.quality,
                wu_xing: wu_xing_to_gen(&item.wu_xing),
                bound: item.bound,
                appearance_flags: item.appearance_flags,
                expires_at_day: item.expires_at_day,
            },
        ));
    }
    out
}


pub(super) fn decode_task_values<'a>(
    values: Option<flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<WrapperTaskVar<'a>>>>,
) -> Vec<(String, i32)> {
    values
        .map(|values| {
            values
                .iter()
                .map(|value| (value.key().unwrap_or("").to_string(), value.value()))
                .collect()
        })
        .unwrap_or_default()
}

