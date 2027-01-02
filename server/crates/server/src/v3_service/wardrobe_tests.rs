#![cfg(test)]
//! Comprehensive unit & integration tests for Track N2:
//! Player Wardrobe (外观衣橱) + Pet Appearance Transmog (宠物外观幻化).

use super::*;
use crate::items::ItemCatalogue;
use crate::mounts::MountCatalogue;
use crate::pets::PetCatalogue;
use xlqy3_shared::models::{Gender, ItemSlot, PlayerState, Profession, S2cMsg};
use xlqy3_shared::v3::wardrobe::{
    aura_tint_rgba, encode_wire_class_override, PlayerWardrobeState, COSMETIC_HIDE, WIRE_CLASS_HIDE,
};

fn data_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn load_catalogues() -> (ItemCatalogue, MountCatalogue, PetCatalogue) {
    let dir = data_dir();
    let items = ItemCatalogue::load(&dir).expect("items");
    let mounts = MountCatalogue::load(&dir).expect("mounts");
    let pets = PetCatalogue::load(&dir, &items).expect("pets");
    (items, mounts, pets)
}

#[test]
fn pay_per_change_pricing_free_reset_and_noop() {
    let (_, _, pets) = load_catalogues();
    let cfg = v3_config::current();
    let mut svc = V3RuntimeService::without_storage();
    let mut player = PlayerState {
        name: "衣橱测试".into(),
        gold: 1_000_000,
        ..Default::default()
    };
    svc.ensure_player_record(&player);

    // 1. Cloth apply: 50,000
    let (ok, _) = svc.handle_apply_cosmetic(&mut player, &pets, cfg, "衣橱测试", "cloth:7");
    assert!(ok);
    assert_eq!(player.gold, 950_000);
    assert_eq!(player.cosmetics.cloth_override, 7);

    // Re-apply identical override = no-op (0 钱)
    let (ok, msg) = svc.handle_apply_cosmetic(&mut player, &pets, cfg, "衣橱测试", "cloth:7");
    assert!(ok);
    assert_eq!(player.gold, 950_000);
    assert!(msg.contains("未扣除"));

    // 2. Weapon hide: 50,000
    let (ok, _) = svc.handle_apply_cosmetic(&mut player, &pets, cfg, "衣橱测试", "weapon:hide");
    assert!(ok);
    assert_eq!(player.gold, 900_000);
    assert_eq!(player.cosmetics.weapon_override, COSMETIC_HIDE);

    // 3. Mount transmog: 100,000
    let (ok, _) = svc.handle_apply_cosmetic(&mut player, &pets, cfg, "衣橱测试", "mount:10");
    assert!(ok);
    assert_eq!(player.gold, 800_000);
    assert_eq!(player.cosmetics.mount_override, 10);

    // 4. Cloth aura: 100,000
    let (ok, _) = svc.handle_apply_cosmetic(&mut player, &pets, cfg, "衣橱测试", "cloth_aura:4");
    assert!(ok);
    assert_eq!(player.gold, 700_000);
    assert_eq!(player.cosmetics.cloth_class_override, 4);

    // 5. Weapon glow hide: 100,000
    let (ok, _) =
        svc.handle_apply_cosmetic(&mut player, &pets, cfg, "衣橱测试", "weapon_glow:hide");
    assert!(ok);
    assert_eq!(player.gold, 600_000);
    assert_eq!(player.cosmetics.weapon_class_override, COSMETIC_HIDE);
    assert_eq!(
        encode_wire_class_override(player.cosmetics.weapon_class_override),
        WIRE_CLASS_HIDE
    );

    // 6. Standard aura tint: 100,000
    let (ok, _) = svc.handle_apply_cosmetic(&mut player, &pets, cfg, "衣橱测试", "aura_tint:5");
    assert!(ok);
    assert_eq!(player.gold, 500_000);
    assert_eq!(player.cosmetics.aura_tint, 5);

    // 7. Standard pet transmog: 100,000
    let (ok, _) = svc.handle_apply_cosmetic(&mut player, &pets, cfg, "衣橱测试", "pet:仙灵兽");
    assert!(ok);
    assert_eq!(player.gold, 400_000);
    assert_eq!(player.cosmetics.pet_skin_override, "仙灵兽");

    // 8. Mythic pet transmog: 300,000
    let (ok, _) = svc.handle_apply_cosmetic(&mut player, &pets, cfg, "衣橱测试", "pet:冬之仙子");
    assert!(ok);
    assert_eq!(player.gold, 100_000);
    assert_eq!(player.cosmetics.pet_skin_override, "冬之仙子");

    // 9. Insufficient gold rejected without mutating state
    let (ok, msg) = svc.handle_apply_cosmetic(&mut player, &pets, cfg, "衣橱测试", "pet:红斗篷");
    assert!(!ok);
    assert!(msg.contains("不足"));
    assert_eq!(player.gold, 100_000);
    assert_eq!(player.cosmetics.pet_skin_override, "冬之仙子");

    // 10. Invalid non-pet name rejected
    let (ok, _) = svc.handle_apply_cosmetic(&mut player, &pets, cfg, "衣橱测试", "pet:张大婶的鸡");
    assert!(!ok);
    assert_eq!(player.gold, 100_000);

    // 11. Free resets to default (0 钱)
    for key in [
        "cloth:0",
        "weapon:0",
        "mount:0",
        "cloth_aura:0",
        "weapon_glow:0",
        "aura_tint:0",
        "pet:",
    ] {
        let (ok, _) = svc.handle_apply_cosmetic(&mut player, &pets, cfg, "衣橱测试", key);
        assert!(ok, "reset {key} should succeed");
    }
    assert_eq!(player.gold, 100_000);
    assert_eq!(player.cosmetics, Default::default());
}

#[test]
fn exclusive_gold_only_unlock_and_free_reapply() {
    let (_, _, pets) = load_catalogues();
    let cfg = v3_config::current();
    let mut svc = V3RuntimeService::without_storage();
    let mut player = PlayerState {
        name: "典藏侠".into(),
        gold: 4_000_000,
        ..Default::default()
    };
    svc.ensure_player_record(&player);

    // Unowned exclusive tint cannot be applied directly
    let (ok, msg) = svc.handle_apply_cosmetic(&mut player, &pets, cfg, "典藏侠", "aura_tint:11");
    assert!(!ok);
    assert!(msg.contains("典藏限定"));

    // Insufficient gold cannot unlock
    let (ok, _) =
        svc.handle_unlock_cosmetic(&mut player, cfg, "典藏侠", "exclusive_hongmeng_gold");
    assert!(!ok);
    assert_eq!(player.gold, 4_000_000);

    // Fund 10,000,000 and unlock 鸿蒙紫金 (5,000,000)
    player.gold = 10_000_000;
    let (ok, _) =
        svc.handle_unlock_cosmetic(&mut player, cfg, "典藏侠", "exclusive_hongmeng_gold");
    assert!(ok);
    assert_eq!(player.gold, 5_000_000);
    assert_eq!(player.cosmetics.aura_tint, 11);
    assert_eq!(player.cosmetics.cloth_class_override, 4);

    // Switch back to original (free) then re-apply owned exclusive (free!)
    let (ok, _) = svc.handle_apply_cosmetic(&mut player, &pets, cfg, "典藏侠", "aura_tint:0");
    assert!(ok);
    assert_eq!(player.cosmetics.aura_tint, 0);
    let (ok, _) = svc.handle_apply_cosmetic(&mut player, &pets, cfg, "典藏侠", "aura_tint:11");
    assert!(ok);
    assert_eq!(player.gold, 5_000_000);
    assert_eq!(player.cosmetics.aura_tint, 11);

    // Also via `exclusive:<id>` shortcut (free!)
    let (ok, _) = svc.handle_apply_cosmetic(&mut player, &pets, cfg, "典藏侠", "reset_all");
    assert!(ok);
    let (ok, _) = svc.handle_apply_cosmetic(
        &mut player,
        &pets,
        cfg,
        "典藏侠",
        "exclusive:exclusive_hongmeng_gold",
    );
    assert!(ok);
    assert_eq!(player.gold, 5_000_000);
    assert_eq!(player.cosmetics.aura_tint, 11);
    assert_eq!(player.cosmetics.cloth_class_override, 4);
}

#[test]
fn equipment_transform_and_wedding_priority_preserved() {
    let (items, _, _) = load_catalogues();
    let mut player = PlayerState {
        name: "外观优先".into(),
        profession: Profession::Taoist,
        gender: Gender::Male,
        ..Default::default()
    };
    player.cosmetics.cloth_override = 9;
    player.cosmetics.weapon_override = 11;
    player.cosmetics.cloth_class_override = 4;
    player.cosmetics.weapon_class_override = 3;

    // Normal player gets wardrobe overrides
    crate::equipment::project_source_equipment_appearance(&mut player, &items);
    assert_eq!(player.cloth_appearance, 9);
    assert_eq!(player.weapon_appearance, 11);
    assert_eq!(player.cloth_class, 4);
    assert_eq!(player.weapon_class, 3);

    // Weapon hide clears weapon & weapon glow
    player.cosmetics.weapon_override = COSMETIC_HIDE;
    crate::equipment::project_source_equipment_appearance(&mut player, &items);
    assert_eq!(player.weapon_appearance, 0);
    assert_eq!(player.weapon_class, 0);

    // Transformed body (high byte 1..=6) takes priority
    player.cosmetics.weapon_override = 11;
    player.cloth_appearance = (2 << 8) | 1;
    crate::equipment::project_source_equipment_appearance(&mut player, &items);
    assert_eq!(player.cloth_appearance, (2 << 8) | 1);
    assert_eq!(player.weapon_appearance, 0);
    assert_eq!((player.cloth_class, player.weapon_class), (0, 0));

    // Wedding outfit (high byte 8, e.g. 珠联璧合) takes priority
    let mut outfit = items.new_slot("珠联璧合", 1).expect("wedding outfit in catalogue");
    outfit.item_class = 4;
    player.cloth_appearance = 0;
    player.inventory.equip[5] = Some(outfit);
    crate::equipment::project_source_equipment_appearance(&mut player, &items);
    assert_eq!(player.cloth_appearance >> 8, 8);
    assert_eq!((player.cloth_class, player.weapon_class), (0, 0));
}

#[test]
fn mount_transmog_preserves_real_speed_and_stats() {
    let (_, mounts, _) = load_catalogues();
    let base_mount = mounts.definition("苍松").expect("道家 1号坐骑");
    let top_mount = mounts.definition("烟波浩淼").expect("道家 10号坐骑");
    assert_ne!(base_mount.speed_bonus, top_mount.speed_bonus);

    let mut player = PlayerState {
        name: "骑乘幻化".into(),
        profession: Profession::Taoist,
        life: 500,
        mount_active: true,
        ..Default::default()
    };
    player.inventory.equip[8] = Some(ItemSlot {
        name: top_mount.name.clone(),
        kind: 7,
        quantity: 1,
        mount_tier: 5,
        ..Default::default()
    });
    assert!(mounts.synchronize_player(&mut player));
    let real_speed = player.speed;
    assert_eq!(player.mount_id, top_mount.mount_id);

    // Transmog visual to mount #1 (苍松) while keeping 烟波浩淼's real speed!
    player.cosmetics.mount_override = base_mount.mount_id;
    assert!(mounts.synchronize_player(&mut player));
    assert_eq!(player.mount_id, base_mount.mount_id);
    assert_eq!(player.speed, real_speed);
}

#[test]
fn pet_transmog_swaps_chr_including_105_fallback_and_keeps_16star_stats() {
    let (items, mounts, pets) = load_catalogues();
    let mut world = crate::world::World::new(
        std::collections::HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        mounts,
    );
    world.data_mut().items = items;
    world.data_mut().pets = pets;
    world
        .maps
        .insert("杭州城".into(), crate::world::MapInstance::new("杭州城".into()));
    let mut player = PlayerState {
        name: "宠幻测试".into(),
        map: "杭州城".into(),
        x: 400,
        y: 400,
        ..Default::default()
    };
    player.inventory.equip[9] = Some(ItemSlot {
        name: "齐天大圣".into(),
        kind: 8,
        quantity: 1,
        pet_level: 100,
        pet_life: 9_999,
        pet_faith: 150,
        pet_aptitude: 10,
        enchant: 16,
        item_class: 4,
        source_instance_id: 42,
        ..Default::default()
    });
    assert!(world.sync_owned_pet(&player));
    let map = world.maps.get("杭州城").expect("hangzhou");
    let orig_pet = map
        .npcs
        .iter()
        .find(|n| n.owner_name == "宠幻测试")
        .expect("pet spawned");
    let orig_life_max = orig_pet.template.life_max;
    let orig_atk = orig_pet.template.phys_atk;
    let orig_chr = orig_pet.template.chr_file.clone();

    let mut rx = world.maps.get("杭州城").unwrap().observe();

    // Transmog to 冬之仙子 -> swaps chr_file, broadcasts NpcChanged, keeps 16★ stats!
    player.cosmetics.pet_skin_override = "冬之仙子".into();
    assert!(world.sync_owned_pet(&player));
    let updated = world
        .maps
        .get("杭州城")
        .unwrap()
        .npcs
        .iter()
        .find(|n| n.owner_name == "宠幻测试")
        .expect("pet still present");
    assert_ne!(updated.template.chr_file, orig_chr);
    assert_eq!(updated.template.life_max, orig_life_max);
    assert_eq!(updated.template.phys_atk, orig_atk);
    // Real equipped item name (keying mythic passive) is untouched!
    assert_eq!(player.inventory.equip[9].as_ref().unwrap().name, "齐天大圣");
    assert_eq!(player.inventory.equip[9].as_ref().unwrap().enchant, 16);

    let broadcast = rx.try_recv().expect("NpcChanged broadcast");
    assert!(matches!(broadcast, S2cMsg::NpcChanged { .. }));

    // Transmog to 高乐 -> /char/动物/105.chr falls back to /char/动物/110.chr!
    player.cosmetics.pet_skin_override = "高乐".into();
    assert!(world.sync_owned_pet(&player));
    let gaole = world
        .maps
        .get("杭州城")
        .unwrap()
        .npcs
        .iter()
        .find(|n| n.owner_name == "宠幻测试")
        .expect("gaole transmog pet");
    assert_eq!(gaole.template.chr_file, "/char/动物/110.chr");
}

#[test]
fn wardrobe_record_backward_compat_and_save_roundtrip() {
    // Old JSON save without `wardrobe` field deserializes cleanly without bumping save version.
    let mut val = serde_json::to_value(crate::v3_store::V3PlayerRecord::default()).expect("to_value");
    val.as_object_mut().unwrap().remove("wardrobe");
    let legacy_json = serde_json::to_string(&val).expect("legacy json");
    let rec: crate::v3_store::V3PlayerRecord =
        serde_json::from_str(&legacy_json).expect("legacy v3 record loads");
    assert_eq!(rec.wardrobe, PlayerWardrobeState::default());

    // Round-trip populated wardrobe state
    let mut rec = rec;
    rec.wardrobe.cloth_override = 8;
    rec.wardrobe.aura_tint = 12;
    rec.wardrobe.pet_skin_override = "雪刃虎".into();
    rec.wardrobe
        .owned_exclusives
        .insert("exclusive_taichu_frost".into());
    let encoded = serde_json::to_string(&rec).expect("serialize");
    let decoded: crate::v3_store::V3PlayerRecord =
        serde_json::from_str(&encoded).expect("deserialize");
    assert_eq!(decoded.wardrobe, rec.wardrobe);

    // Aura tint palette lookup sanity
    assert_eq!(aura_tint_rgba(0), [1.0, 1.0, 1.0, 1.0]);
    assert_ne!(aura_tint_rgba(12), [1.0, 1.0, 1.0, 1.0]);
}

#[test]
fn live_inventory_npc_view_snapshot_and_v3_state_carry_wardrobe_fields() {
    use xlqy3_shared::encode::{decode_s2c, encode_s2c};
    use xlqy3_shared::v3::codec::{decode_state_frame, encode_state_frame};
    use xlqy3_shared::proto::wrapper::xlqy3::proto::{AnyS2c, S2cWrapper};

    let (items, mounts, pets) = load_catalogues();
    let cfg = v3_config::current();
    let mut svc = V3RuntimeService::without_storage();
    let mut player = PlayerState {
        name: "广播侠".into(),
        profession: Profession::Taoist,
        gender: Gender::Female,
        gold: 10_000_000,
        ..Default::default()
    };
    svc.ensure_player_record(&player);
    assert!(svc
        .handle_unlock_cosmetic(&mut player, cfg, "广播侠", "exclusive_jiutian_solar")
        .0);
    assert!(svc
        .handle_apply_cosmetic(&mut player, &pets, cfg, "广播侠", "weapon_glow:hide")
        .0);
    assert!(svc
        .handle_apply_cosmetic(&mut player, &pets, cfg, "广播侠", "cloth:10")
        .0);
    crate::equipment::project_source_equipment_appearance(&mut player, &items);

    // 1. S2cInventory carries class overrides & aura_tint
    let inv_msg = crate::session::inventory_update(&player);
    let inv_decoded = decode_s2c(&encode_s2c(&inv_msg)).expect("decode S2cInventory");
    match inv_decoded {
        S2cMsg::Inventory {
            cloth_appearance,
            cloth_class_override,
            weapon_class_override,
            aura_tint,
            ..
        } => {
            assert_eq!(cloth_appearance, 10);
            assert_eq!(cloth_class_override, 4);
            assert_eq!(weapon_class_override, WIRE_CLASS_HIDE);
            assert_eq!(aura_tint, 13);
        }
        other => panic!("expected Inventory, got {other:?}"),
    }

    // 2. NpcView (for NpcChanged) carries aura_tint & cloth_class
    let _ = mounts;
    let data = crate::world::test_data_with_items(items);
    let view = crate::world::player_view(&player, &data);
    assert_eq!(view.cloth_appearance, 10);
    assert_eq!(view.cloth_class, 4);
    assert_eq!(view.aura_tint, 13);

    // 3. Initial snapshot carries aura_tint on SnapChar, SnapEntity, and sprite.extra
    let snap_bytes = crate::snapshot::encode_world_snapshot(&player, &[view], None, &data, &[]);
    let wrap = flatbuffers::size_prefixed_root::<S2cWrapper>(&snap_bytes).expect("wrapper");
    assert_eq!(wrap.msg_type(), AnyS2c::S2cWorldSnapshot);
    let snap = wrap.msg_as_s2c_world_snapshot().expect("snapshot");
    let ch = snap.char().expect("char");
    assert_eq!(ch.aura_tint(), 13);
    assert_eq!(
        ch.sprite().and_then(|s| s.extra()),
        Some("cloth=10&weapon=0&cloth_class=4&aura_tint=13")
    );
    let ent = snap.entities().expect("entities").get(0);
    assert_eq!(ent.aura_tint(), 13);
    assert_eq!(
        ent.sprite().and_then(|s| s.extra()),
        Some("cloth=10&weapon=0&cloth_class=4&aura_tint=13")
    );

    // 4. S2cV3State carries full wardrobe state & exclusives
    let wire = svc.build_wire_summary(&player, 1_000, true, String::new());
    let decoded = decode_state_frame(&encode_state_frame(&wire)).expect("decode S2cV3State");
    let w = decoded.wardrobe.expect("wardrobe present");
    assert_eq!(w.cloth_override, 10);
    assert_eq!(w.cloth_class_override, 4);
    assert_eq!(w.weapon_class_override, COSMETIC_HIDE);
    assert_eq!(w.aura_tint, 13);
    assert!(w.owned_exclusives.contains(&"exclusive_jiutian_solar".to_owned()));
    assert_eq!(w.exclusives.len(), 3);
    assert!(w.exclusives.iter().any(|e| e.id == "exclusive_jiutian_solar" && e.owned));
}

#[test]
fn transmogged_pet_dual_identity_populates_npc_view_and_snap_entity_for_default_renamed_and_reset() {
    use xlqy3_shared::encode::{decode_s2c, encode_s2c};
    use xlqy3_shared::proto::wrapper::xlqy3::proto::{AnyS2c, S2cWrapper};

    let (items, mounts, pets) = load_catalogues();
    let mut world = crate::world::World::new(
        std::collections::HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        mounts,
    );
    world.data_mut().items = items;
    world.data_mut().pets = pets;
    world
        .maps
        .insert("杭州城".into(), crate::world::MapInstance::new("杭州城".into()));
    let mut player = PlayerState {
        name: "双标识测试".into(),
        map: "杭州城".into(),
        x: 640,
        y: 640,
        ..Default::default()
    };
    player.inventory.equip[9] = Some(ItemSlot {
        name: "齐天大圣".into(),
        kind: 8,
        quantity: 1,
        pet_level: 80,
        pet_life: 5_000,
        pet_faith: 120,
        source_instance_id: 77,
        ..Default::default()
    });
    player.cosmetics.pet_skin_override = "冬之仙子".into();

    // 1. Default-named transmogged pet -> NpcView + SnapEntity carry species & transmog_skin
    assert!(world.sync_owned_pet(&player));
    let pet_inst = world
        .maps
        .get("杭州城")
        .unwrap()
        .npcs
        .iter()
        .find(|n| n.owner_name == "双标识测试")
        .expect("pet spawned");
    let view = crate::world::npc_view(pet_inst);
    assert_eq!(view.name, "齐天大圣");
    assert_eq!(view.pet_species, "齐天大圣");
    assert_eq!(view.transmog_skin, "冬之仙子");

    // Wire round-trip via S2cMsg::NpcChanged
    let wire_msg = decode_s2c(&encode_s2c(&S2cMsg::NpcChanged { npc: view.clone() }))
        .expect("decode NpcChanged");
    match wire_msg {
        S2cMsg::NpcChanged { npc } => {
            assert_eq!(npc.pet_species, "齐天大圣");
            assert_eq!(npc.transmog_skin, "冬之仙子");
        }
        other => panic!("expected NpcChanged, got {other:?}"),
    }

    // Snapshot round-trip via SnapEntity
    let snap_bytes =
        crate::snapshot::encode_world_snapshot(&player, &[view], None, &world.data, &[]);
    let wrap = flatbuffers::size_prefixed_root::<S2cWrapper>(&snap_bytes).expect("wrapper");
    assert_eq!(wrap.msg_type(), AnyS2c::S2cWorldSnapshot);
    let ent = wrap
        .msg_as_s2c_world_snapshot()
        .unwrap()
        .entities()
        .unwrap()
        .get(0);
    assert_eq!(ent.name(), Some("齐天大圣"));
    assert_eq!(ent.pet_species(), Some("齐天大圣"));
    assert_eq!(ent.transmog_skin(), Some("冬之仙子"));

    // 2. Custom-renamed transmogged pet -> name is custom, pet_species stays "齐天大圣"
    player.inventory.equip[9].as_mut().unwrap().pet_name = "小乖乖".into();
    assert!(world.sync_owned_pet(&player));
    let renamed_inst = world
        .maps
        .get("杭州城")
        .unwrap()
        .npcs
        .iter()
        .find(|n| n.owner_name == "双标识测试")
        .expect("renamed pet");
    let renamed_view = crate::world::npc_view(renamed_inst);
    assert_eq!(renamed_view.name, "小乖乖");
    assert_eq!(renamed_view.pet_species, "齐天大圣");
    assert_eq!(renamed_view.transmog_skin, "冬之仙子");

    // 3. Reset transmog -> transmog_skin clears to "", pet_species remains "齐天大圣"
    player.cosmetics.pet_skin_override.clear();
    assert!(world.sync_owned_pet(&player));
    let reset_inst = world
        .maps
        .get("杭州城")
        .unwrap()
        .npcs
        .iter()
        .find(|n| n.owner_name == "双标识测试")
        .expect("reset pet");
    let reset_view = crate::world::npc_view(reset_inst);
    assert_eq!(reset_view.name, "小乖乖");
    assert_eq!(reset_view.pet_species, "齐天大圣");
    assert!(reset_view.transmog_skin.is_empty());
}
