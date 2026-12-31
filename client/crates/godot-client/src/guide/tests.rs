use super::goal::only_answer;
use super::quest::{LOST_MS, SETTLE_MS};
use super::*;
use crate::mobile_commands_impl::MobileCmd;
use xlqy_core::{Convo, DialogueChoice, DialogueNodeKind, Entity, EntityInteraction, QuestObj};

fn quest(npc: &str, goals: &[(&str, i64, i64)]) -> Quest {
    Quest {
        id: "q".into(),
        title: "寻回法器".into(),
        status: "进行中".into(),
        npc: npc.into(),
        objectives: goals
            .iter()
            .map(|&(target, progress, required)| QuestObj {
                target: target.into(),
                progress,
                required,
                complete: progress >= required,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

fn town() -> places::Here<'static> {
    places::Here { map: "杭州城", pos: (0.0, 0.0) }
}

fn world(map: &str, quests: Vec<Quest>) -> WorldSnapshot {
    let mut world = WorldSnapshot { quests, ..Default::default() };
    world.char.map = map.into();
    world
}

fn scene(world: &WorldSnapshot, pos: Vec2, now_ms: u64) -> Scene<'_> {
    Scene {
        world,
        map_ready: true,
        pos,
        walking: false,
        assistant_running: false,
        now_ms,
        map_size: Vec2::new(28_160.0, 19_200.0),
        passable: &|_, _| true,
    }
}

fn convo(labels: &[&str]) -> Convo {
    Convo {
        interaction_id: "i".into(),
        node_id: "n".into(),
        kind: if labels.is_empty() { DialogueNodeKind::Line } else { DialogueNodeKind::Choice },
        choices: labels
            .iter()
            .map(|label| DialogueChoice { label: (*label).into(), ..Default::default() })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn a_trip_to_another_map_walks_to_the_first_portal() {
    // Arrange
    let here = world("杭州城", Vec::new());
    let hop = places::portal_graph().plan("杭州城", "七星洞").expect("route")[0].clone();
    let mut guide = Guide::default();
    guide.start_trip(Trip::new("七星洞", None, None, "前往七星洞"));
    guide.tick(&scene(&here, Vec2::ZERO, 0));

    // Act
    let steps = guide.tick(&scene(&here, Vec2::ZERO, 1_000));

    // Assert: the first stretch of the way to the portal.
    let portal = Vec2::new(hop.point.0, hop.point.1);
    let [Step::Walk(point)] = &steps[..] else { panic!("{steps:?}") };
    assert!(point.distance(portal) < Vec2::ZERO.distance(portal));
}

#[test]
fn a_fence_only_a_mount_crosses_makes_the_guide_ride() {
    // Arrange
    let fence = |at: Vec2, riding: bool| riding || !(6_400.0..6_464.0).contains(&at.x);
    let mut world = world("杭州城", Vec::new());
    let slot = i64::from(xlqy_core::EquipSlot::Mount.to_idx());
    world.equip.push(xlqy_core::ItemInstance { i: slot, ..Default::default() });
    let mut guide = Guide::default();
    guide.start_trip(Trip::new("杭州城", Some(Vec2::new(12_000.0, 200.0).into()), None, "x"));

    // Act
    let mut ask = |world: &WorldSnapshot, now| {
        let mut scene = scene(world, Vec2::splat(200.0), now);
        scene.passable = &fence;
        guide.tick(&scene)
    };
    ask(&world, 1_000);
    let on_foot = ask(&world, 2_000);
    world.char.mount = true;
    let riding = ask(&world, 5_000);

    // Assert
    assert_eq!(on_foot, vec![Step::command("mount", "", 0)]);
    assert!(matches!(riding[..], [Step::Walk(_)]), "{riding:?}");
}

#[test]
fn a_trip_ends_on_a_map_that_needs_no_point() {
    // Arrange
    let there = world("七星洞", Vec::new());
    let mut guide = Guide::default();
    guide.start_trip(Trip::new("七星洞", None, None, "前往七星洞"));
    guide.tick(&scene(&there, Vec2::ZERO, 0));

    // Act
    let steps = guide.tick(&scene(&there, Vec2::ZERO, 1_000));

    // Assert
    assert!(steps.is_empty());
    assert!(!guide.active());
}

#[test]
fn a_trip_near_the_npc_opens_the_dialogue() {
    // Arrange
    let mut here = world("杭州城", Vec::new());
    here.entities.push(Entity {
        id: "npc-1".into(),
        name: "慧明方丈".into(),
        kind: "npc".into(),
        interaction: EntityInteraction::Talk,
        ..Default::default()
    });
    let mut guide = Guide::default();
    let point = Vec2::new(100.0, 0.0);
    guide.start_trip(Trip::new("杭州城", Some(point.into()), Some("慧明方丈"), "前往杭州城见慧明方丈"));
    guide.tick(&scene(&here, Vec2::ZERO, 0));

    // Act
    let steps = guide.tick(&scene(&here, Vec2::ZERO, 1_000));

    // Assert
    assert_eq!(steps, vec![Step::command("interact", "npc-1", 0)]);
}

#[test]
fn an_unreachable_map_says_so_and_stops() {
    // Arrange
    let here = world("没有路的地方", Vec::new());
    let mut guide = Guide::default();
    guide.start_trip(Trip::new("杭州城", None, None, "前往杭州城"));
    guide.tick(&scene(&here, Vec2::ZERO, 0));

    // Act
    let steps = guide.tick(&scene(&here, Vec2::ZERO, 1_000));

    // Assert
    assert!(matches!(&steps[..], [Step::Notice(text)] if text.contains("杭州城")));
    assert!(!guide.active());
}

#[test]
fn an_open_goal_is_hunted_before_the_npc() {
    // Arrange
    let quest = quest("慧明方丈", &[("黑蚂蚁", 0, 5)]);

    // Act
    let goal = next_goal(&quest, town(), &[]);

    // Assert
    assert!(matches!(goal, Goal::Hunt { source, .. } if source.name == "黑蚂蚁"));
}

#[test]
fn a_met_goal_goes_back_to_the_npc() {
    // Arrange
    let quest = quest("慧明方丈", &[("黑蚂蚁", 5, 5)]);

    // Act
    let goal = next_goal(&quest, town(), &[]);

    // Assert
    assert!(matches!(goal, Goal::Visit { npc, .. } if npc == "慧明方丈"));
}

#[test]
fn a_person_named_only_in_the_text_is_visited() {
    // Arrange
    let mut quest = quest("", &[]);
    quest.description = "初到杭州，巧遇故人<color=10,250,200>韩闯[30,143]</color>！".into();

    // Act
    let goal = next_goal(&quest, town(), &[]);

    // Assert
    assert!(matches!(goal, Goal::Visit { npc, .. } if npc == "韩闯"));
}

#[test]
fn a_short_unmarked_name_is_visited_when_the_quest_names_nobody_else() {
    // Arrange
    let mut done = quest("", &[("绸缎", 1, 1)]);
    done.text = "在杭州城外找到强盗，帮朱妮找回绸缎".into();

    // Act
    let goal = next_goal(&done, town(), &[]);

    // Assert
    assert!(matches!(goal, Goal::Visit { npc, .. } if npc == "朱妮"));
}

#[test]
fn a_person_the_description_only_mentions_comes_after_the_marked_one() {
    // Arrange
    let mut done = quest("", &[("螳螂卵", 2, 2)]);
    done.text = "找到螳螂卵两份来换云南白药。".into();
    done.description = "到商贩那里帮朱妮买云南白药".into();

    // Act
    let first = next_goal(&done, town(), &[]);
    let second = next_goal(&done, town(), &["商贩".into()]);

    // Assert
    assert!(matches!(first, Goal::Visit { npc, .. } if npc == "商贩"));
    assert!(matches!(second, Goal::Visit { npc, .. } if npc == "朱妮"));
}

#[test]
fn a_goal_the_tables_do_not_know_is_left_to_the_player() {
    // Arrange
    let quest = quest("", &[("谁也不知道的东西", 0, 1)]);

    // Act
    let goal = next_goal(&quest, town(), &[]);

    // Assert
    assert!(matches!(goal, Goal::Player(_)));
}

#[test]
fn the_only_way_on_is_answered() {
    assert_eq!(only_answer(&convo(&["好的，我马上去", "等一下"]), ""), Some(0));
}

#[test]
fn two_real_answers_are_left_to_the_player() {
    assert_eq!(only_answer(&convo(&["帮助东施", "帮助西施", "离开"]), ""), None);
}

#[test]
fn an_answer_that_costs_money_is_left_to_the_player() {
    for paid in ["支付500仙币", "交5万钱", "20,000钱进入"] {
        assert_eq!(only_answer(&convo(&[paid, "离开"]), ""), None, "{paid}");
    }
}

#[test]
fn the_quest_name_picks_its_answer_from_a_menu() {
    assert_eq!(only_answer(&convo(&["打听消息", "寻回法器", "离开"]), "寻回法器"), Some(1));
}

fn monster(name: &str, at: Vec2) -> Entity {
    Entity {
        id: "m".into(),
        name: name.into(),
        kind: "enemy".into(),
        x: at.x as i64,
        y: at.y as i64,
        hp: 10,
        hp_max: 10,
        ..Default::default()
    }
}

/// A guide that hunts 花蝴蝶, which live all over 杭州城 outside the walls.
fn butterfly_hunt() -> (Guide, WorldSnapshot) {
    let quest = quest("严老汉", &[("花蝴蝶", 0, 5)]);
    let here = world("杭州城", vec![quest.clone()]);
    let mut guide = Guide::default();
    guide.start_quest(&quest, &here, 0);
    (guide, here)
}

fn run(guide: &mut Guide, here: &WorldSnapshot, pos: Vec2, from_ms: u64, to_ms: u64) -> Vec<Step> {
    (from_ms..to_ms).step_by(500).flat_map(|at| guide.tick(&scene(here, pos, at))).collect()
}

#[test]
fn a_monster_that_lives_all_over_the_map_is_looked_for_outside_the_city() {
    // Arrange
    let (mut guide, here) = butterfly_hunt();
    let city_centre = Vec2::new(14_100.0, 9_100.0);

    // Act
    let steps = run(&mut guide, &here, city_centre, 0, 4_000);

    // Assert
    assert!(matches!(steps.first(), Some(Step::Walk(_))), "{steps:?}");
    let point = guide.trip.as_ref().and_then(|trip| trip.point).expect("a place to search");
    assert!(places::in_city("杭州城", (city_centre.x, city_centre.y)));
    assert!(!places::in_city("杭州城", point), "{point:?}");
}

#[test]
fn the_assistant_starts_when_the_monster_is_in_view() {
    // Arrange
    let (mut guide, mut here) = butterfly_hunt();
    let pos = Vec2::new(1_000.0, 1_000.0);
    here.entities.push(monster("花蝴蝶", pos + Vec2::new(100.0, 0.0)));

    // Act
    let steps = run(&mut guide, &here, pos, 0, 4_000);

    // Assert
    assert_eq!(steps, vec![Step::command("assistant_run", "", 1)]);
}

#[test]
fn an_animal_wanted_alive_is_caught_on_foot_and_not_fought() {
    // Arrange
    let mut catch = quest("韩闯", &[("山鸡", 0, 1)]);
    catch.text = "帮韩闯捕捉1只活的山鸡".into();
    let mut here = world("杭州城", vec![catch.clone()]);
    let pos = Vec2::new(1_000.0, 1_000.0);
    here.entities.push(monster("山鸡", pos + Vec2::new(30.0, 0.0)));
    here.char.mount = true;
    here.quick_skill_ids[9] = CATCH_SKILL.into();
    let mut guide = Guide::default();
    guide.start_quest(&catch, &here, 0);

    // Act
    let mounted = run(&mut guide, &here, pos, 0, 4_000);
    here.char.mount = false;
    let on_foot = run(&mut guide, &here, pos, 8_000, 8_500);

    // Assert
    assert_eq!(mounted.first(), Some(&Step::command("mount", "", 0)));
    assert!(matches!(on_foot[..], [Step::Catch { .. }]), "{on_foot:?}");
}

#[test]
fn a_fight_that_gets_nowhere_stops_although_the_search_starts_again() {
    // Arrange
    let (mut guide, mut here) = butterfly_hunt();
    let pos = Vec2::new(1_000.0, 1_000.0);
    here.entities.push(monster("花蝴蝶", pos + Vec2::new(100.0, 0.0)));
    let gone = WorldSnapshot { entities: Vec::new(), ..here.clone() };

    // Act: the monster comes and goes for six minutes.
    for minute in 0..6 {
        let from = minute * 60_000;
        for at in (from..from + 60_000).step_by(500) {
            let world = if at < from + 30_000 { &here } else { &gone };
            let mut scene = scene(world, pos, at);
            scene.assistant_running = at > 4_000;
            guide.tick(&scene);
        }
    }

    // Assert
    assert!(guide.waiting(), "{}", guide.status());
}

#[test]
fn a_hunt_led_astray_goes_back_to_where_the_monster_lives() {
    // Arrange: the toad lives in one place; the assistant ran far from it.
    let toad = quest("苦道人", &[("守月蓝毒蛙", 0, 1)]);
    let mut here = world("仙霞岭", vec![toad.clone()]);
    let home = Vec2::new(23_626.0, 17_947.0);
    here.entities.push(monster("守月蓝毒蛙", home));
    let mut guide = Guide::default();
    guide.start_quest(&toad, &here, 0);
    let started = run(&mut guide, &here, home, 0, 3_000);
    here.entities.clear();
    let away = home - Vec2::new(3_000.0, 0.0);

    // Act
    let steps: Vec<Step> = (3_000..20_000)
        .step_by(500)
        .flat_map(|at| {
            let running = at < 17_000;
            guide.tick(&Scene { assistant_running: running, ..scene(&here, away, at) })
        })
        .collect();

    // Assert
    assert_eq!(started, vec![Step::command("assistant_run", "", 1)]);
    assert!(steps.iter().any(|step| matches!(step, Step::Walk(_))), "{steps:?}");
}

#[test]
fn a_person_who_only_explains_another_one_is_not_visited_first() {
    // Arrange
    let mut master = quest("", &[]);
    master.text = "到武夷山找苦道人的师父弦真。".into();
    let here = world("仙霞岭", vec![master.clone()]);

    // Act
    let goal = next_goal(&master, super::goal::here(&here, Vec2::new(1_000.0, 1_000.0)), &[]);

    // Assert
    assert!(matches!(&goal, Goal::Visit { npc, .. } if npc == "弦真"), "{goal:?}");
}

#[test]
fn a_step_made_of_other_quests_is_left_to_the_player_without_a_walk() {
    // Arrange
    let mut deeds = quest("", &[]);
    deeds.text = "完成释武尊的要求，做十二件好事!".into();
    deeds.description = "初见释武尊，受弦真君的嘱托，指导自己的修练。".into();

    // Act
    let goal = next_goal(&deeds, town(), &["释武尊".into()]);

    // Assert
    assert!(matches!(&goal, Goal::Player(why) if why.contains("十二件好事")), "{goal:?}");
}

#[test]
fn a_talk_that_moves_the_quest_on_without_a_word_is_repeated_at_once() {
    // Arrange: standing beside 弦真, who was just spoken to.
    let mut master = quest("弦真", &[]);
    let mut here = world("武夷山", vec![master.clone()]);
    let pos = Vec2::new(4_576.0, 796.0);
    here.entities.push(Entity {
        id: "master".into(),
        kind: "npc".into(),
        hp: 0,
        hp_max: 0,
        ..monster("弦真", Vec2::new(4_593.0, 700.0))
    });
    let mut guide = Guide::default();
    guide.start_quest(&master, &here, 0);
    let first = run(&mut guide, &here, pos, 0, 2_000);
    master.step += 1;
    here.quests = vec![master];

    // Act: sooner than an unanswered talk is tried again.
    let second = run(&mut guide, &here, pos, 2_000, 4_500);

    // Assert
    assert_eq!(first, vec![Step::command("interact", "master", 0)]);
    assert_eq!(second, vec![Step::command("interact", "master", 0)]);
}

/// A toad hunt that 仙侣助手 left for something else, back at the toad.
fn toad_left_alone() -> (Guide, WorldSnapshot, Vec2) {
    let toad = quest("苦道人", &[("守月蓝毒蛙", 0, 1)]);
    let mut here = world("仙霞岭", vec![toad.clone()]);
    let home = Vec2::new(23_626.0, 17_947.0);
    here.char.life = [100, 100];
    let mut guide = Guide::default();
    guide.start_quest(&toad, &here, 0);
    run(&mut guide, &here, home, 0, 3_000);
    for at in (3_000..20_000).step_by(500) {
        let away = home - Vec2::new(3_000.0, 0.0);
        guide.tick(&Scene { assistant_running: true, ..scene(&here, away, at) });
    }
    here.entities.push(monster("守月蓝毒蛙", home));
    (guide, here, home)
}

#[test]
fn a_monster_the_assistant_left_alone_is_hit_by_the_guide() {
    // Arrange
    let (mut guide, here, home) = toad_left_alone();

    // Act
    let steps = run(&mut guide, &here, home, 20_000, 26_000);

    // Assert
    assert!(steps.contains(&Step::command("interact", "m", 0)), "{steps:?}");
    assert!(!steps.contains(&Step::command("assistant_run", "", 1)), "{steps:?}");
}

#[test]
fn the_assistant_picks_up_what_a_monster_hit_by_the_guide_dropped() {
    // Arrange
    let (mut guide, mut here, home) = toad_left_alone();
    run(&mut guide, &here, home, 20_000, 26_000);
    here.entities.clear();

    // Act
    let steps = run(&mut guide, &here, home, 26_000, 28_000);

    // Assert
    assert_eq!(steps, vec![Step::command("assistant_run", "", 1)]);
}

#[test]
fn a_monster_that_cannot_be_hit_goes_back_to_the_assistant() {
    // Arrange
    let (mut guide, here, home) = toad_left_alone();

    // Act: its life never changes.
    let steps = run(&mut guide, &here, home, 20_000, 36_000);

    // Assert
    assert!(steps.contains(&Step::command("assistant_run", "", 1)), "{steps:?}");
}

#[test]
fn a_weak_character_leaves_the_fight_to_the_assistant_which_heals() {
    // Arrange
    let (mut guide, mut here, home) = toad_left_alone();
    run(&mut guide, &here, home, 20_000, 26_000);
    here.char.life = [40, 100];

    // Act
    let steps = run(&mut guide, &here, home, 26_000, 28_000);

    // Assert
    assert_eq!(steps, vec![Step::command("assistant_run", "", 1)]);
}

#[test]
fn a_hunt_moves_on_when_no_such_monster_is_left_in_view() {
    // Arrange
    let (mut guide, mut here) = butterfly_hunt();
    let pos = Vec2::new(1_000.0, 1_000.0);
    here.entities.push(monster("花蝴蝶", pos));
    run(&mut guide, &here, pos, 0, 2_500);
    here.entities.clear();

    let hunting = Scene { assistant_running: true, ..scene(&here, pos, 2_500 + LOST_MS) };
    guide.tick(&hunting);

    // Act
    let steps = run(&mut guide, &here, pos, 3_000 + LOST_MS, 6_000 + LOST_MS);

    // Assert
    assert!(steps.iter().any(|step| matches!(step, Step::Walk(_))), "{steps:?}");
}

#[test]
fn a_monster_in_view_is_walked_up_to_first() {
    // Arrange
    let (mut guide, mut here) = butterfly_hunt();
    let pos = Vec2::new(1_000.0, 1_000.0);
    let butterfly = pos + Vec2::new(400.0, 0.0);
    here.entities.push(monster("花蝴蝶", butterfly));

    // Act
    let steps = run(&mut guide, &here, pos, 0, 2_500);

    // Assert
    assert_eq!(steps, vec![Step::Walk(butterfly)]);
}

#[test]
fn a_prologue_that_never_ends_makes_way_for_the_quest_it_gave() {
    // Arrange: the player is asked to do the step, and it hands out a quest.
    let prologue = quest("", &[]);
    let before = world("杭州城", vec![prologue.clone()]);
    let mut guide = Guide::default();
    guide.start_quest(&prologue, &before, 0);
    run(&mut guide, &before, Vec2::ZERO, 500, 4_000);
    let next = Quest { id: "next".into(), ..quest("慧海禅师", &[]) };
    let after = world("杭州城", vec![prologue, next]);

    // Act
    run(&mut guide, &after, Vec2::ZERO, 5_000, 9_000);

    // Assert
    assert_eq!(guide.quest_id(), Some("next"));
    assert!(!guide.waiting());
}

#[test]
fn an_npc_gets_time_to_answer_although_a_corner_is_near() {
    // Arrange: close to the NPC with a corner of the route right here.
    let mut here = world("杭州城", Vec::new());
    here.entities.push(Entity { kind: "npc".into(), ..monster("韩闯", Vec2::new(1_300.0, 1_000.0)) });
    here.entities[0].interaction = EntityInteraction::Talk;
    let pos = Vec2::splat(1_000.0);
    let mut guide = Guide::default();
    let mut trip = Trip::new("杭州城", Some(Vec2::new(1_300.0, 1_000.0).into()), Some("韩闯"), "x");
    trip.on_map = "杭州城".into();
    trip.path = vec![pos.into(), (1_300.0, 1_000.0)];
    guide.start_trip(trip);

    // Act
    let steps = (1_000..2_000).step_by(20).flat_map(|at| guide.tick(&scene(&here, pos, at)));

    // Assert
    assert_eq!(steps.count(), 1);
    assert!(guide.active());
}

#[test]
fn a_person_far_away_who_is_only_mentioned_is_not_visited() {
    // Arrange
    let silent = quest("", &[]);
    let here = world("杭州城", vec![silent.clone()]);
    let mut talking = here.clone();
    talking.convo = Some(Convo { text: "弦真君的气?".into(), ..convo(&[]) });
    let mut guide = Guide::default();
    guide.start_quest(&silent, &here, 0);

    // Act
    run(&mut guide, &talking, Vec2::ZERO, 0, 2_000);
    run(&mut guide, &here, Vec2::ZERO, 2_000, 6_000);

    // Assert
    assert!(guide.waiting(), "{}", guide.status());
}

#[test]
fn a_quest_without_a_word_goes_to_the_person_the_talk_spoke_of() {
    // Arrange: 仙霞接人 shows nothing; 朱妮 says whom to tell.
    let silent = quest("", &[]);
    let here = world("杭州城", vec![silent.clone()]);
    let mut talking = here.clone();
    let text = "你先去给韩闯说，我一会儿就回去!".into();
    talking.convo = Some(Convo { text, ..convo(&[]) });
    let mut guide = Guide::default();
    guide.start_quest(&silent, &here, 0);

    // Act
    run(&mut guide, &talking, Vec2::ZERO, 0, 2_000);
    run(&mut guide, &here, Vec2::ZERO, 2_000, 6_000);

    // Assert
    assert!(guide.status().contains("韩闯"), "{}", guide.status());
    assert!(!guide.waiting());
}

#[test]
fn the_same_person_is_asked_twice_and_then_the_player() {
    // Arrange: 韩闯 takes the pheasant only in the second talk.
    let done = quest("韩闯", &[("山鸡", 1, 1)]);
    let before = world("杭州城", vec![done]);
    let mut talking = before.clone();
    talking.convo = Some(convo(&[]));
    let mut guide = Guide::default();
    guide.start_quest(&before.quests[0], &before, 0);
    let mut talk = |from: u64| {
        run(&mut guide, &before, Vec2::ZERO, from, from + 4_000);
        run(&mut guide, &talking, Vec2::ZERO, from + 4_000, from + 5_000);
        run(&mut guide, &before, Vec2::ZERO, from + 5_000, from + 8_000);
        guide.waiting()
    };

    // Act
    let after_first = talk(0);
    let after_second = talk(10_000);

    // Assert
    assert!(!after_first);
    assert!(after_second);
}

#[test]
fn the_giver_hears_the_yes_before_the_next_person_is_visited() {
    // Arrange: 韩闯 takes the pheasant and hands out 河东母狮 without a word.
    let mut done = quest("韩闯", &[]);
    let mut before = world("杭州城", vec![done.clone()]);
    let mut giver = monster("韩闯", Vec2::new(300.0, 0.0));
    giver.kind = "npc".into();
    giver.interaction = EntityInteraction::Talk;
    before.entities.push(giver);
    let mut guide = Guide::default();
    guide.start_quest(&done, &before, 0);
    run(&mut guide, &before, Vec2::ZERO, 0, 2_000);
    done.status = "已完成".into();
    let next = Quest { id: "next".into(), ..quest("朱妮", &[]) };
    let after = WorldSnapshot { quests: vec![done, next], ..before };

    // Act
    let steps = run(&mut guide, &after, Vec2::ZERO, 2_000, 6_000);

    // Assert
    assert_eq!(guide.quest_id(), Some("next"));
    assert_eq!(steps, vec![Step::command("interact", "m", 0)]);
}

/// Ends a quest beside its person and returns what the guide still does.
fn steps_after_the_end(hierarchy: &[&str]) -> Vec<Step> {
    let mut done = quest("朱妮", &[]);
    done.hierarchy = hierarchy.iter().map(|level| (*level).into()).collect();
    let mut here = world("杭州城", vec![done.clone()]);
    let mut person = monster("朱妮", Vec2::new(300.0, 0.0));
    person.kind = "npc".into();
    person.interaction = EntityInteraction::Talk;
    here.entities.push(person);
    let mut guide = Guide::default();
    guide.start_quest(&done, &here, 0);
    run(&mut guide, &here, Vec2::ZERO, 0, 2_000);
    here.quests[0].status = "已完成".into();
    run(&mut guide, &here, Vec2::ZERO, 2_000, 30_000)
}

#[test]
fn the_end_of_a_story_quest_is_followed_by_one_more_talk() {
    let steps = steps_after_the_end(&["主线任务", "第一章"]);
    assert!(matches!(steps[..], [Step::Command { verb: "interact", .. }, Step::Notice(_)]), "{steps:?}");
}

#[test]
fn the_end_of_a_repeatable_quest_stops_the_guide() {
    let steps = steps_after_the_end(&["循环任务"]);
    assert!(matches!(steps[..], [Step::Notice(_)]), "{steps:?}");
}

#[test]
fn a_daily_activity_is_not_taken_for_the_next_quest() {
    // Arrange
    let mut done = quest("", &[]);
    let here = world("杭州城", vec![done.clone()]);
    let mut guide = Guide::default();
    guide.start_quest(&done, &here, 0);
    done.status = "已完成".into();
    let daily = Quest { id: "daily".into(), activity: true, ..quest("活动大使", &[]) };
    let after = world("杭州城", vec![done, daily]);

    // Act
    run(&mut guide, &after, Vec2::ZERO, 500, 4_000);

    // Assert
    assert!(!guide.active());
}

#[test]
fn moving_the_stick_stops_a_guided_quest() {
    // Arrange
    let quest = quest("慧明方丈", &[]);
    let here = world("杭州城", vec![quest.clone()]);
    let mut guide = Guide::default();
    guide.start_quest(&quest, &here, 0);
    let mut cmds = vec![crate::mobile_commands_impl::MobileCmd {
        verb: "stick".into(),
        arg: String::new(),
        a: 900,
        b: 0,
    }];

    // Act
    let steps = commands::take(&mut guide, &mut cmds, &here, Vec2::ZERO, 100);

    // Assert
    assert!(!guide.active());
    assert_eq!(cmds.len(), 1, "the stick still moves the character");
    assert!(matches!(&steps[..], [Step::Notice(_)]));
}

#[test]
fn a_waiting_guide_keeps_waiting_while_the_player_moves() {
    // Arrange
    let quest = quest("", &[("谁也不知道的东西", 0, 1)]);
    let here = world("杭州城", vec![quest.clone()]);
    let mut guide = Guide::default();
    guide.start_quest(&quest, &here, 0);
    guide.tick(&scene(&here, Vec2::ZERO, 10));

    // Act
    let steps = guide.interrupt();

    // Assert
    assert!(steps.is_empty());
    assert!(guide.active() && guide.waiting());
}

#[test]
fn a_quest_step_made_by_the_player_starts_the_guide_again() {
    // Arrange
    let before = quest("慧明方丈", &[("谁也不知道的东西", 0, 1)]);
    let here = world("没有路的地方", vec![before.clone()]);
    let mut guide = Guide::default();
    guide.start_quest(&before, &here, 0);
    guide.tick(&scene(&here, Vec2::ZERO, 10));
    let after = world("杭州城", vec![quest("慧明方丈", &[("谁也不知道的东西", 1, 1)])]);

    // Act
    guide.tick(&scene(&after, Vec2::ZERO, 1_000));
    guide.tick(&scene(&after, Vec2::ZERO, 1_000 + SETTLE_MS));

    // Assert
    assert!(!guide.waiting());
    assert!(guide.status().contains("慧明方丈"), "{}", guide.status());
}

#[test]
fn of_two_npcs_with_one_name_the_closer_one_is_chosen() {
    // Arrange
    let here = places::Here { map: "杭州城", pos: (8_300.0, 7_700.0) };

    // Act
    let place = places::nearest(here, places::npc_places("新手指导员"), "").expect("place");

    // Assert
    assert_eq!(place.point, Some((8_258.0, 7_693.0)));
}

#[test]
fn every_quest_giver_of_the_main_story_town_has_a_place() {
    for name in ["慧明方丈", "马致远", "新手指导员", "严老汉", "欧冶子"] {
        assert!(!places::npc_places(name).is_empty(), "{name}");
    }
}

/// The prologue as the server sends it once another quest runs beside it.
fn prologue() -> Quest {
    Quest {
        id: "序言".into(),
        description: "初到杭州，少不更事。巧遇故人<color=10,250,200>韩闯[30,143]</color>!".into(),
        ..quest("", &[])
    }
}

fn tap_link(guide: &mut Guide, here: &WorldSnapshot, number: i32) -> Vec<Step> {
    let mut commands = vec![MobileCmd {
        verb: "guide_link".into(),
        arg: "序言".into(),
        a: number,
        b: 0,
    }];
    let steps = commands::take(guide, &mut commands, here, Vec2::new(8_300.0, 7_700.0), 0);
    assert!(commands.is_empty());
    steps
}

#[test]
fn a_tapped_name_in_a_quest_text_is_walked_to() {
    for map in ["杭州城", "仙霞岭"] {
        // Arrange
        let here = world(map, vec![prologue()]);
        let mut guide = Guide::default();

        // Act
        let steps = tap_link(&mut guide, &here, 0);

        // Assert
        assert!(steps.is_empty(), "{steps:?}");
        assert_eq!(guide.status(), "前往杭州城找韩闯", "from {map}");
        assert!(guide.active());
    }
}

#[test]
fn a_link_the_quest_no_longer_has_does_nothing() {
    // Arrange: the step changed between the picture and the tap.
    let here = world("杭州城", vec![prologue()]);
    let mut guide = Guide::default();

    // Act
    let steps = tap_link(&mut guide, &here, 7);

    // Assert
    assert!(steps.is_empty());
    assert!(!guide.active());
}

#[test]
fn whatever_the_player_does_ends_the_walk_to_a_link() {
    for (verb, goes_on) in [
        ("stick", false),
        ("walk_to", false),
        ("jump", false),
        ("rest", false),
        ("attack", false),
        ("quick_skill", false),
        ("autoplay", false),
        ("sort_bag", true),
    ] {
        // Arrange
        let here = world("杭州城", vec![prologue()]);
        let mut guide = Guide::default();
        tap_link(&mut guide, &here, 0);
        let mut cmds =
            vec![MobileCmd { verb: verb.into(), arg: String::new(), a: 0, b: 0 }];

        // Act
        commands::take(&mut guide, &mut cmds, &here, Vec2::ZERO, 100);

        // Assert
        assert_eq!((guide.active(), cmds.len()), (goes_on, 1), "{verb}");
    }
}

#[test]
fn a_newcomer_without_a_quest_sees_whom_to_ask_first() {
    // Arrange
    let mut newcomer = world("杭州城", vec![prologue()]);
    newcomer.char.level = 1;
    let mut veteran = newcomer.clone();
    veteran.char.level = 60;

    // Act
    let [tip, none] = [&newcomer, &veteran]
        .map(|world| commands::project(&Guide::default(), world)["tip"].clone());

    // Assert
    assert_eq!(
        tip,
        serde_json::json!({ "title": "消灭害虫", "goal": "去找严老汉", "npc": "严老汉" })
    );
    assert!(none.is_null());
}
