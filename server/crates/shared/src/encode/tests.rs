#![cfg(test)]

use super::enum_maps::*;
use flatbuffers::FlatBufferBuilder;
use super::*;
use crate::models::{
    CharBrief as ModelCharBrief, NpcView as ModelNpcView, Profession as ModelProfession,
};

#[test]
fn map_request_round_trips_without_changing_existing_union_ids() {
    // Arrange
    let expected = C2sMsg::MapRequest {
        request_id: 41,
        map: "杭州城".into(),
    };

    // Act
    let decoded = decode_c2s(&encode_c2s(&expected)).expect("typed map request");

    // Assert
    assert!(matches!(
        decoded,
        C2sMsg::MapRequest { request_id: 41, map } if map == "杭州城"
    ));
    assert_eq!(AnyC2s::C2sMapRequest.0, 94);
    assert_eq!(AnyC2s::C2sPathRequest.0, 95);
    assert_eq!(AnyS2c::S2cMapResource.0, 64);
    assert_eq!(AnyS2c::S2cPathResponse.0, 65);
    assert_eq!(AnyS2c::S2cResourceError.0, 86);
}

#[test]
fn strict_mounted_path_request_round_trips_coordinates_and_id() {
    // Arrange
    let expected = C2sMsg::PathRequest {
        request_id: 42,
        map: "杭州城".into(),
        start_x: 12,
        start_y: 34,
        end_x: 56,
        end_y: 78,
        mounted: true,
        strict_source: true,
    };

    // Act
    let decoded = decode_c2s(&encode_c2s(&expected)).expect("typed path request");

    // Assert
    assert!(matches!(
        decoded,
        C2sMsg::PathRequest {
            request_id: 42,
            map,
            start_x: 12,
            start_y: 34,
            end_x: 56,
            end_y: 78,
            mounted: true,
            strict_source: true,
        } if map == "杭州城"
    ));
    assert_eq!(AnyC2s::C2sPathRequest.0, AnyC2s::C2sMapRequest.0 + 1);
}

#[test]
fn zero_resource_request_id_is_rejected() {
    // Arrange
    let request = C2sMsg::MapRequest {
        request_id: 0,
        map: "杭州城".into(),
    };

    // Act
    let result = decode_c2s(&encode_c2s(&request));

    // Assert
    assert!(result.is_err());
}

#[test]
fn out_of_range_path_coordinate_is_rejected_before_gameplay() {
    // Arrange
    let mut builder = FlatBufferBuilder::new();
    let map = builder.create_string("杭州城");
    let start = assistant_gen::MapCoord::new(-1, 34);
    let end = assistant_gen::MapCoord::new(56, 78);
    let request = assistant_gen::C2sPathRequest::create(
        &mut builder,
        &assistant_gen::C2sPathRequestArgs {
            request_id: 45,
            map: Some(map),
            start: Some(&start),
            end: Some(&end),
            mounted: false,
            strict_source: true,
        },
    );
    let wrapper = C2sWrapper::create(
        &mut builder,
        &C2sWrapperArgs {
            msg_type: AnyC2s::C2sPathRequest,
            msg: Some(request.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);

    // Act
    let result = decode_c2s(builder.finished_data());

    // Assert
    assert!(result.is_err());
}

fn source_npc_view() -> ModelNpcView {
    ModelNpcView {
        id: "entity/npc-spawn/华东/杭州城/199".into(),
        template_id: "npc-template/npc-list/东施".into(),
        spawn_id: "npc-spawn/华东/杭州城/199".into(),
        entity_kind: ModelEntityKind::FriendlyNpc,
        chr_file: "/char/城镇/路人/夫人01.chr".into(),
        direction: 1,
        state: ModelEntityState::Stand,
        interaction: ModelEntityInteraction::Talk,
        monster_grade: ModelMonsterGrade::White,
        boss_kind: ModelBossKind::NotBoss,
        anchor_x: 160,
        anchor_y: 180,
        has_anchor: true,
        home_x: 12446,
        home_y: 9516,
        name: "东施".into(),
        x: 12446,
        y: 9516,
        level: 1,
        hp: 100,
        hp_max: 100,
        element: RustWuXing::None,
        profession: 0,
        gender: 0,
        asc_class: ModelAscClass::Mortal,
        menpai: String::new(),
        guild_name: String::new(),
        guild_title: String::new(),
        pk: 0,
        honor: 0,
        mounted: false,
        mount_id: 0,
        speed: 0,
        flying: false,
        owner_name: String::new(),
        on_sale: false,
        sale_ad: String::new(),
        cloth_appearance: 0,
        weapon_appearance: 0,
        cloth_class: 0,
        weapon_class: 0,
        mount_appearance: None,
        hidden: false,
        active_title: String::new(),
        active_title_tier: 0,
        aura_tint: 0,
        pet_species: String::new(),
        transmog_skin: String::new(),
    }
}

fn occurrences(haystack: &[u8], needle: &[u8]) -> usize {
    haystack
        .windows(needle.len())
        .filter(|window| *window == needle)
        .count()
}

fn two_monsters_of_one_template() -> Vec<ModelNpcView> {
    let first = ModelNpcView {
        id: "entity/npc-spawn/华东/七星洞二层/001".into(),
        spawn_id: "npc-spawn/华东/七星洞二层/001".into(),
        template_id: "npc-template/npc-list/毒蜘蛛".into(),
        chr_file: "/char/怪物/毒蜘蛛.chr".into(),
        name: "毒蜘蛛".into(),
        ..source_npc_view()
    };
    let second = ModelNpcView {
        id: "entity/npc-spawn/华东/七星洞二层/002".into(),
        spawn_id: "npc-spawn/华东/七星洞二层/002".into(),
        x: first.x + 64,
        ..first.clone()
    };
    vec![first, second]
}

#[test]
fn npc_visibility_writes_each_repeated_string_once() {
    // Arrange
    let npcs = two_monsters_of_one_template();
    let message = S2cMsg::NpcVisibility {
        map_id: "七星洞二层".into(),
        origin_x: 1_000,
        origin_y: 800,
        npcs: npcs.clone(),
        items: Vec::new(),
    };

    // Act
    let frame = encode_s2c(&message);

    // Assert
    assert_eq!(occurrences(&frame, npcs[0].chr_file.as_bytes()), 1);
    assert_eq!(occurrences(&frame, npcs[0].template_id.as_bytes()), 1);
    // Once each inside the template id, the chr path and the name.
    assert_eq!(occurrences(&frame, "毒蜘蛛".as_bytes()), 3);
}

#[test]
fn npc_visibility_with_shared_strings_decodes_every_npc_whole() {
    // Arrange
    let npcs = two_monsters_of_one_template();
    let frame = encode_s2c(&S2cMsg::NpcVisibility {
        map_id: "七星洞二层".into(),
        origin_x: 1_000,
        origin_y: 800,
        npcs: npcs.clone(),
        items: Vec::new(),
    });

    // Act
    let decoded = decode_s2c(&frame).expect("decode visibility");

    // Assert
    let S2cMsg::NpcVisibility { npcs: decoded, .. } = decoded else {
        panic!("not a visibility frame: {decoded:?}");
    };
    assert_eq!(decoded, npcs);
}

#[test]
fn forced_attack_round_trips_as_a_forced_c2s_attack() {
    // Arrange
    let expected = C2sMsg::ForcedAttack { x: 1_056, y: 624 };

    // Act
    let decoded = decode_c2s(&encode_c2s(&expected)).expect("decode forced attack");

    // Assert
    assert!(matches!(decoded, C2sMsg::ForcedAttack { x: 1_056, y: 624 }));
}

#[test]
fn targeted_attack_still_decodes_as_a_plain_attack() {
    // Arrange
    let expected = C2sMsg::Attack {
        target_id: "entity/npc-spawn/test/enemy".into(),
    };

    // Act
    let decoded = decode_c2s(&encode_c2s(&expected)).expect("decode attack");

    // Assert
    assert!(matches!(
        decoded,
        C2sMsg::Attack { ref target_id } if target_id == "entity/npc-spawn/test/enemy"
    ));
}

#[test]
fn resource_action_is_a_typed_protocol_round_trip() {
    for interaction in [ModelEntityInteraction::Dig, ModelEntityInteraction::Gather] {
        let expected = C2sMsg::ResourceAction {
            npc_id: "entity/npc-spawn/华东/杭州城/resource-001".into(),
            interaction,
        };
        let decoded = decode_c2s(&encode_c2s(&expected)).expect("decode typed resource action");
        assert!(matches!(
            decoded,
            C2sMsg::ResourceAction {
                ref npc_id,
                interaction: decoded_interaction,
            } if npc_id == "entity/npc-spawn/华东/杭州城/resource-001"
                && decoded_interaction == interaction
        ));
    }
}

#[test]
fn debug_actor_preview_template_id_is_a_typed_protocol_round_trip() {
    let expected = "npc-template/npc-list/九尾狐妖";
    let decoded = decode_c2s(&encode_c2s(&C2sMsg::DebugActorBars {
        template_id: expected.into(),
        pet_combat: true,
        lethal_preview: true,
        engage_existing_actor: false,
        expected_actor_id: String::new(),
        expected_actor_x: 0,
        expected_actor_y: 0,
    }))
    .expect("decode debug actor preview");
    assert!(matches!(
        decoded,
        C2sMsg::DebugActorBars {
            ref template_id,
            pet_combat: true,
            lethal_preview: true,
            engage_existing_actor: false,
            ..
        }
            if template_id == expected
    ));
}

#[test]
fn debug_existing_actor_engagement_preserves_typed_identity_and_coordinates() {
    // Arrange
    let expected_actor_id = "entity/npc-spawn/debug-combat-showcase/蓝灵兽/000";
    let request = C2sMsg::DebugActorBars {
        template_id: String::new(),
        pet_combat: false,
        lethal_preview: false,
        engage_existing_actor: true,
        expected_actor_id: expected_actor_id.into(),
        expected_actor_x: 9_120,
        expected_actor_y: 9_328,
    };

    // Act
    let decoded = decode_c2s(&encode_c2s(&request)).expect("typed debug engage request");

    // Assert
    assert!(matches!(decoded, C2sMsg::DebugActorBars {
        template_id, pet_combat: false, lethal_preview: false,
        engage_existing_actor: true, expected_actor_id: id,
        expected_actor_x: 9_120, expected_actor_y: 9_328,
    } if template_id.is_empty() && id == expected_actor_id));
}

#[test]
fn debug_skill_fixture_is_a_typed_protocol_round_trip() {
    let decoded = decode_c2s(&encode_c2s(&C2sMsg::DebugSkillFixture {
        skill_id: "道家/符术/007".into(),
        level: 3,
        player_dead: true,
        player_level: 19,
        learned: false,
    }))
    .expect("decode debug skill fixture");
    assert!(matches!(
        decoded,
        C2sMsg::DebugSkillFixture {
            ref skill_id,
            level: 3,
            player_dead: true,
            player_level: 19,
            learned: false,
        } if skill_id == "道家/符术/007"
    ));
}

#[test]
fn portrait_and_team_controls_are_typed_protocol_round_trips() {
    assert!(matches!(
        decode_c2s(&encode_c2s(&C2sMsg::SetPortrait { portrait: 50 }))
            .expect("decode portrait command"),
        C2sMsg::SetPortrait { portrait: 50 }
    ));

    for (kind, expected_target, mode) in [
        (ModelTeamControlKind::Create, "", 0),
        (ModelTeamControlKind::RejectInvite, "Leader", 0),
        (ModelTeamControlKind::TransferLeader, "Member", 0),
        (ModelTeamControlKind::SetExpMode, "", 1),
        (ModelTeamControlKind::SetItemMode, "", 2),
        (ModelTeamControlKind::InspectAttributes, "Member", 0),
        (ModelTeamControlKind::InspectEquipment, "Member", 0),
        (ModelTeamControlKind::InspectCoordinates, "Member", 0),
        (ModelTeamControlKind::Apply, "Leader", 0),
        (ModelTeamControlKind::AcceptApplication, "Applicant", 0),
        (ModelTeamControlKind::RejectApplication, "Applicant", 0),
    ] {
        let decoded = decode_c2s(&encode_c2s(&C2sMsg::TeamControl {
            kind,
            target: expected_target.into(),
            mode,
        }))
        .expect("decode team control");
        assert!(matches!(
            decoded,
            C2sMsg::TeamControl {
                kind: decoded_kind,
                ref target,
                mode: decoded_mode,
            } if decoded_kind == kind
                && target == expected_target
                && decoded_mode == mode
        ));
    }
}

#[test]
fn vending_words_are_typed_protocol_round_trips() {
    // Arrange
    let post = C2sMsg::VendingCommand {
        command: ModelVendingCommand::PostWord,
        target_id: "entity/player/摊主甲".into(),
        slot: 0,
        unit_price: 0,
        advertisement: "还有货吗".into(),
    };
    let snapshot = S2cMsg::VendingWords {
        seller_id: "entity/player/摊主甲".into(),
        seller_name: "摊主甲".into(),
        words: vec![ModelVendingWord {
            author: "留言人乙".into(),
            word: "还有货吗".into(),
        }],
    };

    // Act
    let decoded_post = decode_c2s(&encode_c2s(&post)).expect("decode vending word post");
    let decoded_snapshot =
        decode_s2c(&encode_s2c(&snapshot)).expect("decode vending words snapshot");

    // Assert
    assert!(matches!(
        decoded_post,
        C2sMsg::VendingCommand {
            command: ModelVendingCommand::PostWord,
            ref target_id,
            slot: 0,
            unit_price: 0,
            ref advertisement,
        } if target_id == "entity/player/摊主甲" && advertisement == "还有货吗"
    ));
    assert!(matches!(
        decoded_snapshot,
        S2cMsg::VendingWords {
            ref seller_id,
            ref seller_name,
            ref words,
        } if seller_id == "entity/player/摊主甲"
            && seller_name == "摊主甲"
            && words == &vec![ModelVendingWord {
                author: "留言人乙".into(),
                word: "还有货吗".into(),
            }]
    ));
}

#[test]
fn private_team_inspection_is_a_complete_protocol_round_trip() {
    let inspected_item = ModelItemSlot {
        name: "天眼符".into(),
        quantity: 2,
        kind: 13,
        ..ModelItemSlot::default()
    };
    let inspection = ModelTeamInspection {
        kind: ModelTeamInspectionKind::Equipment,
        name: "队员乙".into(),
        map_id: "杭州城".into(),
        x: 12_345,
        y: 23_456,
        gender: ModelGender::Female,
        portrait: 50,
        profession: ModelProfession::Scholar,
        asc_class: 3,
        asc_path: 2,
        level: 88,
        exp: 987_654_321,
        numen: 31,
        fame: 32,
        honor: 33,
        rank: 34,
        flower: "青莲".into(),
        married: true,
        partner: "伴侣".into(),
        favor: 35,
        master: "师尊".into(),
        prentice: "门徒".into(),
        details_visible: true,
        strength: 41,
        celerity: 42,
        body: 43,
        soul: 44,
        base_pts: 45,
        attack_wu_xing: RustWuXing::Fire,
        defend_wu_xing: RustWuXing::Water,
        phys_atk: 51,
        phys_def: 52,
        magic_atk: 53,
        magic_def: 54,
        fire_atk: 55,
        fire_def: 56,
        lightning_atk: 57,
        lightning_def: 58,
        ice_atk: 59,
        ice_def: 60,
        poison_atk: 61,
        poison_def: 62,
        accuracy: 63,
        dodge: 64,
        life: 65,
        life_max: 66,
        thew: 67,
        thew_max: 68,
        mana: 69,
        mana_max: 70,
        equip: vec![Some(inspected_item.clone()), None],
        bag: vec![None, Some(inspected_item.clone())],
        gold: 71,
    };
    let decoded = decode_s2c(&encode_s2c(&S2cMsg::TeamUpdate {
        leader: "队长甲".into(),
        members: Vec::new(),
        exp_mode: 1,
        item_mode: 2,
        inspection: Some(Box::new(inspection)),
    }))
    .expect("decode private team inspection");

    let S2cMsg::TeamUpdate {
        leader,
        exp_mode,
        item_mode,
        inspection: Some(inspection),
        ..
    } = decoded
    else {
        panic!("decoded message is not a private team inspection");
    };
    assert_eq!(leader, "队长甲");
    assert_eq!((exp_mode, item_mode), (1, 2));
    assert_eq!(inspection.kind, ModelTeamInspectionKind::Equipment);
    assert_eq!(inspection.name, "队员乙");
    assert_eq!(inspection.map_id, "杭州城");
    assert_eq!((inspection.x, inspection.y), (12_345, 23_456));
    assert_eq!(inspection.gender, ModelGender::Female);
    assert_eq!(inspection.portrait, 50);
    assert_eq!(inspection.profession, ModelProfession::Scholar);
    assert_eq!(
        (inspection.attack_wu_xing, inspection.defend_wu_xing),
        (RustWuXing::Fire, RustWuXing::Water),
    );
    assert_eq!((inspection.phys_atk, inspection.poison_def), (51, 62));
    assert_eq!(inspection.equip, vec![Some(inspected_item.clone()), None]);
    assert_eq!(inspection.bag, vec![None, Some(inspected_item)]);
    assert_eq!(inspection.gold, 71);
}

#[test]
fn a_retired_offline_trust_request_is_not_a_command() {
    // Arrange
    let mut fbb = FlatBufferBuilder::new();
    let request = assistant_gen::C2sTrustManage::create(&mut fbb, &Default::default());
    let wrapper = C2sWrapper::create(
        &mut fbb,
        &C2sWrapperArgs {
            msg_type: AnyC2s::C2sTrustManage,
            msg: Some(request.as_union_value()),
        },
    );
    fbb.finish_size_prefixed(wrapper, None);

    // Act
    let decoded = decode_c2s(fbb.finished_data());

    // Assert
    assert!(decoded.is_err());
}

#[test]
fn character_sex_survives_the_protocol_sentinel_offset() {
    for gender in [ModelGender::Male, ModelGender::Female] {
        let encoded = encode_s2c(&S2cMsg::LoginOk {
            chars: vec![ModelCharBrief {
                name: "test".into(),
                level: 1,
                profession: ModelProfession::Buddhist,
                gender,
                map: "杭州城".into(),
                portrait: 5,
            }],
        });
        let decoded = decode_s2c(&encoded).expect("decode login");
        match decoded {
            S2cMsg::LoginOk { chars } => {
                assert_eq!(chars[0].gender, gender);
                assert_eq!(chars[0].portrait, 5);
            }
            other => panic!("unexpected message: {other:?}"),
        }
    }
}

#[test]
fn create_character_request_preserves_raw_selection_values() {
    for (gender, portrait, profession) in [
        (0, 5, 2),
        (256, 256, 256),
        (u16::MAX, u16::MAX - 1, u16::MAX - 2),
    ] {
        let encoded = encode_c2s(&C2sMsg::CreateChar {
            name: "new-character".into(),
            gender,
            portrait,
            profession,
        });
        let decoded = decode_c2s(&encoded).expect("decode create-character request");

        match decoded {
            C2sMsg::CreateChar {
                name,
                gender: decoded_gender,
                portrait: decoded_portrait,
                profession: decoded_profession,
            } => {
                assert_eq!(name, "new-character");
                assert_eq!(decoded_gender, gender);
                assert_eq!(decoded_portrait, portrait);
                assert_eq!(decoded_profession, profession);
            }
            other => panic!("unexpected message: {other:?}"),
        }
    }
}

#[test]
fn character_lobby_results_are_typed_round_trips() {
    let character = ModelCharBrief {
        name: "created-character".into(),
        level: 1,
        profession: ModelProfession::Taoist,
        gender: ModelGender::Female,
        map: "start-map".into(),
        portrait: 4,
    };
    let decoded = decode_s2c(&encode_s2c(&S2cMsg::CreateCharResult {
        ok: true,
        reason: String::new(),
        character: Some(character),
    }))
    .expect("decode successful create-character result");
    match decoded {
        S2cMsg::CreateCharResult {
            ok,
            reason,
            character: Some(character),
        } => {
            assert!(ok);
            assert!(reason.is_empty());
            assert_eq!(character.name, "created-character");
            assert_eq!(character.level, 1);
            assert_eq!(character.profession, ModelProfession::Taoist);
            assert_eq!(character.gender, ModelGender::Female);
            assert_eq!(character.map, "start-map");
            assert_eq!(character.portrait, 4);
        }
        other => panic!("unexpected message: {other:?}"),
    }

    let decoded = decode_s2c(&encode_s2c(&S2cMsg::CreateCharResult {
        ok: false,
        reason: "invalid-profession".into(),
        character: None,
    }))
    .expect("decode rejected create-character result");
    assert!(matches!(
        decoded,
        S2cMsg::CreateCharResult {
            ok: false,
            ref reason,
            character: None,
        } if reason == "invalid-profession"
    ));

    let decoded = decode_s2c(&encode_s2c(&S2cMsg::SelectCharFail {
        reason: "character-not-found".into(),
    }))
    .expect("decode select-character failure");
    assert!(matches!(
        decoded,
        S2cMsg::SelectCharFail { ref reason } if reason == "character-not-found"
    ));
}

#[test]
fn delete_character_request_is_a_typed_round_trip() {
    // Arrange
    let request = C2sMsg::DeleteChar {
        name: "旧角色".into(),
    };

    // Act
    let decoded = decode_c2s(&encode_c2s(&request)).expect("decode delete-character request");

    // Assert
    assert!(matches!(decoded, C2sMsg::DeleteChar { ref name } if name == "旧角色"));
}

#[test]
fn delete_character_result_is_a_typed_round_trip() {
    // Arrange
    let result = S2cMsg::DeleteCharResult {
        ok: false,
        reason: "请先退出帮派再删除角色".into(),
        name: "旧角色".into(),
    };

    // Act
    let decoded = decode_s2c(&encode_s2c(&result)).expect("decode delete-character result");

    // Assert
    assert!(matches!(
        decoded,
        S2cMsg::DeleteCharResult { ok: false, ref reason, ref name }
            if reason == "请先退出帮派再删除角色" && name == "旧角色"
    ));
}

#[test]
fn npc_identity_survives_snapshot_protocol_round_trip() {
    let mut expected = source_npc_view();
    expected.flying = true;
    expected.entity_kind = ModelEntityKind::Pet;
    expected.owner_name = "主人".into();
    let encoded = encode_s2c(&S2cMsg::EnterMap {
        map_id: "杭州城".into(),
        x: 8142,
        y: 7777,
        direction: Some(5),
        npcs: vec![expected.clone()],
        items: vec![],
        pk_mode: 4,
        portals: vec![],
    });
    let decoded = decode_s2c(&encoded).expect("decode map snapshot");

    match decoded {
        S2cMsg::EnterMap {
            npcs,
            pk_mode,
            direction,
            ..
        } => {
            assert_eq!(direction, Some(5));
            assert_eq!(pk_mode, 4);
            assert_eq!(npcs[0].id, expected.id);
            assert_eq!(npcs[0].template_id, expected.template_id);
            assert_eq!(npcs[0].spawn_id, expected.spawn_id);
            assert_eq!(npcs[0].entity_kind, expected.entity_kind);
            assert_eq!(npcs[0].chr_file, expected.chr_file);
            assert_eq!(npcs[0].direction, expected.direction);
            assert_eq!(npcs[0].state, expected.state);
            assert_eq!(npcs[0].interaction, expected.interaction);
            assert_eq!(npcs[0].monster_grade, expected.monster_grade);
            assert_eq!(npcs[0].boss_kind, expected.boss_kind);
            assert_eq!((npcs[0].anchor_x, npcs[0].anchor_y), (160, 180));
            assert!(npcs[0].has_anchor);
            assert_eq!((npcs[0].home_x, npcs[0].home_y), (12446, 9516));
            assert_eq!(npcs[0].name, expected.name);
            assert!(npcs[0].flying);
            assert_eq!(npcs[0].owner_name, "主人");
        }
        other => panic!("unexpected message: {other:?}"),
    }
}

#[test]
fn live_map_pk_mode_is_a_typed_round_trip() {
    let expected = S2cMsg::MapPkMode {
        map_id: "小比武场".into(),
        pk_mode: 3,
    };
    let decoded = decode_s2c(&encode_s2c(&expected)).expect("decode map PK mode");
    assert!(matches!(
        decoded,
        S2cMsg::MapPkMode {
            ref map_id,
            pk_mode: 3,
        } if map_id == "小比武场"
    ));
}

#[test]
fn authoritative_dialogue_node_and_stable_choice_response_are_typed_round_trips() {
    let choice = ModelDialogueChoice {
        id: "62f447c16d3eeef7e95c0d2e".into(),
        label: "好,我这就去帮你找镜子.".into(),
        columns: Vec::new(),
        source_ordinal: 1,
    };
    let presentation = ModelDialoguePresentation {
        portrait_kind: ModelDialoguePortraitKind::Protagonist,
        speaker_text: "远客：".into(),
        resolved_portrait: "head/主角/女主角/037.img".into(),
        portrait_loaded: true,
        pages: vec![ModelDialoguePage {
            source_start: 0,
            source_end: 2,
            plain_text: "好".into(),
            glyphs: vec![ModelDialogueGlyph {
                source_offset: 0,
                x: 0,
                line: 0,
                advance: 12,
                font_index: 1234,
                color_rgb: 0xff8000,
            }],
        }],
    };
    let decoded = decode_s2c(&encode_s2c(&S2cMsg::DialogueNode {
        interaction_id: "interaction-opaque".into(),
        node_id: "0e84ed22b3f6a43b654f18f3".into(),
        npc_id: "entity/npc-spawn/华东/杭州城/199".into(),
        kind: ModelDialogueNodeKind::Choice,
        speaker: "主角".into(),
        portrait: "主角".into(),
        text: String::new(),
        choices: vec![choice.clone()],
        input_max_bytes: 0,
        requires_response: true,
        allow_cancel: false,
        password_input: false,
        presentation: presentation.clone(),
    }))
    .expect("decode authoritative dialogue node");
    assert!(matches!(
        decoded,
        S2cMsg::DialogueNode {
            ref interaction_id,
            ref node_id,
            kind: ModelDialogueNodeKind::Choice,
            ref choices,
            presentation: ref actual_presentation,
            ..
        } if interaction_id == "interaction-opaque"
            && node_id == "0e84ed22b3f6a43b654f18f3"
            && choices == &vec![choice]
            && actual_presentation == &presentation
    ));

    let response = C2sMsg::DialogueResponse {
        interaction_id: "interaction-opaque".into(),
        node_id: "0e84ed22b3f6a43b654f18f3".into(),
        kind: ModelDialogueResponseKind::Choose,
        choice_id: "62f447c16d3eeef7e95c0d2e".into(),
        input_value: String::new(),
    };
    let decoded = decode_c2s(&encode_c2s(&response)).expect("decode dialogue response");
    assert!(matches!(
        decoded,
        C2sMsg::DialogueResponse {
            ref interaction_id,
            ref node_id,
            kind: ModelDialogueResponseKind::Choose,
            ref choice_id,
            ref input_value,
        } if interaction_id == "interaction-opaque"
            && node_id == "0e84ed22b3f6a43b654f18f3"
            && choice_id == "62f447c16d3eeef7e95c0d2e"
            && input_value.is_empty()
    ));
}

#[test]
fn source_text_input_node_and_submission_are_typed_round_trips() {
    let node = S2cMsg::DialogueNode {
        interaction_id: "source-item-capability".into(),
        node_id: "source-input:script-id:3".into(),
        npc_id: String::new(),
        kind: ModelDialogueNodeKind::Input,
        speaker: "主角".into(),
        portrait: "主角".into(),
        text: "请输入您想恢复的角色名称".into(),
        choices: Vec::new(),
        input_max_bytes: 16,
        requires_response: true,
        allow_cancel: true,
        password_input: true,
        presentation: ModelDialoguePresentation::default(),
    };
    assert!(matches!(
        decode_s2c(&encode_s2c(&node)).expect("decode source input node"),
        S2cMsg::DialogueNode {
            kind: ModelDialogueNodeKind::Input,
            ref text,
            input_max_bytes: 16,
            password_input: true,
            ..
        } if text == "请输入您想恢复的角色名称"
    ));

    let response = C2sMsg::DialogueResponse {
        interaction_id: "source-item-capability".into(),
        node_id: "source-input:script-id:3".into(),
        kind: ModelDialogueResponseKind::SubmitInput,
        choice_id: String::new(),
        input_value: "被删角色".into(),
    };
    assert!(matches!(
        decode_c2s(&encode_c2s(&response)).expect("decode source input submission"),
        C2sMsg::DialogueResponse {
            kind: ModelDialogueResponseKind::SubmitInput,
            ref input_value,
            ..
        } if input_value == "被删角色"
    ));
}

#[test]
fn source_choice_table_columns_lifecycle_and_cancel_are_typed_round_trips() {
    let row = ModelDialogueChoice {
        id: "source-choice-table-row:script:14:1:1".into(),
        label: "查询".into(),
        columns: vec!["查询".into(), "10-18级任务".into(), " ".into()],
        source_ordinal: 1,
    };
    let node = S2cMsg::DialogueNode {
        interaction_id: "source-table-capability".into(),
        node_id: "source-choice-table:script:14:1".into(),
        npc_id: "npc/知百事".into(),
        kind: ModelDialogueNodeKind::ChoiceTable,
        speaker: String::new(),
        portrait: String::new(),
        text: "选择要查询的任务".into(),
        choices: vec![row.clone()],
        input_max_bytes: 0,
        requires_response: false,
        allow_cancel: true,
        password_input: false,
        presentation: ModelDialoguePresentation::default(),
    };
    assert!(matches!(
        decode_s2c(&encode_s2c(&node)).expect("decode source choice table"),
        S2cMsg::DialogueNode {
            kind: ModelDialogueNodeKind::ChoiceTable,
            ref choices,
            requires_response: false,
            allow_cancel: true,
            ..
        } if choices == &vec![row]
    ));

    let response = C2sMsg::DialogueResponse {
        interaction_id: "source-table-capability".into(),
        node_id: "source-choice-table:script:14:1".into(),
        kind: ModelDialogueResponseKind::Cancel,
        choice_id: String::new(),
        input_value: String::new(),
    };
    assert!(matches!(
        decode_c2s(&encode_c2s(&response)).expect("decode source table cancel"),
        C2sMsg::DialogueResponse {
            kind: ModelDialogueResponseKind::Cancel,
            ref choice_id,
            ref input_value,
            ..
        } if choice_id.is_empty() && input_value.is_empty()
    ));
}

#[test]
fn deprecated_quiz_command_still_decodes_for_a_polite_refusal() {
    // The quiz was removed (2026-11-19) but C2sQuestionCommand stays in the
    // append-only schema; the server must still decode it to refuse it.
    let command = C2sMsg::QuestionCommand {
        kind: ModelQuestionCommandKind::Answer,
        source_index: 32_412,
        answer: 5,
        invitation_id: String::new(),
    };
    assert!(matches!(
        decode_c2s(&encode_c2s(&command)).expect("decode question command"),
        C2sMsg::QuestionCommand {
            kind: ModelQuestionCommandKind::Answer,
            source_index: 32_412,
            answer: 5,
            invitation_id,
        }
            if invitation_id.is_empty()
    ));

}

#[test]
fn durable_task_snapshot_and_revisioned_command_are_typed_round_trips() {
    let snapshot = S2cMsg::TaskSnapshot {
        transition_seq: 9,
        server_time_epoch_seconds: 1_000,
        records: vec![ModelTaskLifecycleRecord {
            id: "【启缘篇】东施借镜".into(),
            title: "东施借镜".into(),
            status: ModelTaskLifecycleStatus::Active,
            step: 1,
            cycle: 1,
            completion_count: 0,
            repeatable: false,
            failure_reason: String::new(),
            revision: 9,
            task_type: "新手任务".into(),
            npc_names: vec!["严老汉".into()],
            requirement_text: "消灭花蝴蝶".into(),
            description: "帮助严老汉".into(),
            reward_text: "经验：根据等级奖励".into(),
            activity: true,
            activity_map: "仙霞岭".into(),
            hierarchy: vec!["【启缘篇】".into(), "第一章".into()],
        }],
        objectives: vec![ModelTaskObjectiveRecord {
            id: "mirror-kill".into(),
            task_id: "【启缘篇】东施借镜".into(),
            cycle: 1,
            step: 1,
            kind: ModelTaskObjectiveKind::Kill,
            target: "土豹".into(),
            required: 2,
            progress: 1,
            complete: false,
            revision: 9,
        }],
        variables: vec![("东施借镜".into(), 1)],
        strings: vec![("T东施借镜".into(), "2026-7-25 10:00:00".into())],
        source_logs: vec![("后接任务".into(), 1), ("先名字任务".into(), 3)],
        source_kill_counts: vec![("土豹".into(), 1)],
        timers: vec![ModelTaskPresentationTimer {
            id: "source-timer:【启缘篇】东施借镜:1".into(),
            task_id: "【启缘篇】东施借镜".into(),
            cycle: 1,
            step: 1,
            duration_seconds: 900,
            source_key: "t".into(),
            started_at_epoch_seconds: 100,
            deadline_epoch_seconds: 1_000,
            reliability_deviation: true,
            revision: 9,
        }],
        first_inventory_counts: vec![("药草".into(), 2)],
    };
    let decoded = decode_s2c(&encode_s2c(&snapshot)).unwrap();
    assert!(matches!(
        decoded,
        S2cMsg::TaskSnapshot {
            transition_seq: 9,
            server_time_epoch_seconds: 1_000,
            ref records,
            ref objectives,
            ref variables,
            ref strings,
            ref source_logs,
            ref source_kill_counts,
            ref timers,
            ref first_inventory_counts,
        } if records.len() == 1
            && records[0].id == "【启缘篇】东施借镜"
            && records[0].status == ModelTaskLifecycleStatus::Active
            && records[0].revision == 9
            && objectives.len() == 1
            && objectives[0].kind == ModelTaskObjectiveKind::Kill
            && objectives[0].progress == 1
            && variables == &vec![("东施借镜".into(), 1)]
            && strings == &vec![(
                "T东施借镜".into(),
                "2026-7-25 10:00:00".into(),
            )]
            && source_logs == &vec![
                ("后接任务".into(), 1),
                ("先名字任务".into(), 3),
            ]
            && source_kill_counts == &vec![("土豹".into(), 1)]
            && timers.len() == 1
            && timers[0].deadline_epoch_seconds == 1_000
            && timers[0].reliability_deviation
            && first_inventory_counts == &vec![("药草".into(), 2)]
    ));

    let command = C2sMsg::TaskCommand {
        task_id: "【启缘篇】东施借镜".into(),
        kind: ModelTaskCommandKind::Abandon,
        expected_revision: 9,
    };
    let decoded = decode_c2s(&encode_c2s(&command)).unwrap();
    assert!(matches!(
        decoded,
        C2sMsg::TaskCommand {
            ref task_id,
            kind: ModelTaskCommandKind::Abandon,
            expected_revision: 9,
        } if task_id == "【启缘篇】东施借镜"
    ));

    let reset = C2sMsg::TaskCommand {
        task_id: "【八仙】八仙元神".into(),
        kind: ModelTaskCommandKind::Reset,
        expected_revision: u64::MAX,
    };
    let decoded = decode_c2s(&encode_c2s(&reset)).unwrap();
    assert!(matches!(
        decoded,
        C2sMsg::TaskCommand {
            ref task_id,
            kind: ModelTaskCommandKind::Reset,
            expected_revision: u64::MAX,
        } if task_id == "【八仙】八仙元神"
    ));

    let hint = C2sMsg::TaskCommand {
        task_id: String::new(),
        kind: ModelTaskCommandKind::Hint,
        expected_revision: 0,
    };
    assert!(matches!(
        decode_c2s(&encode_c2s(&hint)).unwrap(),
        C2sMsg::TaskCommand {
            ref task_id,
            kind: ModelTaskCommandKind::Hint,
            expected_revision: 0,
        } if task_id.is_empty()
    ));
}

#[test]
fn nearby_player_appearance_survives_protocol_round_trip() {
    let mut expected = source_npc_view();
    expected.id = "entity/player/同伴".into();
    expected.entity_kind = ModelEntityKind::Player;
    expected.name = "同伴".into();
    expected.profession = 2;
    expected.gender = 1;
    expected.asc_class = ModelAscClass::Third;
    expected.menpai = "临安盟".into();
    expected.pk = 7;
    expected.honor = 99;
    expected.mounted = true;
    expected.mount_id = 4;
    expected.speed = 6;

    let decoded = decode_s2c(&encode_s2c(&S2cMsg::NpcSpawned {
        npc: expected.clone(),
    }))
    .expect("decode nearby player");
    match decoded {
        S2cMsg::NpcSpawned { npc } => {
            assert_eq!(npc.id, expected.id);
            assert_eq!(npc.entity_kind, ModelEntityKind::Player);
            assert_eq!(npc.profession, 2);
            assert_eq!(npc.gender, 1);
            assert_eq!(npc.asc_class, ModelAscClass::Third);
            assert_eq!(npc.menpai, "临安盟");
            assert_eq!((npc.pk, npc.honor), (7, 99));
            assert!(npc.mounted);
            assert_eq!((npc.mount_id, npc.speed), (4, 6));
        }
        other => panic!("unexpected message: {other:?}"),
    }
}

#[test]
fn nearby_player_equipment_effect_classes_survive_protocol_round_trip() {
    // Arrange
    let mut expected = source_npc_view();
    expected.entity_kind = ModelEntityKind::Player;
    expected.cloth_appearance = 3;
    expected.weapon_appearance = 9;
    expected.cloth_class = 2;
    expected.weapon_class = 4;

    // Act
    let decoded = decode_s2c(&encode_s2c(&S2cMsg::NpcSpawned {
        npc: expected.clone(),
    }))
    .expect("decode nearby player");

    // Assert
    match decoded {
        S2cMsg::NpcSpawned { npc } => {
            assert_eq!((npc.cloth_class, npc.weapon_class), (2, 4));
            assert_eq!(npc, expected);
        }
        other => panic!("unexpected message: {other:?}"),
    }
}

#[test]
fn npc_visibility_and_delta_messages_are_typed_round_trips() {
    let npc = source_npc_view();
    let floor = ModelFloorItem {
        id: "abcdefghij".into(),
        name: "暗龙冠".into(),
        x: 12_040,
        y: 9_020,
        owner: "归属者".into(),
        item: ModelItemSlot {
            name: "暗龙冠".into(),
            quantity: 1,
            item_class: 2,
            quality: 1,
            appearance_flags: 0x0011_1001,
            ..ModelItemSlot::default()
        },
    };

    let visibility = decode_s2c(&encode_s2c(&S2cMsg::NpcVisibility {
        map_id: "杭州城".into(),
        origin_x: 12_000,
        origin_y: 9_000,
        npcs: vec![npc.clone()],
        items: vec![floor.clone()],
    }))
    .expect("decode visibility");
    assert!(matches!(
        visibility,
        S2cMsg::NpcVisibility {
            ref map_id,
            origin_x: 12_000,
            origin_y: 9_000,
            ref npcs,
            ref items,
        } if map_id == "杭州城"
            && npcs[0].id == npc.id
            && items[0].item == floor.item
    ));

    let spawned = decode_s2c(&encode_s2c(&S2cMsg::NpcSpawned { npc: npc.clone() }))
        .expect("decode spawned NPC");
    assert!(matches!(
        spawned,
        S2cMsg::NpcSpawned { npc: ref decoded } if decoded.id == npc.id
    ));

    let mut changed_npc = npc.clone();
    changed_npc.direction = 6;
    changed_npc.state = ModelEntityState::Run;
    changed_npc.x += 32;
    let changed = decode_s2c(&encode_s2c(&S2cMsg::NpcChanged {
        npc: changed_npc.clone(),
    }))
    .expect("decode changed NPC");
    assert!(matches!(
        changed,
        S2cMsg::NpcChanged { npc: ref decoded }
            if decoded.id == npc.id
                && decoded.x == changed_npc.x
                && decoded.direction == 6
                && decoded.state == ModelEntityState::Run
    ));

    let despawned = decode_s2c(&encode_s2c(&S2cMsg::NpcDespawned { id: npc.id.clone() }))
        .expect("decode despawned NPC");
    assert!(matches!(
        despawned,
        S2cMsg::NpcDespawned { id: ref decoded } if decoded == &npc.id
    ));
}

#[test]
fn movement_result_preserves_authoritative_correction() {
    let expected = S2cMsg::MoveResult {
        x: 6_432,
        y: 8_176,
        accepted: false,
    };
    let decoded = decode_s2c(&encode_s2c(&expected)).expect("decode move result");
    match decoded {
        S2cMsg::MoveResult { x, y, accepted } => {
            assert_eq!((x, y, accepted), (6_432, 8_176, false));
        }
        other => panic!("unexpected message: {other:?}"),
    }
}

#[test]
fn nearby_player_run_stand_and_sit_are_typed_round_trips() {
    let id = "entity/player/同伴".to_string();
    let run = decode_s2c(&encode_s2c(&S2cMsg::PlayerRun {
        id: id.clone(),
        x: 6_400,
        y: 8_400,
        dest_x: 6_592,
        dest_y: 8_464,
        speed: 5,
    }))
    .expect("decode nearby player run");
    assert!(matches!(
        run,
        S2cMsg::PlayerRun {
            ref id,
            x: 6_400,
            y: 8_400,
            dest_x: 6_592,
            dest_y: 8_464,
            speed: 5,
        } if id == "entity/player/同伴"
    ));

    let stand = decode_s2c(&encode_s2c(&S2cMsg::PlayerStand {
        id,
        x: 6_560,
        y: 8_432,
        direction: 7,
        appearance_action: 2,
        contact_name: "摆摊标题".into(),
    }))
    .expect("decode nearby player stand");
    assert!(matches!(
        stand,
        S2cMsg::PlayerStand {
            ref id,
            x: 6_560,
            y: 8_432,
            direction: 7,
            appearance_action: 2,
            ref contact_name,
        } if id == "entity/player/同伴" && contact_name == "摆摊标题"
    ));

    let sit = decode_s2c(&encode_s2c(&S2cMsg::PlayerSit {
        id: "entity/player/同伴".into(),
    }))
    .expect("decode nearby player sit");
    assert!(matches!(
        sit,
        S2cMsg::PlayerSit { ref id } if id == "entity/player/同伴"
    ));
}

#[test]
fn authoritative_action_result_is_a_typed_round_trip() {
    let expected = S2cMsg::ActionResult {
        kind: ModelActionKind::Skill,
        result: ModelActionResultKind::Killed,
        actor_id: "entity/player/少侠".into(),
        target_id: "entity/npc-spawn/杭州城/001".into(),
        ability: "三昧真火".into(),
        actor_x: 6_400,
        actor_y: 8_400,
        target_x: 6_496,
        target_y: 8_432,
        direction: 7,
        damage: 88,
        target_life: 0,
        target_life_max: 80,
        critical: true,
        item_name: String::new(),
        quantity: 0,
        map_id: "杭州城".into(),
        reason: String::new(),
        skill_id: "儒家/火系/014".into(),
        client_action_id: 42,
    };
    let decoded = decode_s2c(&encode_s2c(&expected)).expect("decode action result");
    assert!(matches!(
        decoded,
        S2cMsg::ActionResult {
            kind: ModelActionKind::Skill,
            result: ModelActionResultKind::Killed,
            ref actor_id,
            ref target_id,
            ref ability,
            actor_x: 6_400,
            actor_y: 8_400,
            target_x: 6_496,
            target_y: 8_432,
            direction: 7,
            damage: 88,
            target_life: 0,
            target_life_max: 80,
            critical: true,
            ref map_id,
            ..
        } if actor_id == "entity/player/少侠"
            && target_id == "entity/npc-spawn/杭州城/001"
            && ability == "三昧真火"
            && map_id == "杭州城"
    ));
}

#[test]
fn authoritative_skill_presentation_preserves_u64_tokens_as_decimal_strings() {
    let expected = S2cMsg::SkillPresentation {
        kind: ModelSkillPresentationKind::Retired,
        cast_id: u64::MAX.to_string(),
        geometry_seed: 9_007_199_254_740_993_u64.to_string(),
        actor_id: "entity/player/少侠".into(),
        target_id: "entity/npc-spawn/杭州城/001".into(),
        skill_id: "儒家/火系/014".into(),
        level: 7,
        actor_x: 6_400,
        actor_y: 8_400,
        target_x: 6_496,
        target_y: 8_432,
        direction: 7,
        geometry_phase: 2,
        retire_x: 6_464,
        retire_y: 8_416,
        explode: true,
        map_id: "杭州城".into(),
        timer_carry: 2,
        duration_ms: 0,
    };
    let decoded = decode_s2c(&encode_s2c(&expected)).expect("decode skill presentation");
    assert!(matches!(
        decoded,
        S2cMsg::SkillPresentation {
            kind: ModelSkillPresentationKind::Retired,
            ref cast_id,
            ref geometry_seed,
            ref actor_id,
            ref target_id,
            ref skill_id,
            level: 7,
            actor_x: 6_400,
            actor_y: 8_400,
            target_x: 6_496,
            target_y: 8_432,
            direction: 7,
            geometry_phase: 2,
            retire_x: 6_464,
            retire_y: 8_416,
            explode: true,
            timer_carry: 2,
            duration_ms: 0,
            ref map_id,
        } if cast_id == &u64::MAX.to_string()
            && geometry_seed == "9007199254740993"
            && actor_id == "entity/player/少侠"
            && target_id == "entity/npc-spawn/杭州城/001"
            && skill_id == "儒家/火系/014"
            && map_id == "杭州城"
    ));
}

#[test]
fn task_actor_effect_uses_a_distinct_typed_protocol_round_trip() {
    let expected = S2cMsg::SkillPresentation {
        kind: ModelSkillPresentationKind::ActorEffect,
        cast_id: "task-effect:character:upgrade:1".into(),
        geometry_seed: "0".into(),
        actor_id: "entity/player/少侠".into(),
        target_id: String::new(),
        skill_id: "效果/升级/001".into(),
        level: 0,
        actor_x: 6_400,
        actor_y: 8_400,
        target_x: 6_400,
        target_y: 8_400,
        direction: 6,
        geometry_phase: 0,
        retire_x: 0,
        retire_y: 0,
        explode: false,
        map_id: "杭州城".into(),
        timer_carry: 0,
        duration_ms: 0,
    };
    let decoded =
        decode_s2c(&encode_s2c(&expected)).expect("decode task actor effect presentation");
    assert!(matches!(
        decoded,
        S2cMsg::SkillPresentation {
            kind: ModelSkillPresentationKind::ActorEffect,
            ref cast_id,
            ref geometry_seed,
            ref actor_id,
            ref target_id,
            ref skill_id,
            level: 0,
            actor_x: 6_400,
            actor_y: 8_400,
            target_x: 6_400,
            target_y: 8_400,
            direction: 6,
            geometry_phase: 0,
            retire_x: 0,
            retire_y: 0,
            explode: false,
            timer_carry: 0,
            duration_ms: 0,
            ref map_id,
        } if cast_id == "task-effect:character:upgrade:1"
            && geometry_seed == "0"
            && actor_id == "entity/player/少侠"
            && target_id.is_empty()
            && skill_id == "效果/升级/001"
            && map_id == "杭州城"
    ));
}

#[test]
fn task_map_presentations_use_a_distinct_typed_protocol_round_trip() {
    for (kind, expected_event_id, expected_definition_id) in [
        (
            ModelMapPresentationKind::SelfAttachedEffect,
            "map-effect/1",
            "效果/结婚/005",
        ),
        (
            ModelMapPresentationKind::WeatherLayer,
            "weather/2",
            "效果/天气/010",
        ),
    ] {
        let expected = S2cMsg::MapPresentation {
            event_id: expected_event_id.into(),
            map_id: "杭州城".into(),
            kind,
            definition_id: expected_definition_id.into(),
        };
        let decoded = decode_s2c(&encode_s2c(&expected)).expect("decode task map presentation");
        assert!(matches!(
            decoded,
            S2cMsg::MapPresentation {
                ref event_id,
                ref map_id,
                kind: decoded_kind,
                ref definition_id,
            } if event_id == expected_event_id
                && map_id == "杭州城"
                && decoded_kind == kind
                && definition_id == expected_definition_id
        ));
    }
}

#[test]
fn visible_task_log_deletion_uses_a_private_typed_protocol_round_trip() {
    let expected = S2cMsg::VisibleTaskLogDeleted {
        event_id: "task-log-delete/18446744073709551615".into(),
        task_id: "夺取蜂王浆".into(),
    };
    let decoded = decode_s2c(&encode_s2c(&expected)).expect("decode visible task-log deletion");
    assert!(matches!(
        decoded,
        S2cMsg::VisibleTaskLogDeleted {
            ref event_id,
            ref task_id,
        } if event_id == "task-log-delete/18446744073709551615"
            && task_id == "夺取蜂王浆"
    ));
}

#[test]
fn task_panel_command_uses_a_private_typed_protocol_round_trip() {
    for kind in [
        crate::models::TaskPanelKind::Shop,
        crate::models::TaskPanelKind::Store,
        crate::models::TaskPanelKind::TopTen,
        crate::models::TaskPanelKind::Equipment,
        crate::models::TaskPanelKind::Help,
        crate::models::TaskPanelKind::Revive,
        crate::models::TaskPanelKind::RevivePet,
        crate::models::TaskPanelKind::TamePet,
    ] {
        let expected = S2cMsg::TaskPanel {
            kind,
            value: if kind == crate::models::TaskPanelKind::Shop {
                "normal/杭州城/杂货".into()
            } else {
                String::new()
            },
            npc_id: "entity/npc/shopkeeper".into(),
        };
        let decoded = decode_s2c(&encode_s2c(&expected)).expect("decode task panel");
        assert!(matches!(
            decoded,
            S2cMsg::TaskPanel {
                kind: decoded_kind,
                value,
                npc_id,
            } if decoded_kind == kind
                && value == (if kind == crate::models::TaskPanelKind::Shop {
                    "normal/杭州城/杂货"
                } else {
                    ""
                }) && npc_id == "entity/npc/shopkeeper"
        ));
    }
}

#[test]
fn player_identity_rename_uses_a_private_typed_protocol_round_trip() {
    for self_renamed in [false, true] {
        let expected = S2cMsg::PlayerRenamed {
            old_name: "旧名".into(),
            new_name: "新名".into(),
            self_renamed,
        };
        let decoded =
            decode_s2c(&encode_s2c(&expected)).expect("decode player identity rename");
        assert!(matches!(
            decoded,
            S2cMsg::PlayerRenamed {
                ref old_name,
                ref new_name,
                self_renamed: decoded_self,
            } if old_name == "旧名"
                && new_name == "新名"
                && decoded_self == self_renamed
        ));
    }
}

#[test]
fn quest_action_uses_a_typed_protocol_round_trip() {
    let expected = C2sMsg::QuestAction {
        npc_id: "runtime/npc/42".into(),
        quest_name: "校场除患".into(),
        action: "accept".into(),
    };
    let encoded = encode_c2s(&expected);
    let wrapper =
        flatbuffers::size_prefixed_root::<C2sWrapper>(&encoded).expect("typed quest wrapper");
    assert_eq!(wrapper.msg_type(), AnyC2s::C2sQuestAction);
    assert!(matches!(
        decode_c2s(&encoded).expect("decode typed quest action"),
        C2sMsg::QuestAction {
            ref npc_id,
            ref quest_name,
            ref action,
        } if npc_id == "runtime/npc/42"
            && quest_name == "校场除患"
            && action == "accept"
    ));
}

#[test]
fn tier_three_client_commands_never_collapse_to_quit() {
    let commands = vec![
        C2sMsg::GuildInspect {
            client_request_id: 1,
            target: "甲".into(),
        },
        C2sMsg::GuildCreate {
            client_request_id: 2,
            expected_revision: 3,
            name: "青云".into(),
        },
        C2sMsg::GuildApply {
            client_request_id: 4,
            expected_revision: 5,
            officer: "掌门".into(),
        },
        C2sMsg::GuildApplicationDecision {
            client_request_id: 6,
            expected_revision: 7,
            applicant: "新人".into(),
            decision: crate::models::GuildDecision::Accept,
        },
        C2sMsg::GuildInvite {
            client_request_id: 8,
            expected_revision: 9,
            target: "甲".into(),
        },
        C2sMsg::GuildInvitationDecision {
            client_request_id: 10,
            expected_revision: 11,
            guild_name: "青云".into(),
            decision: crate::models::GuildDecision::Reject,
        },
        C2sMsg::GuildPublishNotice {
            client_request_id: 12,
            expected_revision: 13,
            text: "今晚集合".into(),
        },
        C2sMsg::GuildDeleteNotice {
            client_request_id: 14,
            expected_revision: 15,
            notice_id: 16,
        },
        C2sMsg::GuildAssignRank {
            client_request_id: 17,
            expected_revision: 18,
            target: "乙".into(),
            rank: "长老".into(),
        },
        C2sMsg::GuildAssignTitle {
            client_request_id: 19,
            expected_revision: 20,
            target: "乙".into(),
            title: "护法".into(),
        },
        C2sMsg::GuildLeave {
            client_request_id: 21,
            expected_revision: 22,
            reason: "云游".into(),
        },
        C2sMsg::GuildKick {
            client_request_id: 23,
            expected_revision: 24,
            target: "乙".into(),
            reason: "违规".into(),
        },
        C2sMsg::GuildTransferMaster {
            client_request_id: 25,
            expected_revision: 26,
            target: "乙".into(),
            reason: "传位".into(),
        },
        C2sMsg::GuildDissolve {
            client_request_id: 27,
            expected_revision: 28,
            reason: "解散".into(),
        },
        C2sMsg::GuildDonate {
            client_request_id: 29,
            expected_revision: 30,
            gold: 123,
        },
        C2sMsg::Marry {
            partner: "丙".into(),
        },
        C2sMsg::MarryAccept {
            partner: "丙".into(),
        },
        C2sMsg::Divorce,
        C2sMsg::Ascend { path: 2 },
    ];

    for expected in commands {
        let encoded = encode_c2s(&expected);
        let decoded = decode_c2s(&encoded).expect("decode typed tier-three command");
        assert_eq!(format!("{decoded:?}"), format!("{expected:?}"));
        assert!(!matches!(decoded, C2sMsg::Quit));
    }
}

#[test]
fn guild_server_events_are_typed_round_trips() {
    use crate::models::{
        GuildMemberDeltaKind, GuildMemberView, GuildNoticeDeltaKind, GuildNoticeView,
        GuildOperation, GuildViewScope,
    };

    // Compiled map assets persist AnyS2c discriminators. Existing values
    // are a storage ABI; new guild events must stay append-only.
    assert_eq!(AnyS2c::S2cCreateCharResult.0, 59);
    assert_eq!(AnyS2c::S2cMapResource.0, 64);
    assert_eq!(AnyS2c::S2cPathResponse.0, 65);
    assert!(AnyS2c::S2cGuildMemberDelta.0 > AnyS2c::S2cAssistantConfigChanged.0);

    let messages = vec![
        S2cMsg::GuildInfo {
            revision: 10,
            scope: GuildViewScope::Own,
            name: "青云".into(),
            master: "掌门".into(),
            level: 3,
            exp: 4,
            fame: 5,
            money: 6,
            members: vec![GuildMemberView {
                name: "掌门".into(),
                rank: "帮主".into(),
                title: "开山祖师".into(),
                level: 90,
                online: true,
                contribution: 7,
                online_client: crate::models::ClientKind::Web,
            }],
            notices: vec![GuildNoticeView {
                id: 8,
                author: "掌门".into(),
                text: "今晚集合".into(),
                created_at_unix_ms: 9,
            }],
        },
        S2cMsg::GuildMemberDelta {
            guild_name: "青云".into(),
            revision: 11,
            kind: GuildMemberDeltaKind::Upsert,
            member: Some(GuildMemberView {
                name: "新人".into(),
                rank: "帮众".into(),
                title: String::new(),
                level: 3,
                online: true,
                contribution: 0,
                online_client: crate::models::ClientKind::Desktop,
            }),
            member_name: "新人".into(),
        },
        S2cMsg::GuildNoticeDelta {
            guild_name: "青云".into(),
            revision: 12,
            kind: GuildNoticeDeltaKind::Remove,
            notice: None,
            notice_id: 8,
        },
        S2cMsg::GuildInvitation {
            request_id: 13,
            guild_name: "青云".into(),
            inviter: "掌门".into(),
            expires_at_unix_ms: 14,
            guild_revision: 12,
        },
        S2cMsg::GuildApplication {
            request_id: 15,
            guild_name: "青云".into(),
            applicant: "新人".into(),
            applicant_level: 3,
            expires_at_unix_ms: 16,
        },
        S2cMsg::GuildCommandResult {
            client_request_id: 17,
            operation: GuildOperation::Donate,
            ok: true,
            reason: String::new(),
            guild_revision: 18,
        },
    ];

    for expected in messages {
        let decoded = decode_s2c(&encode_s2c(&expected)).expect("decode typed guild event");
        assert_eq!(format!("{decoded:?}"), format!("{expected:?}"));
    }
}

#[test]
fn task_screen_fade_transition_and_completion_are_typed_round_trips() {
    let expected = S2cMsg::ScreenFade {
        interaction_id: "interaction/fade/1".into(),
        fade_id: "fade/1".into(),
        sequence: u64::MAX.to_string(),
        from_level: 32,
        target_level: 0,
        step_ms: 40,
        first_step_immediate: true,
        requires_completion: true,
    };
    let decoded = decode_s2c(&encode_s2c(&expected)).expect("decode task screen fade");
    assert!(matches!(
        decoded,
        S2cMsg::ScreenFade {
            ref interaction_id,
            ref fade_id,
            ref sequence,
            from_level: 32,
            target_level: 0,
            step_ms: 40,
            first_step_immediate: true,
            requires_completion: true,
        } if interaction_id == "interaction/fade/1"
            && fade_id == "fade/1"
            && sequence == &u64::MAX.to_string()
    ));

    let completion = C2sMsg::ScreenFadeComplete {
        interaction_id: "interaction/fade/1".into(),
        fade_id: "fade/1".into(),
    };
    assert!(matches!(
        decode_c2s(&encode_c2s(&completion)).expect("decode task screen fade completion"),
        C2sMsg::ScreenFadeComplete {
            ref interaction_id,
            ref fade_id,
        } if interaction_id == "interaction/fade/1" && fade_id == "fade/1"
    ));
}

#[test]
fn source_movement_lifecycle_uses_typed_protocol_round_trips() {
    let run = decode_c2s(&encode_c2s(&C2sMsg::Run {
        x: 6_400,
        y: 8_400,
        dest_x: 6_592,
        dest_y: 8_464,
        speed: 5,
    }))
    .expect("decode typed run");
    assert!(matches!(
        run,
        C2sMsg::Run {
            x: 6_400,
            y: 8_400,
            dest_x: 6_592,
            dest_y: 8_464,
            speed: 5,
        }
    ));

    let checkpoint = decode_c2s(&encode_c2s(&C2sMsg::Move {
        dest_x: 6_464,
        dest_y: 8_432,
    }))
    .expect("decode typed position checkpoint");
    assert!(matches!(
        checkpoint,
        C2sMsg::Move {
            dest_x: 6_464,
            dest_y: 8_432,
        }
    ));

    let stand = decode_c2s(&encode_c2s(&C2sMsg::Stand {
        x: 6_464,
        y: 8_432,
        direction: 3,
        appearance_action: 0,
        contact_name: String::new(),
    }))
    .expect("decode typed stand");
    assert!(matches!(
        stand,
        C2sMsg::Stand {
            x: 6_464,
            y: 8_432,
            direction: 3,
            appearance_action: 0,
            ref contact_name,
        } if contact_name.is_empty()
    ));

    let sit = decode_c2s(&encode_c2s(&C2sMsg::Sit)).expect("decode typed sit");
    assert!(matches!(sit, C2sMsg::Sit));
}

#[test]
fn store_batch_preserves_high_slots_and_rejects_oversized_vectors() {
    let picks = vec![(0, 42), (1999, u64::MAX)];
    let msg = C2sMsg::StoreBatch { deposit: false, picks: picks.clone() };
    let C2sMsg::StoreBatch { deposit, picks: decoded } = decode_c2s(&encode_c2s(&msg)).unwrap() else { panic!() };
    assert!(!deposit);
    assert_eq!(decoded, picks);
    for picks in [vec![], vec![(1, 1); 41]] {
        assert!(decode_c2s(&encode_c2s(&C2sMsg::StoreBatch { deposit: true, picks })).is_err());
    }
}

#[test]
fn inventory_mutations_are_typed_round_trips() {
    let messages = [
        C2sMsg::Equip { bag_slot: 7 },
        C2sMsg::Unequip { equip_slot: 7 },
        C2sMsg::UseItem {
            container: ModelItemContainer::Quick,
            slot: 4,
        },
        C2sMsg::UseItemMany {
            container: ModelItemContainer::Bag,
            slot: 6,
            quantity: 25,
        },
        C2sMsg::MoveItem {
            from_container: ModelItemContainer::Bag,
            from_slot: 7,
            to_container: ModelItemContainer::Quick,
            to_slot: 4,
        },
        C2sMsg::SortBag,
        C2sMsg::SplitItem {
            from_slot: 7,
            quantity: 3,
            to_slot: 8,
        },
        C2sMsg::DropItem {
            discard_guard: 987,
            bag_slot: 8,
            quantity: 3,
        },
    ];
    for expected in messages {
        let decoded = decode_c2s(&encode_c2s(&expected)).expect("inventory C2S round trip");
        match (expected, decoded) {
            (C2sMsg::Equip { bag_slot: a }, C2sMsg::Equip { bag_slot: b }) => {
                assert_eq!(a, b)
            }
            (C2sMsg::Unequip { equip_slot: a }, C2sMsg::Unequip { equip_slot: b }) => {
                assert_eq!(a, b)
            }
            (
                C2sMsg::UseItem {
                    container: a,
                    slot: b,
                },
                C2sMsg::UseItem {
                    container: c,
                    slot: d,
                },
            ) => assert_eq!((a, b), (c, d)),
            (
                C2sMsg::UseItemMany {
                    container: a,
                    slot: b,
                    quantity: c,
                },
                C2sMsg::UseItemMany {
                    container: d,
                    slot: e,
                    quantity: f,
                },
            ) => assert_eq!((a, b, c), (d, e, f)),
            (
                C2sMsg::MoveItem {
                    from_container: a,
                    from_slot: b,
                    to_container: c,
                    to_slot: d,
                },
                C2sMsg::MoveItem {
                    from_container: e,
                    from_slot: f,
                    to_container: g,
                    to_slot: h,
                },
            ) => assert_eq!((a, b, c, d), (e, f, g, h)),
            (C2sMsg::SortBag, C2sMsg::SortBag) => {}
            (
                C2sMsg::SplitItem {
                    from_slot: a,
                    quantity: b,
                    to_slot: c,
                },
                C2sMsg::SplitItem {
                    from_slot: d,
                    quantity: e,
                    to_slot: f,
                },
            ) => assert_eq!((a, b, c), (d, e, f)),
            (
                C2sMsg::DropItem {
                    bag_slot: a,
                    quantity: b,
                    discard_guard: e,
                },
                C2sMsg::DropItem {
                    bag_slot: c,
                    quantity: d,
                    discard_guard: f,
                },
            ) => assert_eq!((a, b, e), (c, d, f)),
            pair => panic!("unexpected inventory round trip: {pair:?}"),
        }
    }
}

#[test]
fn shop_and_currency_messages_are_typed_round_trips() {
    let requests = [
        C2sMsg::OpenShop {
            shop_id: "normal/杭州城/药铺".into(),
            npc_id: "entity/npc-spawn/杭州城/药铺郎中".into(),
            cash_menu: false,
        },
        C2sMsg::OpenShop {
            shop_id: String::new(),
            npc_id: String::new(),
            cash_menu: true,
        },
        C2sMsg::BuyItem {
            shop_id: "normal/杭州城/药铺".into(),
            npc_id: "entity/npc-spawn/杭州城/药铺郎中".into(),
            item_name: "跌打散".into(),
            quantity: 3,
        },
        C2sMsg::SellItem {
            shop_id: "normal/杭州城/药铺".into(),
            npc_id: "entity/npc-spawn/杭州城/药铺郎中".into(),
            bag_slot: 7,
            quantity: 2,
        },
        C2sMsg::TransferStoreGold { amount: -125 },
        C2sMsg::DiscardGold { amount: 25 },
        C2sMsg::ItemService {
            service: ModelItemService::Identify,
            container: ModelItemContainer::Bag,
            slot: 7,
            all_items: false,
            shop_id: "normal/杭州城/药铺".into(),
            npc_id: "entity/npc-spawn/杭州城/药铺郎中".into(),
        },
        C2sMsg::ItemService {
            service: ModelItemService::Repair,
            container: ModelItemContainer::Unspecified,
            slot: 0,
            all_items: true,
            shop_id: "normal/杭州城/药铺".into(),
            npc_id: "entity/npc-spawn/杭州城/药铺郎中".into(),
        },
        C2sMsg::ItemCommand {
            discard_guard: 0,
            command: ModelItemCommand::Bind,
            container: ModelItemContainer::Bag,
            slot: 3,
            value: String::new(),
        },
        C2sMsg::ItemCommand {
            discard_guard: 0,
            command: ModelItemCommand::RenamePet,
            container: ModelItemContainer::Bag,
            slot: 4,
            value: "小灵".into(),
        },
        C2sMsg::ItemCommand {
            discard_guard: 0,
            command: ModelItemCommand::ReleasePet,
            container: ModelItemContainer::Cursor,
            slot: 0,
            value: String::new(),
        },
        C2sMsg::ItemCommand {
            discard_guard: 0,
            command: ModelItemCommand::Lock,
            container: ModelItemContainer::Unspecified,
            slot: 0,
            value: "secret".into(),
        },
        C2sMsg::ItemCommand {
            discard_guard: u64::MAX,
            command: ModelItemCommand::Destroy,
            container: ModelItemContainer::Bag,
            slot: 6,
            value: String::new(),
        },
        C2sMsg::Craft {
            discard_guard: u64::MAX,
            action: 20,
            recipe: String::new(),
            quantity: 1,
        },
        C2sMsg::CraftPrompt { action: 14 },
        C2sMsg::CraftPrompt { action: 15 },
    ];
    for expected in requests {
        let expected_json = serde_json::to_value(&expected).expect("serialize shop request");
        let decoded = decode_c2s(&encode_c2s(&expected)).expect("typed shop request");
        assert_eq!(
            serde_json::to_value(decoded).expect("serialize decoded shop request"),
            expected_json,
        );
    }

    let list = S2cMsg::ShopList {
        shop_id: "normal/杭州城/药铺".into(),
        kind: ModelShopKind::Normal,
        npc_id: "entity/npc-spawn/杭州城/药铺郎中".into(),
        npc_name: "药铺郎中".into(),
        items: vec![ModelShopItemView {
            item_id: "item/db6f2c6210435fdd".into(),
            item_name: "跌打散".into(),
            unit_price: 10,
            currency: ModelShopCurrency::Gold,
            stock: -1,
            available: true,
            hud_x: 7,
            hud_y: 40,
            configured_quantity: 1,
            ..Default::default()
        }, ModelShopItemView {
            item_id: "item/3fcbea77a46ca601".into(),
            item_name: "灵风".into(),
            unit_price: 10_000,
            currency: ModelShopCurrency::ItemGold,
            stock: -1,
            available: true,
            hud_x: 7,
            hud_y: 80,
            configured_quantity: 1,
            item_class: 3,
            quality: 4,
            wu_xing: RustWuXing::Fire,
            bound: true,
            appearance_flags: 3_146_241,
            expires_at_day: 20_030,
        }],
    };
    let decoded = decode_s2c(&encode_s2c(&list)).expect("typed shop list");
    assert_eq!(
        serde_json::to_value(decoded).expect("serialize decoded shop list"),
        serde_json::to_value(list).expect("serialize shop list"),
    );

    let result = S2cMsg::ShopResult {
        ok: true,
        reason: String::new(),
        shop_id: "normal/杭州城/药铺".into(),
        item_name: "跌打散".into(),
        quantity: 3,
        currency: ModelShopCurrency::Gold,
        unit_price: 10,
        total_price: 30,
        gold: 970,
        store_gold: 50,
        item_gold: 2_000,
    };
    let decoded = decode_s2c(&encode_s2c(&result)).expect("typed shop result");
    assert_eq!(
        serde_json::to_value(decoded).expect("serialize decoded shop result"),
        serde_json::to_value(result).expect("serialize shop result"),
    );
}

#[test]
fn attr_updates_preserve_complete_character_panel_snapshot() {
    let decoded = decode_s2c(&encode_s2c(&S2cMsg::AttrUpdate {
        strength: 11,
        celerity: 12,
        body: 13,
        soul: 14,
        base_pts: 2,
        phys_atk: 101,
        magic_atk: 102,
        phys_def: 103,
        accuracy: 104,
        dodge: 105,
        life_max: 106,
        mana_max: 107,
        thew_max: 108,
        magic_def: 109,
        fight_pts: 110,
        live_pts: 111,
        numen: 112,
        pk: 2,
        fame: 113,
        honor: 19,
        rank: 7,
        flower: "青莲".into(),
        married: true,
        partner: "故友".into(),
        favor: 30_000,
        master: "师尊".into(),
        prentice: "门徒".into(),
        attack_wu_xing: RustWuXing::Fire,
        defend_wu_xing: RustWuXing::Water,
        fire_atk: 114,
        lightning_atk: 115,
        ice_atk: 116,
        poison_atk: 117,
        fire_def: 118,
        lightning_def: 119,
        ice_def: 120,
        poison_def: 121,
    }))
    .expect("typed attribute update");
    assert!(matches!(
        decoded,
        S2cMsg::AttrUpdate {
            phys_def: 103,
            magic_def: 109,
            fight_pts: 110,
            live_pts: 111,
            numen: 112,
            pk: 2,
            fame: 113,
            honor: 19,
            rank: 7,
            ref flower,
            married: true,
            ref partner,
            favor: 30_000,
            ref master,
            ref prentice,
            attack_wu_xing: RustWuXing::Fire,
            defend_wu_xing: RustWuXing::Water,
            fire_atk: 114,
            lightning_atk: 115,
            ice_atk: 116,
            poison_atk: 117,
            fire_def: 118,
            lightning_def: 119,
            ice_def: 120,
            poison_def: 121,
            ..
        } if flower == "青莲"
            && partner == "故友"
            && master == "师尊"
            && prentice == "门徒"
    ));
}

#[test]
fn crafting_and_life_skill_messages_are_typed_round_trips() {
    let cast = C2sMsg::UseSkill {
        skill_id: "儒家/火系/014".into(),
        skill_name: "三昧真火".into(),
        target_type: 1,
        target_id: "entity/npc/source-id".into(),
        target_x: 6_432,
        target_y: 8_224,
        client_action_id: 42,
    };
    let decoded = decode_c2s(&encode_c2s(&cast)).expect("typed skill cast request");
    assert_eq!(
        serde_json::to_value(decoded).expect("serialize decoded skill cast"),
        serde_json::to_value(cast).expect("serialize skill cast"),
    );

    let upgrade = C2sMsg::SkillCommand {
        kind: ModelSkillCommandKind::Upgrade,
        skill_id: "生活/制药".into(),
        slot: 0,
    };
    let decoded = decode_c2s(&encode_c2s(&upgrade)).expect("typed skill upgrade request");
    assert!(matches!(
        decoded,
        C2sMsg::SkillCommand {
            kind: ModelSkillCommandKind::Upgrade,
            ref skill_id,
            slot: 0,
        } if skill_id == "生活/制药"
    ));
    let assignment = C2sMsg::SkillCommand {
        kind: ModelSkillCommandKind::AssignQuick,
        skill_id: "儒家/火系/014".into(),
        slot: 9,
    };
    assert_eq!(
        serde_json::to_value(
            decode_c2s(&encode_c2s(&assignment)).expect("typed F10 assignment")
        )
        .expect("serialize decoded F10 assignment"),
        serde_json::to_value(assignment).expect("serialize F10 assignment"),
    );

    let assistant_learning = C2sMsg::SkillCommand {
        kind: ModelSkillCommandKind::AssistantLearning,
        skill_id: String::new(),
        slot: 3,
    };
    let decoded =
        decode_c2s(&encode_c2s(&assistant_learning)).expect("typed assistant learning request");
    assert!(matches!(
        decoded,
        C2sMsg::SkillCommand {
            kind: ModelSkillCommandKind::AssistantLearning,
            ref skill_id,
            slot: 3,
        } if skill_id.is_empty()
    ));

    let request = C2sMsg::Craft {
        discard_guard: 0,
        action: 0,
        recipe: "新手木冠".into(),
        quantity: 1,
    };
    let decoded = decode_c2s(&encode_c2s(&request)).expect("typed craft request");
    assert_eq!(
        serde_json::to_value(decoded).expect("serialize decoded craft request"),
        serde_json::to_value(request).expect("serialize craft request"),
    );

    let result = S2cMsg::CraftResult {
        phase: ModelCraftPhase::Completed,
        ok: true,
        action: 7,
        operation: "制药".into(),
        recipe: "止血散".into(),
        output: "止血散".into(),
        quantity: 1,
        consumed: vec!["止血草×2".into()],
        reason: String::new(),
        delay_seconds: 0,
        gold: 99,
        numen: 12,
        skill_name: "制药".into(),
        skill_level: 3,
        skill_exp: 17,
        remaining: 0,
    };
    let decoded = decode_s2c(&encode_s2c(&result)).expect("typed craft result");
    assert_eq!(
        serde_json::to_value(decoded).expect("serialize decoded craft result"),
        serde_json::to_value(result).expect("serialize craft result"),
    );

    let skills = S2cMsg::SkillList {
        skills: vec![ModelSkillEntry {
            skill_id: "生活/制药".into(),
            name: "制药".into(),
            level: 3,
            exp: 17,
            cooldown_ticks: 0,
        }],
        quick_skill_ids: vec![
            "生活/制药".into(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
        ],
    };
    let decoded = decode_s2c(&encode_s2c(&skills)).expect("typed life skill list");
    assert_eq!(
        serde_json::to_value(decoded).expect("serialize decoded skill list"),
        serde_json::to_value(skills).expect("serialize skill list"),
    );
}

#[test]
fn inventory_snapshot_preserves_holes_geometry_and_instance_fields() {
    let mut inv = ModelInventory::default();
    inv.bag[7] = Some(ModelItemSlot {
        name: "小还丹".into(),
        quantity: 9,
        kind: 11,
        bound: true,
        expires_at_day: 20_001,
        item_class: 3,
        quality: 4,
        cash_shop: true,
        wu_xing: RustWuXing::Earth,
        appearance_flags: 0x12_345,
        gem_count: 2,
        pet_name: "小灵".into(),
        pet_level: 3,
        pet_exp: 99,
        pet_life: 40,
        pet_faith: 150,
        ..ModelItemSlot::default()
    });
    inv.craft[31] = Some(ModelItemSlot {
        name: "止血草".into(),
        quantity: 2,
        ..ModelItemSlot::default()
    });
    inv.store[1999] = Some(ModelItemSlot {
        name: "仓库凭证".into(),
        quantity: 1,
        ..ModelItemSlot::default()
    });
    inv.trade[23] = Some(ModelItemSlot {
        name: "交易凭证".into(),
        quantity: 1,
        ..ModelItemSlot::default()
    });
    inv.cursor = Some(ModelItemSlot {
        name: "止血散".into(),
        quantity: 1,
        ..ModelItemSlot::default()
    });
    let decoded = decode_s2c(&encode_s2c(&S2cMsg::Inventory {
        inv,
        gold: 12,
        store_gold: 34,
        item_gold: 56,
        cloth_appearance: 2,
        weapon_appearance: 7,
        cloth_class_override: 4,
        weapon_class_override: 5,
        aura_tint: 11,
    }))
    .expect("typed inventory snapshot");
    let S2cMsg::Inventory {
        inv,
        gold,
        store_gold,
        item_gold,
        cloth_appearance,
        weapon_appearance,
        cloth_class_override,
        weapon_class_override,
        aura_tint,
    } = decoded
    else {
        panic!("unexpected inventory snapshot")
    };
    assert_eq!(
        (
            cloth_appearance,
            weapon_appearance,
            cloth_class_override,
            weapon_class_override,
            aura_tint,
        ),
        (2, 7, 4, 5, 11)
    );
    assert_eq!(
        (
            inv.equip.len(),
            inv.bag.len(),
            inv.quick.len(),
            inv.craft.len(),
            inv.sale.len(),
            inv.store.len(),
            inv.trade.len(),
        ),
        (10, ModelInventory::BAG_SLOTS, 5, 32, 64, ModelInventory::STORE_SLOTS, 24)
    );
    assert!(inv.bag[6].is_none());
    assert_eq!(
        inv.craft[31]
            .as_ref()
            .map(|item| (item.name.as_str(), item.quantity)),
        Some(("止血草", 2)),
    );
    assert_eq!(
        inv.store[1999]
            .as_ref()
            .map(|item| (item.name.as_str(), item.quantity)),
        Some(("仓库凭证", 1)),
    );
    assert_eq!(
        inv.trade[23]
            .as_ref()
            .map(|item| (item.name.as_str(), item.quantity)),
        Some(("交易凭证", 1)),
    );
    assert_eq!(
        inv.cursor
            .as_ref()
            .map(|item| (item.name.as_str(), item.quantity)),
        Some(("止血散", 1)),
    );
    let item = inv.bag[7].as_ref().unwrap();
    assert_eq!(
        (
            item.name.as_str(),
            item.quantity,
            item.kind,
            item.bound,
            item.expires_at_day,
            item.item_class,
            item.quality,
            item.cash_shop,
        ),
        ("小还丹", 9, 11, true, 20_001, 3, 4, true),
    );
    assert_eq!((gold, store_gold, item_gold), (12, 34, 56));
    let item = inv.bag[7].as_ref().expect("inventory item");
    assert_eq!(item.wu_xing, RustWuXing::Earth);
    assert_eq!(item.appearance_flags, 0x12_345);
    assert_eq!((item.gem_count, item.pet_level), (2, 3));
    assert_eq!((item.pet_name.as_str(), item.pet_exp), ("小灵", 99));
    assert_eq!((item.pet_life, item.pet_faith), (40, 150));
}

#[test]
fn direct_trade_commands_and_snapshots_use_typed_round_trips() {
    let command = C2sMsg::TradeCommand {
        command: ModelTradeCommand::AddItem,
        target_id: "entity/player/partner".into(),
        partner_name: "partner".into(),
        bag_slot: 17,
        offer_slot: 23,
        gold: 88_888,
    };
    assert!(matches!(
        decode_c2s(&encode_c2s(&command)).expect("decode direct-trade command"),
        C2sMsg::TradeCommand {
            command: ModelTradeCommand::AddItem,
            ref target_id,
            ref partner_name,
            bag_slot: 17,
            offer_slot: 23,
            gold: 88_888,
        } if target_id == "entity/player/partner" && partner_name == "partner"
    ));

    let snapshot = S2cMsg::TradeState {
        active: true,
        completed: false,
        session_id: "trade/test".into(),
        partner_name: "partner".into(),
        self_items: vec![ModelTradeOfferItem {
            slot: 3,
            item: ModelItemSlot {
                name: "小还丹".into(),
                quantity: 5,
                ..ModelItemSlot::default()
            },
        }],
        partner_items: Vec::new(),
        self_gold: 88,
        partner_gold: 99,
        self_locked: true,
        partner_locked: false,
        self_confirmed: false,
        partner_confirmed: false,
        reason: String::new(),
    };
    assert!(matches!(
        decode_s2c(&encode_s2c(&snapshot)).expect("decode direct-trade snapshot"),
        S2cMsg::TradeState {
            active: true,
            completed: false,
            ref session_id,
            ref partner_name,
            ref self_items,
            self_gold: 88,
            partner_gold: 99,
            self_locked: true,
            partner_locked: false,
            ..
        } if session_id == "trade/test"
            && partner_name == "partner"
            && self_items.len() == 1
            && self_items[0].slot == 3
            && self_items[0].item.name == "小还丹"
            && self_items[0].item.quantity == 5
    ));

    assert!(matches!(
        decode_s2c(&encode_s2c(&S2cMsg::TradeInvitation {
            requester_id: "entity/player/requester".into(),
            requester_name: "requester".into(),
        }))
        .expect("decode direct-trade invitation"),
        S2cMsg::TradeInvitation {
            ref requester_id,
            ref requester_name,
        } if requester_id == "entity/player/requester" && requester_name == "requester"
    ));
}

#[test]
fn team_invitation_capability_round_trips_open_and_close() {
    for (leader, active) in [("队长甲", true), ("队长甲", false)] {
        let decoded = decode_s2c(&encode_s2c(&S2cMsg::TeamInvitation {
            leader: leader.into(),
            active,
        }))
        .expect("decode typed team invitation");
        assert!(matches!(
            decoded,
            S2cMsg::TeamInvitation {
                leader: decoded_leader,
                active: decoded_active,
            } if decoded_leader == leader && decoded_active == active
        ));
    }
}

#[test]
fn team_application_capability_round_trips_open_and_close() {
    // Arrange / Act / Assert
    for active in [true, false] {
        let decoded = decode_s2c(&encode_s2c(&S2cMsg::TeamApplication {
            applicant: "申请人甲".into(),
            active,
        }))
        .expect("decode typed team application");
        assert!(matches!(
            decoded,
            S2cMsg::TeamApplication {
                applicant,
                active: decoded_active,
            } if applicant == "申请人甲" && decoded_active == active
        ));
    }
}

#[test]
fn friend_invitation_and_decision_round_trip() {
    for active in [true, false] {
        let decoded = decode_s2c(&encode_s2c(&S2cMsg::FriendInvitation {
            requester: "好友甲".into(),
            active,
        }))
        .expect("decode typed friend invitation");
        assert!(matches!(
            decoded,
            S2cMsg::FriendInvitation { requester, active: decoded_active }
                if requester == "好友甲" && decoded_active == active
        ));
    }
    let decoded = decode_c2s(&encode_c2s(&C2sMsg::FriendDecision {
        requester: "好友甲".into(),
        accept: true,
    }))
    .expect("decode typed friend decision");
    assert!(matches!(
        decoded,
        C2sMsg::FriendDecision { requester, accept: true } if requester == "好友甲"
    ));

    let decoded = decode_c2s(&encode_c2s(&C2sMsg::FriendRelationSet {
        name: "仇敌乙".into(),
        kind: crate::models::FriendRelationKind::Enemy,
        present: true,
    }))
    .expect("decode typed enemy mutation");
    assert!(matches!(
        decoded,
        C2sMsg::FriendRelationSet {
            name,
            kind: crate::models::FriendRelationKind::Enemy,
            present: true,
        } if name == "仇敌乙"
    ));

    let decoded = decode_s2c(&encode_s2c(&S2cMsg::FriendRelations {
        enemies: vec!["仇敌乙".into()],
        blocked: vec!["屏蔽丙".into()],
    }))
    .expect("decode typed relationship projection");
    assert!(matches!(
        decoded,
        S2cMsg::FriendRelations { enemies, blocked }
            if enemies == ["仇敌乙"] && blocked == ["屏蔽丙"]
    ));
}

#[test]
fn active_mount_state_uses_typed_protocol_round_trips() {
    let request = decode_c2s(&encode_c2s(&C2sMsg::SetMount { mounted: true }))
        .expect("decode typed mount request");
    assert!(matches!(request, C2sMsg::SetMount { mounted: true }));

    let update = decode_s2c(&encode_s2c(&S2cMsg::StateUpdate {
        life: 55,
        life_max: 55,
        mana: 30,
        mana_max: 30,
        thew: 40,
        thew_max: 40,
        dander: 0,
        dander_max: 80,
        level: 1,
        exp: 0,
        speed: 5,
        mounted: true,
        mount_id: 1,
        dead: false,
        item_locked: true,
        on_sale: true,
        sale_ad: "物美价廉".into(),
        asc_class: ModelAscClass::Third,
        asc_path: ModelAscPath::Demon,
        profession: crate::models::Profession::Scholar,
        recover_life: 500_000,
        recover_thew: 400_000,
        recover_mana: 300_000,
        recover_dander: 200_000,
        status_effects: vec![ModelActiveStatusEffect {
            kind: crate::models::StatusEffectKind::SelfSkill,
            effect_id: "释家/密宗/001".into(),
            level: 3,
            remaining_seconds: 42,
            hint: vec!["金刚护体".into(), "等级 3/10".into()],
        }],
        control: crate::models::ControlTimers {
            speed_seconds: 7,
            fixup_seconds: 3,
            faint_seconds: 2,
            hide_seconds: 12,
            find_hide_seconds: 9,
            immunity_seconds: 5,
            speed_change: -1,
        },
    }))
    .expect("decode typed mounted state update");
    assert!(matches!(
        update,
        S2cMsg::StateUpdate {
            mounted: true,
            mount_id: 1,
            speed: 5,
            item_locked: true,
            on_sale: true,
            asc_class: ModelAscClass::Third,
            asc_path: ModelAscPath::Demon,
            profession: crate::models::Profession::Scholar,
            recover_life: 500_000,
            recover_thew: 400_000,
            recover_mana: 300_000,
            recover_dander: 200_000,
            dander_max: 80,
            control: crate::models::ControlTimers {
                speed_seconds: 7,
                fixup_seconds: 3,
                faint_seconds: 2,
                hide_seconds: 12,
                find_hide_seconds: 9,
                immunity_seconds: 5,
                speed_change: -1,
            },
            ref status_effects,
            ref sale_ad,
            ..
        } if sale_ad == "物美价廉"
            && status_effects == &[ModelActiveStatusEffect {
                kind: crate::models::StatusEffectKind::SelfSkill,
                effect_id: "释家/密宗/001".into(),
                level: 3,
                remaining_seconds: 42,
                hint: vec!["金刚护体".into(), "等级 3/10".into()],
            }]
    ));

    let revive = decode_c2s(&encode_c2s(&C2sMsg::Revive { method: 4 }))
        .expect("decode typed revival request");
    assert!(matches!(revive, C2sMsg::Revive { method: 4 }));

    let dead = decode_s2c(&encode_s2c(&S2cMsg::StateUpdate {
        life: 0,
        life_max: 55,
        mana: 30,
        mana_max: 30,
        thew: 40,
        thew_max: 40,
        dander: 17,
        dander_max: 80,
        level: 1,
        exp: 0,
        speed: 4,
        mounted: false,
        mount_id: 0,
        dead: true,
        item_locked: false,
        on_sale: false,
        sale_ad: String::new(),
        asc_class: ModelAscClass::Mortal,
        asc_path: ModelAscPath::None,
        profession: crate::models::Profession::Buddhist,
        recover_life: 0,
        recover_thew: 0,
        recover_mana: 0,
        recover_dander: 0,
        status_effects: Vec::new(),
        control: Default::default(),
    }))
    .expect("decode typed death state");
    assert!(matches!(dead, S2cMsg::StateUpdate { dead: true, .. }));

    let pk_mode = decode_c2s(&encode_c2s(&C2sMsg::SetPkMode { mode: 2 }))
        .expect("decode typed PK-mode request");
    assert!(matches!(pk_mode, C2sMsg::SetPkMode { mode: 2 }));
}

#[test]
fn portal_decode_discards_legacy_destination_and_fare_is_typed() {
    let mut fbb = FlatBufferBuilder::with_capacity(128);
    let portal_id = fbb.create_string("portal/region/source-backed");
    let forged_map = fbb.create_string("伪造地图");
    let portal = C2sUsePortal::create(
        &mut fbb,
        &C2sUsePortalArgs {
            portal_id: Some(portal_id),
            dest_map: Some(forged_map),
            dest_x: u16::MAX,
            dest_y: u16::MAX,
        },
    );
    let wrapper = C2sWrapper::create(
        &mut fbb,
        &C2sWrapperArgs {
            msg_type: AnyC2s::C2sUsePortal,
            msg: Some(portal.as_union_value()),
        },
    );
    fbb.finish_size_prefixed(wrapper, None);
    assert!(matches!(
        decode_c2s(fbb.finished_data()).expect("decode forged legacy portal frame"),
        C2sMsg::UsePortal { ref portal_id }
            if portal_id == "portal/region/source-backed"
    ));

    assert!(matches!(
        decode_s2c(&encode_s2c(&S2cMsg::GoldUpdate {
            gold: 67,
            store_gold: 9,
        }))
        .expect("decode typed portal fare"),
        S2cMsg::GoldUpdate {
            gold: 67,
            store_gold: 9,
        }
    ));
}

#[test]
fn pk_honor_and_fame_update_is_a_typed_round_trip() {
    assert!(matches!(
        decode_s2c(&encode_s2c(&S2cMsg::PkUpdate {
            pk: 2,
            honor: 30,
            fame: 7,
            feud_lock_remaining_ms: 86_400_000,
            is_red: true,
        }))
        .expect("decode typed PK update"),
        S2cMsg::PkUpdate {
            pk: 2,
            honor: 30,
            fame: 7,
            feud_lock_remaining_ms: 86_400_000,
            is_red: true,
        }
    ));
}

#[test]
fn top_ten_request_and_rows_are_typed_round_trips() {
    assert!(matches!(
        decode_c2s(&encode_c2s(&C2sMsg::TopTenRequest { category: 4 }))
            .expect("decode top-ten request"),
        C2sMsg::TopTenRequest { category: 4 }
    ));
    let rows = vec![crate::models::TopTenRow {
        item0: "侠客甲".into(),
        item1: "男".into(),
        item2: "释家".into(),
        item3: "88".into(),
    }];
    assert!(matches!(
        decode_s2c(&encode_s2c(&S2cMsg::TopTen {
            category: 0,
            rows: rows.clone(),
        }))
        .expect("decode top-ten rows"),
        S2cMsg::TopTen { category: 0, rows: decoded_rows }
            if decoded_rows == rows
    ));
}

#[test]
fn movement_v2_messages_are_typed_round_trips() {
    let command = ModelMoveCommand {
        client_move_seq: 7,
        client_time_ms: 123_456,
        map_id: "杭州城".into(),
        kind: ModelMoveCommandKind::Checkpoint,
        input: ModelMoveInputKind::ClickToMove,
        from: ModelMovePoint { x: 100, y: 200 },
        to: ModelMovePoint { x: 300, y: 400 },
        speed: 27,
        direction: 9,
        mounted: true,
    };
    assert!(matches!(
        decode_c2s(&encode_c2s(&C2sMsg::MoveCommand {
            command: command.clone(),
        }))
        .expect("decode movement v2 command"),
        C2sMsg::MoveCommand { command: decoded }
            if decoded == ModelMoveCommand { direction: 9, ..command.clone() }
    ));

    let ack = ModelMoveAck {
        acked_client_move_seq: 7,
        server_move_seq: 99,
        server_time_ms: 123_999,
        map_id: "杭州城".into(),
        kind: ModelMoveAckKind::Correction,
        reason: ModelMoveRejectReason::SpeedLimit,
        position: ModelMovePoint { x: 301, y: 401 },
        direction: 3,
        speed: 25,
    };
    assert!(matches!(
        decode_s2c(&encode_s2c(&S2cMsg::MoveAck { ack: ack.clone() }))
            .expect("decode movement v2 ack"),
        S2cMsg::MoveAck { ack: decoded } if decoded == ack
    ));

    let movement = ModelEntityMovement {
        entity_id: "player.2".into(),
        map_id: "杭州城".into(),
        server_move_seq: 100,
        server_time_ms: 124_000,
        kind: ModelEntityMoveKind::Stop,
        from: ModelMovePoint { x: 10, y: 20 },
        to: ModelMovePoint { x: 30, y: 40 },
        speed: 26,
        direction: 4,
        mounted: false,
    };
    assert!(matches!(
        decode_s2c(&encode_s2c(&S2cMsg::EntityMovement {
            movement: movement.clone(),
        }))
        .expect("decode movement v2 entity replication"),
        S2cMsg::EntityMovement { movement: decoded } if decoded == movement
    ));

    let plan = crate::models::ActorMotionPlan {
        movement_id: 101,
        actor_id: "player.2".into(),
        map_id: "杭州城".into(),
        server_started_at_ms: 124_100,
        from: ModelMovePoint { x: 30, y: 40 },
        waypoints: vec![
            ModelMovePoint { x: 50, y: 60 },
            ModelMovePoint { x: 70, y: 80 },
        ],
        speed: 26,
        direction: 5,
        mounted: false,
        source: crate::models::MotionPlanSource::Assistant,
        run_id: 12,
        assistant_runtime_revision: 4,
        requested_destination: Some(ModelMovePoint { x: 99, y: 123 }),
    };
    assert_ne!(plan.requested_destination, plan.waypoints.last().copied());
    assert!(matches!(
        decode_s2c(&encode_s2c(&S2cMsg::ActorMotionPlan { plan: plan.clone() }))
            .expect("decode assistant motion plan"),
        S2cMsg::ActorMotionPlan { plan: decoded } if decoded == plan
    ));
    let older_plan = crate::models::ActorMotionPlan {
        requested_destination: None,
        ..plan
    };
    assert!(matches!(
        decode_s2c(&encode_s2c(&S2cMsg::ActorMotionPlan {
            plan: older_plan.clone(),
        }))
        .expect("decode plan without appended destination"),
        S2cMsg::ActorMotionPlan { plan: decoded } if decoded == older_plan
    ));

    let reaffirmed = crate::models::ActorRunReaffirmed {
        movement_id: 101,
        reaffirm_seq: 2,
        actor_id: "player.2".into(),
        map_id: "杭州城".into(),
        server_time_ms: 124_250,
        position: ModelMovePoint { x: 40, y: 50 },
        destination: ModelMovePoint { x: 99, y: 123 },
        speed: 26,
        run_id: 12,
        assistant_runtime_revision: 4,
    };
    assert!(matches!(
        decode_s2c(&encode_s2c(&S2cMsg::ActorRunReaffirmed {
            reaffirmed: reaffirmed.clone(),
        }))
        .expect("decode assistant Run reaffirmation"),
        S2cMsg::ActorRunReaffirmed { reaffirmed: decoded } if decoded == reaffirmed
    ));

    let stopped = S2cMsg::ActorMotionStopped {
        movement_id: 101,
        actor_id: "player.2".into(),
        map_id: "杭州城".into(),
        server_time_ms: 124_500,
        position: ModelMovePoint { x: 70, y: 80 },
        direction: 5,
        reason: crate::models::MotionStopReason::Arrived,
    };
    assert!(matches!(
        decode_s2c(&encode_s2c(&stopped)).expect("decode assistant motion stop"),
        S2cMsg::ActorMotionStopped {
            movement_id: 101,
            ref actor_id,
            ref map_id,
            server_time_ms: 124_500,
            position: ModelMovePoint { x: 70, y: 80 },
            direction: 5,
            reason: crate::models::MotionStopReason::Arrived,
        } if actor_id == "player.2" && map_id == "杭州城"
    ));
}

#[test]
fn assistant_exchange_phase_round_trips_as_an_active_state() {
    use crate::models::{AssistantRuntimePhase, AssistantRuntimeStopReason};

    // Arrange: phase 12 is append-only so earlier wire values stay stable.
    let active_exchange = S2cMsg::AssistantStateChanged {
        run_id: 41,
        runtime_revision: 4,
        config_revision: 1,
        phase: AssistantRuntimePhase::Exchanging,
        reason: AssistantRuntimeStopReason::None,
        target_entity_id: String::new(),
        current_skill_id: String::new(),
        changed_at_server_ms: 1_000_000,
        run_checkbox_checked: false,
    };

    // Act
    let decoded = decode_s2c(&encode_s2c(&active_exchange)).expect("typed exchange state");

    // Assert
    assert!(matches!(
        decoded,
        S2cMsg::AssistantStateChanged {
            run_id: 41,
            runtime_revision: 4,
            phase: AssistantRuntimePhase::Exchanging,
            reason: AssistantRuntimeStopReason::None,
            run_checkbox_checked: false,
            ..
        }
    ));
}

#[test]
fn assistant_control_and_snapshot_messages_are_typed_round_trips() {
    use crate::models::{
        AssistantAmount, AssistantControlResultKind, AssistantExchangeKind,
        AssistantRuntimePhase, AssistantRuntimeStopReason, AssistantStatistics,
        StoredAssistantActivityConfig, StoredAssistantActivityKind, StoredAssistantBossPolicy,
        StoredAssistantConfig, StoredAssistantTargetFilter, StoredAssistantTargetPreference,
        ASSISTANT_CONFIG_SCHEMA_VERSION,
    };

    let config = StoredAssistantConfig {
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
        // Non-default value proves the display flag survives the round trip.
        show_life: false,
        auto_capture: true,
        auto_open_treasure: true,
        activities: vec![StoredAssistantActivityConfig {
            kind: StoredAssistantActivityKind::Combat,
            enabled: true,
            filter: StoredAssistantTargetFilter {
                include_exact_names: vec!["武夷山强盗".into()],
                excluded_monster_grades: vec![crate::models::MonsterGrade::Gold],
                boss_policy: StoredAssistantBossPolicy::ExcludeBosses,
                preferences: vec![StoredAssistantTargetPreference {
                    exact_name: "武夷山强盗".into(),
                    priority: 1,
                    ..Default::default()
                }],
                ..StoredAssistantTargetFilter::default()
            },
        }],
        attack_skills: Vec::new(),
        support_skills: Vec::new(),
    };

    let update = C2sMsg::AssistantUpdateConfig {
        client_request_id: 1,
        run_id: 0,
        expected_runtime_revision: 2,
        expected_config_revision: 3,
        config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
        config: config.clone(),
    };
    assert!(matches!(
        decode_c2s(&encode_c2s(&update)).expect("typed assistant config C2S"),
        C2sMsg::AssistantUpdateConfig {
            client_request_id: 1,
            run_id: 0,
            expected_runtime_revision: 2,
            expected_config_revision: 3,
            config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
            config: decoded,
        } if decoded == config
    ));
    assert!(matches!(
        decode_c2s(&encode_c2s(&C2sMsg::AssistantStart {
            client_request_id: 2,
            expected_runtime_revision: 2,
            expected_config_revision: 4,
        }))
        .expect("typed assistant start C2S"),
        C2sMsg::AssistantStart {
            client_request_id: 2,
            expected_runtime_revision: 2,
            expected_config_revision: 4,
        }
    ));
    assert!(matches!(
        decode_c2s(&encode_c2s(&C2sMsg::AssistantStop {
            client_request_id: 3,
            run_id: 9,
            expected_runtime_revision: 5,
        }))
        .expect("typed assistant stop C2S"),
        C2sMsg::AssistantStop {
            client_request_id: 3,
            run_id: 9,
            expected_runtime_revision: 5,
        }
    ));

    assert!(matches!(
        decode_c2s(&encode_c2s(&C2sMsg::AssistantSnapshotRequest {
            client_request_id: 42,
        }))
        .expect("typed assistant snapshot request C2S"),
        C2sMsg::AssistantSnapshotRequest {
            client_request_id: 42,
        }
    ));

    let exchange = C2sMsg::AssistantExchange {
        kind: AssistantExchangeKind::DemonSoul,
        running: true,
    };
    assert!(matches!(
        decode_c2s(&encode_c2s(&exchange)).expect("typed assistant exchange C2S"),
        C2sMsg::AssistantExchange {
            kind: AssistantExchangeKind::DemonSoul,
            running: true,
        }
    ));

    // This is the exact size-prefixed frame emitted by the release WASM
    // client in the real-Chrome exchange regression.  Keeping the browser
    // bytes here catches client/server generated-union drift, which a
    // same-crate round trip cannot detect.
    let browser_frame = [
        40, 0, 0, 0, 12, 0, 0, 0, 8, 0, 12, 0, 7, 0, 8, 0, 8, 0, 0, 0, 0, 0, 0, 92, 12, 0, 0,
        0, 8, 0, 8, 0, 6, 0, 7, 0, 8, 0, 0, 0, 0, 0, 1, 1,
    ];
    assert!(matches!(
        decode_c2s(&browser_frame).expect("release WASM assistant exchange C2S"),
        C2sMsg::AssistantExchange {
            kind: AssistantExchangeKind::DemonSoul,
            running: true,
        }
    ));

    let snapshot = S2cMsg::AssistantSnapshot {
        run_id: 9,
        runtime_revision: 5,
        config_revision: 4,
        phase: AssistantRuntimePhase::AwaitingAction,
        reason: AssistantRuntimeStopReason::None,
        target_entity_id: "npc.42".into(),
        current_skill_id: "skill.fire".into(),
        started_at_server_ms: 1_000,
        config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
        validated_config: config.clone(),
        statistics: AssistantStatistics {
            sequence: 7,
            running_ms: 8_000,
            combat_ms: 6_000,
            kills: 2,
            experience: 300,
            currencies: vec![AssistantAmount {
                stable_id: "gold".into(),
                amount: 12,
            }],
            ..AssistantStatistics::default()
        },
        run_checkbox_checked: true,
    };
    assert!(matches!(
        decode_s2c(&encode_s2c(&snapshot)).expect("typed assistant snapshot"),
        S2cMsg::AssistantSnapshot {
            run_id: 9,
            runtime_revision: 5,
            config_revision: 4,
            phase: AssistantRuntimePhase::AwaitingAction,
            target_entity_id,
            current_skill_id,
            validated_config,
            statistics,
            run_checkbox_checked: true,
            ..
        } if target_entity_id == "npc.42"
            && current_skill_id == "skill.fire"
            && validated_config == config
            && statistics.kills == 2
            && statistics.currencies == vec![AssistantAmount {
                stable_id: "gold".into(),
                amount: 12,
            }]
    ));

    let events = [
        S2cMsg::AssistantStateChanged {
            run_id: 9,
            runtime_revision: 6,
            config_revision: 4,
            phase: AssistantRuntimePhase::Idle,
            reason: AssistantRuntimeStopReason::ManualOverride,
            target_entity_id: String::new(),
            current_skill_id: String::new(),
            changed_at_server_ms: 2_000,
            run_checkbox_checked: false,
        },
        S2cMsg::AssistantControlResult {
            client_request_id: 3,
            run_id: 9,
            runtime_revision: 6,
            config_revision: 4,
            kind: AssistantControlResultKind::Accepted,
            reason: String::new(),
        },
        S2cMsg::AssistantConfigChanged {
            config_revision: 4,
            config_version: ASSISTANT_CONFIG_SCHEMA_VERSION,
            validated_config: config.clone(),
            changed_at_server_ms: 3_000,
        },
    ];
    assert!(matches!(
        decode_s2c(&encode_s2c(&events[0])).expect("typed assistant state S2C"),
        S2cMsg::AssistantStateChanged {
            runtime_revision: 6,
            reason: AssistantRuntimeStopReason::ManualOverride,
            ..
        }
    ));
    assert!(matches!(
        decode_s2c(&encode_s2c(&events[1])).expect("typed assistant result S2C"),
        S2cMsg::AssistantControlResult {
            client_request_id: 3,
            kind: AssistantControlResultKind::Accepted,
            ..
        }
    ));
    assert!(matches!(
        decode_s2c(&encode_s2c(&events[2])).expect("typed assistant config S2C"),
        S2cMsg::AssistantConfigChanged {
            config_revision: 4,
            validated_config,
            ..
        } if validated_config == config
    ));
}

#[test]
fn diagnostic_log_request_roundtrips_over_flatbuffers() {
    let msg = S2cMsg::DiagnosticLogRequest {
        request_id: "diag-1700000000000-abcdef".into(),
        upload_url: "https://diag.example.com/v1/diag-log".into(),
        token: "0123456789abcdef".repeat(4),
        expires_unix_ms: 1_700_000_600_000,
        max_bytes: 512 * 1024,
        include: "game,launcher".into(),
    };
    let bytes = encode_s2c(&msg);
    assert!(matches!(
        decode_s2c(&bytes).expect("decode diag log request"),
        S2cMsg::DiagnosticLogRequest {
            request_id,
            upload_url,
            token,
            expires_unix_ms: 1_700_000_600_000,
            max_bytes: 524_288,
            include,
        } if request_id == "diag-1700000000000-abcdef"
            && upload_url == "https://diag.example.com/v1/diag-log"
            && token == "0123456789abcdef".repeat(4)
            && include == "game,launcher"
    ));
}
