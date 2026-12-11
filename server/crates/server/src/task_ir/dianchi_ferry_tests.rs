//! MP5 (2026-11-18 parity audit): the selected client's map1.big
//! `华中/洞庭湖.npc` places 滇池船夫 (section 8), the only way into the
//! 西南 maps. `\Talk\洞庭湖\滇池船夫.txt` hands off to
//! `\trap\华中\洞庭湖\滇池.txt`, which requires a nearby 滇池船夫
//! (`GetNpcNum`) and 五飞 before `LoadMap("\map\西南\滇池.map")`.

use super::*;
use xlqy3_shared::models::{AscClass, EntityInteraction, EntityKind};

#[test]
fn dianchi_boatman_on_dongting_lake_ferries_to_dianchi() {
    // Arrange
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("task objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    let mut world = crate::world::World::new(
        crate::world::load_npc_templates(&data).expect("NPC templates"),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::load(&data),
        crate::mounts::MountCatalogue::default(),
    );
    crate::world::load_and_spawn_all_maps(&mut world, &data).expect("spawn source maps");
    let boatman = world.maps["洞庭湖"]
        .npcs
        .iter()
        .find(|npc| npc.template.name == "滇池船夫")
        .expect("滇池船夫 is placed on 洞庭湖");
    let script = ir
        .script(r"talk\洞庭湖\滇池船夫.txt")
        .expect("滇池船夫 talk script");
    let mut player = PlayerState {
        location: xlqy3_shared::models::PlayerLocation {
            map: "洞庭湖".into(),
            x: boatman.x + 40,
            y: boatman.y + 20,
            ..Default::default()
        },
        profile: xlqy3_shared::models::PlayerProfile {
            asc_class: AscClass::Fifth,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    let runtime = || TaskRuntime {
        objectives: Some(&objectives),
        items: Some(&items),
        skills: Some(&skills),
        ir: Some(&ir),
        maps: Some(&world.maps),
        portals: Some(&portals),
        ..TaskRuntime::default()
    };
    let mut session =
        TaskDialogueSession::new(script, boatman.id.clone(), &player).expect("滇池船夫 session");

    // Act: continue the greeting and answer "好的，我要去!".
    let mut advance = session
        .start_inner(&mut player, runtime())
        .expect("start 滇池船夫");
    for _ in 0..8 {
        if advance.complete {
            break;
        }
        let Some(S2cMsg::DialogueNode {
            interaction_id,
            node_id,
            kind,
            choices,
            ..
        }) = advance.message.as_ref()
        else {
            panic!("unexpected 滇池船夫 step: {:#?}", advance.message);
        };
        let (response, choice) = match kind {
            DialogueNodeKind::Choice | DialogueNodeKind::ChoiceTable => {
                let choice = choices
                    .iter()
                    .find(|choice| choice.label == "好的，我要去!")
                    .unwrap_or_else(|| panic!("no ferry choice in {choices:#?}"));
                (DialogueResponseKind::Choose, choice.id.clone())
            }
            _ => (DialogueResponseKind::Continue, String::new()),
        };
        advance = session
            .respond_inner(
                &interaction_id.clone(),
                &node_id.clone(),
                response,
                &choice,
                "",
                &mut player,
                runtime(),
            )
            .expect("answer 滇池船夫");
    }

    // Assert
    assert_eq!(
        (
            boatman.spawn_id.as_str(),
            boatman.entity_kind,
            boatman.interaction,
            boatman.x,
            boatman.y
        ),
        (
            "npc-spawn/华中/洞庭湖/008",
            EntityKind::FriendlyNpc,
            EntityInteraction::Talk,
            3_599,
            17_227
        )
    );
    assert!(advance.complete, "滇池船夫 dialogue did not finish");
    assert!(advance.effects.travel_changed);
    assert_eq!(
        (
            player.location.map.as_str(),
            player.location.x,
            player.location.y,
            player.location.move_direction
        ),
        ("滇池", 17_762, 878, 5)
    );
}
