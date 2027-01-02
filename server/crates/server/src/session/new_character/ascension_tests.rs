//! 飞升 free rank-1 skill grant and its login backfill (user decision
//! 2026-11-20, docs/new-character-starter-pack.md).

use super::onboard;
use crate::{db, task_ir::TaskDialogueSession, world::World};
use std::{collections::HashMap, path::Path};
use xlqy3_shared::models::{AscClass, AscPath, ItemContainer, PlayerState, Profession};

struct Fixture {
    world: World,
    objectives: crate::task_objectives::TaskObjectiveCatalogue,
    portals: crate::teleport::SourcePortalCatalogue,
}

fn fixture() -> Fixture {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load_required(&data).expect("skills");
    let mounts = crate::mounts::MountCatalogue::load(&data).expect("mounts");
    let task_ir = crate::task_ir::TaskIrCatalogue::load(&data).expect("task IR");
    let objectives = crate::task_objectives::TaskObjectiveCatalogue::load_with_ir(&data, &task_ir)
        .expect("task objectives");
    let mut world = World::new(
        HashMap::new(),
        skills,
        crate::passability::PassabilityMap::new(),
        mounts,
    );
    world.data_mut().items = crate::items::ItemCatalogue::load(&data).expect("items");
    world.data_mut().task_objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load_with_ir(&data, &task_ir)
            .expect("task objectives");
    world.data_mut().task_ir = Some(task_ir);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("portals");
    Fixture {
        world,
        objectives,
        portals,
    }
}

/// An onboarded 儒家 at `level` and `asc_class` with an empty bag.
fn onboarded(f: &Fixture, level: u8, asc_class: AscClass) -> PlayerState {
    let mut player = db::build_source_character(&db::SourceCharacterCreationSpec {
        name: "飞升技能".into(),
        source_gender: 0,
        source_portrait: 0,
        source_profession: 1,
        spawn_index: 0,
    })
    .expect("source constructor");
    onboard(&f.world, &mut player).expect("onboarding");
    player.inventory.bag.iter_mut().for_each(|slot| *slot = None);
    player.level = level;
    player.asc_class = asc_class;
    player.asc_path = AscPath::Immortal;
    player
}

fn stage_skill_ids(world: &World, player: &PlayerState) -> Vec<String> {
    let label = match player.profession {
        Profession::Buddhist => "释家",
        Profession::Scholar => "儒家",
        Profession::Taoist => "道家",
        Profession::None => unreachable!(),
    };
    let mut ids = world
        .data
        .skills
        .by_id
        .values()
        .filter(|t| (t.profession == label || t.profession == "生活") && t.max_level > 0)
        .map(|t| t.id.clone())
        .collect::<Vec<_>>();
    ids.sort();
    ids
}

fn rank(player: &PlayerState, id: &str) -> Option<u8> {
    player
        .skills
        .iter()
        .find(|entry| entry.skill_id == id)
        .map(|entry| entry.level)
}

/// The free rank of `id`: 5 for the gathering skills, 1 for the rest.
fn free(id: &str) -> u8 {
    if ["生活/挖矿", "生活/采集", "生活/剥取"].contains(&id) {
        5
    } else {
        1
    }
}

fn first_with_profession(world: &World, ids: &[String], profession: &str) -> String {
    ids.iter()
        .find(|id| world.data.skills.by_id[id.as_str()].profession == profession)
        .cloned()
        .expect("skill of profession")
}

/// Use the ascension pill `item` from bag slot 0 through its source script.
fn use_pill(f: &mut Fixture, player: &mut PlayerState, item: &str) {
    use_pill_script(f, player, item, &format!(r"task\物品\{item}.txt"));
}

/// Use `item` from the bag through the server script at `path`.
fn use_pill_script(f: &mut Fixture, player: &mut PlayerState, item: &str, path: &str) {
    let ir = f.world.data_mut().task_ir.take().expect("task IR");
    run_item_script(&f.world, &ir, &f.objectives, &f.portals, player, item, path);
    f.world.data_mut().task_ir = Some(ir);
}

fn run_item_script(
    world: &World,
    ir: &crate::task_ir::TaskIrCatalogue,
    objectives: &crate::task_objectives::TaskObjectiveCatalogue,
    portals: &crate::teleport::SourcePortalCatalogue,
    player: &mut PlayerState,
    item: &str,
    path: &str,
) {
    let script = ir.script(path).expect("ascension pill script");
    let pill = world.data.items.new_slot(item, 1).expect("pill");
    crate::inventory::receive_source_item_to_bag(&mut player.inventory, &world.data.items, pill)
        .expect("pill fits");
    let slot = player
        .inventory
        .bag
        .iter()
        .position(|slot| slot.as_ref().is_some_and(|held| held.name == item))
        .expect("pill in bag");
    let intent = crate::inventory::ItemScriptUse {
        container: ItemContainer::Bag,
        slot: u16::try_from(slot).unwrap(),
        selected_item: player.inventory.bag[slot].clone().unwrap(),
        script_file: script.virtual_path.clone(),
        delay_ticks: 0,
    };
    let mut session = TaskDialogueSession::new_item_script(script, player, &intent).unwrap();
    let advance = session
        .start_with_world_runtime(
            player,
            objectives,
            &world.data.items,
            &crate::crafting::CraftingCatalogue::default(),
            &world.data.skills,
            ir,
            &HashMap::new(),
            portals,
            &crate::flowers::SourceFlowerCatalogue::default(),
            &mut crate::death_scripts::SourceDeathScriptCatalogue::default(),
        )
        .expect("ascension pill script");
    assert!(advance.complete, "{item} finishes in one activation");
    assert!(advance.effects.skills_changed, "the skill snapshot is sent");
}

#[test]
fn second_ascension_relearns_every_stage_skill_at_rank_one_for_free() {
    // Arrange: a 一飞 at 70 with a trained combat skill, a trained life skill
    // and one skill missing from the list.
    let mut f = fixture();
    let mut player = onboarded(&f, 70, AscClass::First);
    let ids = stage_skill_ids(&f.world, &player);
    let combat = first_with_profession(&f.world, &ids, "儒家");
    let life = first_with_profession(&f.world, &ids, "生活");
    let missing = ids.last().unwrap().clone();
    player.skills.iter_mut().for_each(|entry| {
        if entry.skill_id == combat {
            entry.level = 5;
        } else if entry.skill_id == life {
            entry.level = 8;
        }
    });
    player.skills.retain(|entry| entry.skill_id != missing);
    player.fight_pts = 0;
    let (gold, item_gold) = (player.gold, player.item_gold);

    // Act
    use_pill(&mut f, &mut player, "二次飞升丹");

    // Assert: ResetFightPoint(0) puts combat skills back to the free rank 1
    // and sets the source level + 5 × class fight points; the grant adds the
    // missing skill at rank 1 without spending them, and life skills keep
    // their rank.
    assert_eq!(player.asc_class, AscClass::Second);
    assert_eq!(player.stage_skill_grant, Some(AscClass::Second));
    for id in &ids {
        let expected = if *id == life { 8 } else { free(id) };
        assert_eq!(rank(&player, id), Some(expected), "{id}");
    }
    assert_eq!(player.fight_pts, 1 + 2 * 5, "free grant spends no fight points");
    assert_eq!((player.gold, player.item_gold), (gold, item_gold));
}

#[test]
fn fourth_ascension_keeps_higher_ranks_and_adds_missing_skills_at_rank_one() {
    // Arrange: 四次飞升丹 runs ClassUpgrade without ResetFightPoint.
    let mut f = fixture();
    let mut player = onboarded(&f, 90, AscClass::Third);
    let ids = stage_skill_ids(&f.world, &player);
    let trained = first_with_profession(&f.world, &ids, "儒家");
    let missing = ids.last().unwrap().clone();
    player.skills.iter_mut().for_each(|entry| {
        entry.level = if entry.skill_id == trained { 7 } else { 0 };
    });
    player.skills.retain(|entry| entry.skill_id != missing);
    player.fight_pts = 3;
    let (gold, item_gold) = (player.gold, player.item_gold);

    // Act
    use_pill(&mut f, &mut player, "四次飞升丹");

    // Assert
    assert_eq!(player.asc_class, AscClass::Fourth);
    assert_eq!(player.stage_skill_grant, Some(AscClass::Fourth));
    for id in &ids {
        let expected = if *id == trained { 7 } else { free(id) };
        assert_eq!(rank(&player, id), Some(expected), "{id}");
    }
    assert_eq!(player.fight_pts, 3 + 5, "only the source +5 fight points");
    assert_eq!((player.gold, player.item_gold), (gold, item_gold));
}

#[test]
fn login_backfill_grants_an_already_ascended_character_once() {
    // Arrange: a 二飞 saved before the rule, with every combat skill reset.
    let f = fixture();
    let mut player = onboarded(&f, 30, AscClass::Second);
    player.stage_skill_grant = None;
    let ids = stage_skill_ids(&f.world, &player);
    let trained = ids[0].clone();
    player.skills.iter_mut().for_each(|entry| {
        entry.level = if entry.skill_id == trained { 4 } else { 0 };
    });
    let trained_rank = 4.max(free(&trained));
    let fight_pts = player.fight_pts;

    // Act
    let changed = crate::starter_pack::skills::backfill_on_login(&mut player, &f.world.data.skills);

    // Assert
    assert!(changed);
    assert_eq!(player.stage_skill_grant, Some(AscClass::Second));
    for id in &ids {
        let expected = if *id == trained { trained_rank } else { free(id) };
        assert_eq!(rank(&player, id), Some(expected), "{id}");
    }
    assert_eq!(player.fight_pts, fight_pts);
}

#[test]
fn login_backfill_is_a_no_op_once_the_stage_is_recorded() {
    // Arrange: backfilled once, then a 洗点 put every skill back to rank 0.
    let f = fixture();
    let mut player = onboarded(&f, 30, AscClass::Second);
    player.stage_skill_grant = None;
    crate::starter_pack::skills::backfill_on_login(&mut player, &f.world.data.skills);
    player.skills.iter_mut().for_each(|entry| entry.level = 0);
    let before = player
        .skills
        .iter()
        .map(|entry| (entry.skill_id.clone(), entry.level))
        .collect::<Vec<_>>();

    // Act
    let changed = crate::starter_pack::skills::backfill_on_login(&mut player, &f.world.data.skills);

    // Assert
    assert!(!changed);
    let after = player
        .skills
        .iter()
        .map(|entry| (entry.skill_id.clone(), entry.level))
        .collect::<Vec<_>>();
    assert_eq!(after, before);
    assert_eq!(player.stage_skill_grant, Some(AscClass::Second));
}

#[test]
fn a_new_character_records_its_white_name_stage_grant() {
    // Arrange
    let f = fixture();

    // Act
    let mut player = onboarded(&f, 1, AscClass::Mortal);

    // Assert: logging in afterwards changes nothing.
    assert_eq!(player.stage_skill_grant, Some(AscClass::Mortal));
    assert!(!crate::starter_pack::skills::backfill_on_login(
        &mut player,
        &f.world.data.skills
    ));
}

/// A character saved before the free gathering rank 5 (2026-12-13).
fn saved_at_free_rank_one(f: &Fixture) -> PlayerState {
    let mut player = onboarded(f, 30, AscClass::Mortal);
    player.life_skill_grant = 0;
    for entry in &mut player.skills {
        entry.level = 1;
    }
    player
}

#[test]
fn gathering_skills_below_rank_five_are_raised_once_and_spent_points_come_back() {
    // Arrange: points bought 挖矿 4 (3), 采集 7 (6) and 制药 3 (2); 19 are left.
    let f = fixture();
    let mut player = saved_at_free_rank_one(&f);
    for entry in &mut player.skills {
        match entry.skill_id.as_str() {
            "生活/挖矿" => (entry.level, entry.exp) = (4, 77),
            "生活/采集" => entry.level = 7,
            "生活/制药" => entry.level = 3,
            _ => {}
        }
    }
    player.live_pts = 19;
    let skills = &f.world.data.skills;

    // Act
    let raised = crate::starter_pack::skills::raise_gathering_skills_on_login(&mut player, skills);
    let refunded = crate::skills::restore_life_point_allowance(&mut player, skills);

    // Assert
    assert!(raised && refunded);
    for id in stage_skill_ids(&f.world, &player) {
        let expected = match id.as_str() {
            "生活/采集" => 7,
            "生活/制药" => 3,
            _ => free(&id),
        };
        assert_eq!(rank(&player, &id), Some(expected), "{id}");
    }
    let mining = player.skills.iter().find(|entry| entry.skill_id == "生活/挖矿");
    assert_eq!(mining.map(|entry| entry.exp), Some(77), "proficiency is kept");
    assert_eq!(player.live_pts, 26, "level 30 minus 采集 6-7 and 制药 2-3");
}

#[test]
fn a_recorded_gathering_raise_is_never_repeated() {
    // Arrange
    let f = fixture();
    let skills = &f.world.data.skills;
    let mut player = saved_at_free_rank_one(&f);
    crate::starter_pack::skills::raise_gathering_skills_on_login(&mut player, skills);
    crate::skills::restore_life_point_allowance(&mut player, skills);
    let before = (player.skills.clone(), player.live_pts);

    // Act
    let raised = crate::starter_pack::skills::raise_gathering_skills_on_login(&mut player, skills);
    let refunded = crate::skills::restore_life_point_allowance(&mut player, skills);

    // Assert
    assert!(!raised && !refunded);
    assert_eq!((player.skills, player.live_pts), before);
}

fn bag_quantity(player: &PlayerState, name: &str) -> u32 {
    player
        .inventory
        .bag
        .iter()
        .flatten()
        .filter(|item| item.name == name)
        .map(|item| u32::from(item.quantity))
        .sum()
}

// 飞升丹 grant no 经验丹 (user decision 2026-11-22): the pack's 3 are the
// only ones. Each pill keeps its other grants.

#[test]
fn first_ascension_pill_grants_the_second_pill_and_no_exp_pills() {
    // Arrange: 特殊道具\一次飞升丹.txt after the 飞升成仙 choice.
    let mut f = fixture();
    let mut player = onboarded(&f, 60, AscClass::Mortal);
    player.task_vars.insert("飞升选择".into(), 1);

    // Act
    use_pill_script(
        &mut f,
        &mut player,
        "一次飞升丹",
        r"task\特殊道具\一次飞升丹.txt",
    );

    // Assert
    assert_eq!(player.asc_class, AscClass::First);
    assert_eq!(bag_quantity(&player, "经验丹"), 0, "source gave 5");
    assert_eq!(bag_quantity(&player, "二次飞升丹"), 1);
    assert_eq!(bag_quantity(&player, "一次飞升丹"), 0, "the pill is used");
}

#[test]
fn second_ascension_pill_grants_the_third_pill_and_no_exp_pills() {
    // Arrange
    let mut f = fixture();
    let mut player = onboarded(&f, 70, AscClass::First);

    // Act
    use_pill(&mut f, &mut player, "二次飞升丹");

    // Assert
    assert_eq!(player.asc_class, AscClass::Second);
    assert_eq!(bag_quantity(&player, "经验丹"), 0, "source gave 32");
    assert_eq!(bag_quantity(&player, "三次飞升丹"), 1);
    assert_eq!(bag_quantity(&player, "飞升礼包"), 0);
}

#[test]
fn third_ascension_pill_grants_the_fourth_pill_and_its_exp_but_no_exp_pills() {
    // Arrange
    let mut f = fixture();
    let mut player = onboarded(&f, 80, AscClass::Second);

    // Act
    use_pill(&mut f, &mut player, "三次飞升丹");

    // Assert: AddExp(96938888) still lands on level 60.
    assert_eq!((player.asc_class, player.level), (AscClass::Third, 60));
    assert_eq!(bag_quantity(&player, "经验丹"), 0, "source gave 81");
    assert_eq!(bag_quantity(&player, "四次飞升丹"), 1);
    assert_eq!(bag_quantity(&player, "三次飞升礼包"), 0);
}

#[test]
fn fourth_ascension_pill_still_grants_its_strengthening_stones() {
    // Arrange
    let mut f = fixture();
    let mut player = onboarded(&f, 90, AscClass::Third);

    // Act
    use_pill(&mut f, &mut player, "四次飞升丹");

    // Assert
    assert_eq!(player.asc_class, AscClass::Fourth);
    assert_eq!(bag_quantity(&player, "强化宝石"), 100);
    assert_eq!(bag_quantity(&player, "经验丹"), 0);
}

const CLASS_CHANGE_SCRIPT: &str = r"task\特殊道具\转职丹.txt";

/// Change `player` to 道家 with a 转职丹 (script choice 3).
fn change_to_taoist(f: &mut Fixture, player: &mut PlayerState) {
    player.task_vars.insert("转职选择".into(), TAOIST_CHOICE);
    use_pill_script(f, player, "转职丹", CLASS_CHANGE_SCRIPT);
}

const TAOIST_CHOICE: i32 = 3;

/// Change the profession of `player` with a 转职丹 through the real script.
/// `world` needs its task IR, objectives and portals.
pub(in crate::session) fn change_class(
    world: &mut World,
    player: &mut PlayerState,
    profession: Profession,
) {
    let choice = match profession {
        Profession::Scholar => 1,
        Profession::Buddhist => 2,
        Profession::Taoist => TAOIST_CHOICE,
        Profession::None => unreachable!("转职 needs a profession"),
    };
    player.task_vars.insert("转职选择".into(), choice);
    let ir = world.data_mut().task_ir.take().expect("task IR");
    let data = &world.data;
    run_item_script(
        world,
        &ir,
        &data.task_objectives,
        &data.source_portals,
        player,
        "转职丹",
        CLASS_CHANGE_SCRIPT,
    );
    assert_eq!(player.profession, profession);
    world.data_mut().task_ir = Some(ir);
}

#[test]
fn class_change_learns_every_new_profession_skill_at_rank_one_for_free() {
    // Arrange: a 二飞 儒家 at 50 with a trained combat and a trained life skill.
    let mut f = fixture();
    let mut player = onboarded(&f, 50, AscClass::Second);
    let old_ids = stage_skill_ids(&f.world, &player);
    let combat = first_with_profession(&f.world, &old_ids, "儒家");
    let life = first_with_profession(&f.world, &old_ids, "生活");
    for entry in &mut player.skills {
        if entry.skill_id == combat {
            entry.level = 6;
        } else if entry.skill_id == life {
            entry.level = 8;
        }
    }
    player.fight_pts = 0;

    // Act
    change_to_taoist(&mut f, &mut player);

    // Assert: all 道家 and 生活 skills, nothing else, and no point spent.
    assert_eq!(player.profession, Profession::Taoist);
    let mut held = player
        .skills
        .iter()
        .map(|entry| entry.skill_id.clone())
        .collect::<Vec<_>>();
    held.sort();
    let ids = stage_skill_ids(&f.world, &player);
    assert_eq!(held, ids);
    for id in &ids {
        let expected = if *id == life { 8 } else { free(id) };
        assert_eq!(rank(&player, id), Some(expected), "{id}");
    }
    assert_eq!(player.fight_pts, 50 + 2 * 5);
}

/// A 道家 as 转职 left it before 2026-12-17: only the 生活 skills, the fight
/// points reset to level + 5 × class.
fn changed_before_the_grant(f: &mut Fixture) -> PlayerState {
    let mut player = onboarded(f, 50, AscClass::Second);
    change_to_taoist(f, &mut player);
    player.skills.retain(|entry| entry.skill_id.starts_with("生活"));
    player.class_change_skills_checked = false;
    player
}

#[test]
fn login_repairs_an_earlier_class_change_and_returns_the_points_spent_on_rank_one() {
    // Arrange: the player bought one skill to rank 1 and one to rank 4, then
    // gained two levels.
    let mut f = fixture();
    let mut player = changed_before_the_grant(&mut f);
    let ids = stage_skill_ids(&f.world, &player);
    let own = ids
        .iter()
        .filter(|id| f.world.data.skills.by_id[id.as_str()].profession == "道家")
        .cloned()
        .collect::<Vec<_>>();
    for (id, level) in [(&own[0], 1), (&own[1], 4)] {
        let template = f.world.data.skills.by_id[id.as_str()].clone();
        crate::skills::learn_skill(&mut player, &template).expect("learn");
        player.skills.last_mut().unwrap().level = level;
        player.fight_pts -= i32::from(level);
    }
    player.level += 2;
    player.fight_pts += 2;

    // Act
    let skills = &f.world.data.skills;
    let repaired = crate::starter_pack::skills::repair_class_change_on_login(&mut player, skills);
    let again = crate::starter_pack::skills::repair_class_change_on_login(&mut player, skills);

    // Assert: rank 4 cost three points, the two first ranks are free.
    assert!(repaired);
    assert!(!again, "a second login changes nothing");
    for id in &ids {
        let expected = if *id == own[1] { 4 } else { free(id) };
        assert_eq!(rank(&player, id), Some(expected), "{id}");
    }
    assert_eq!(player.fight_pts, 52 + 2 * 5 - 3);
}

#[test]
fn login_repair_raises_skills_the_transmission_elder_taught_at_rank_zero() {
    // Arrange: every skill was learned again, and five raised to rank 3.
    let mut f = fixture();
    let mut player = changed_before_the_grant(&mut f);
    let skills = &f.world.data.skills;
    let mut own = stage_skill_ids(&f.world, &player);
    own.retain(|id| skills.by_id[id.as_str()].profession == "道家");
    for (index, id) in own.iter().enumerate() {
        crate::skills::learn_skill(&mut player, &skills.by_id[id.as_str()]).expect("learn");
        player.skills.last_mut().unwrap().level = if index < 5 { 3 } else { 0 };
    }
    player.fight_pts -= 5 * 3;

    // Act
    let repaired = crate::starter_pack::skills::repair_class_change_on_login(&mut player, skills);

    // Assert
    assert!(repaired);
    for (index, id) in own.iter().enumerate() {
        assert_eq!(rank(&player, id), Some(if index < 5 { 3 } else { 1 }), "{id}");
    }
    assert_eq!(player.fight_pts, 50 + 2 * 5 - 5 * 2);
}

#[test]
fn login_repair_leaves_a_character_with_every_skill_alone() {
    // Arrange: a 五飞 keeps fewer points than a whole reset would give.
    let f = fixture();
    let mut player = onboarded(&f, 120, AscClass::Fifth);
    player.fight_pts = 7;
    player.class_change_skills_checked = false;

    // Act
    let repaired =
        crate::starter_pack::skills::repair_class_change_on_login(&mut player, &f.world.data.skills);

    // Assert
    assert!(!repaired);
    assert_eq!(player.fight_pts, 7);
}
