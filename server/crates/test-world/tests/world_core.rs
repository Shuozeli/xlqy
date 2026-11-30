use std::collections::BTreeSet;
use xlqy3_test_world::{
    parse, BagRangeSeed, EquipmentSlotSeed, ItemReference, ProfessionSeed, SkillReference,
    StaticReferenceCatalogue,
};

const GUILD_WORLD: &str = include_str!("fixtures/guild-four-authorities.world.json");
const TASK_WORLD: &str = include_str!("fixtures/task-hud-active.world.json");
const DIALOGUE_WORLD: &str = include_str!("fixtures/dialogue-item-input.world.json");
const MAIN_STORY_WASH_HEART_WORLD: &str = include_str!("fixtures/main-story-wash-heart.world.json");
const MAIN_STORY_WASH_HEART_AFTER_EAST_SHI_WORLD: &str =
    include_str!("fixtures/main-story-wash-heart-after-east-shi.world.json");
const MAIN_STORY_WASH_HEART_AFTER_LOST_PACKAGE_WORLD: &str =
    include_str!("fixtures/main-story-wash-heart-after-lost-package.world.json");
const MAIN_STORY_WASH_HEART_GOAT_WOOL_WORLD: &str =
    include_str!("fixtures/main-story-wash-heart-goat-wool.world.json");
const MAIN_STORY_WASH_HEART_MANTIS_EGGS_WORLD: &str =
    include_str!("fixtures/main-story-wash-heart-mantis-eggs.world.json");
const MAIN_STORY_WASH_HEART_FLOWER_BUTTERFLIES_WORLD: &str =
    include_str!("fixtures/main-story-wash-heart-flower-butterflies.world.json");
const MAIN_STORY_WASH_HEART_BEAST_KING_WORLD: &str =
    include_str!("fixtures/main-story-wash-heart-beast-king.world.json");
const MAIN_STORY_WASH_HEART_READY_FOR_LIU_WORLD: &str =
    include_str!("fixtures/main-story-wash-heart-ready-for-liu.world.json");
const MAIN_STORY_LIU_COURTYARD_WORLD: &str =
    include_str!("fixtures/main-story-liu-courtyard.world.json");
const MAIN_STORY_LIU_COURTYARD_CANDLE_WORLD: &str =
    include_str!("fixtures/main-story-liu-courtyard-candle.world.json");
const MAIN_STORY_LINGYIN_MONK_WORLD: &str =
    include_str!("fixtures/main-story-lingyin-monk.world.json");

fn catalogue() -> StaticReferenceCatalogue {
    StaticReferenceCatalogue {
        maps: BTreeSet::from(["杭州城".to_string()]),
        items: [
            (
                "金鳞刀".to_string(),
                ItemReference::equipment(EquipmentSlotSeed::Weapon),
            ),
            (
                "奇门遁甲符".to_string(),
                ItemReference {
                    allowed_equipment_slots: BTreeSet::new(),
                    max_stack: 1,
                },
            ),
        ]
        .into_iter()
        .collect(),
        skills: [(
            "释家/武道/001".to_string(),
            SkillReference {
                profession: Some(ProfessionSeed::Buddhist),
                max_level: 30,
            },
        )]
        .into_iter()
        .collect(),
        ..Default::default()
    }
}

#[test]
fn four_account_guild_world_resolves_and_redacts_credentials() {
    let world = parse(GUILD_WORLD).expect("fixture parses");
    let report = world.resolve(&catalogue()).expect("fixture resolves");

    assert_eq!(report.id, "guild/four-authorities");
    assert_eq!(report.accounts.len(), 4);
    assert_eq!(report.character_count, 4);
    assert_eq!(report.guild_count, 1);
    assert_eq!(report.guild_member_count, 3);
    assert_eq!(report.accounts[0].characters[0].id, "master");
    assert_eq!(report.guilds[0].members[1].character, "officer");
    assert_eq!(report.accounts[0].credential, "<test-default>");
    assert_eq!(report.accounts[3].credential, "<environment>");

    let json = serde_json::to_string(&report).expect("report serializes");
    assert!(!json.contains("XLQY_E2E_PASSWORD"));
    assert!(!json.contains("password"));
}

#[test]
fn strict_parser_rejects_unknown_nested_fields() {
    let source = GUILD_WORLD.replacen(
        "\"level\": 90,",
        "\"level\": 90, \"secret_shortcut\": true,",
        1,
    );
    let error = parse(&source).expect_err("unknown field must fail closed");

    assert!(error.message.contains("unknown field `secret_shortcut`"));
    assert!(error.line > 0);
    assert!(error.column > 0);
}

#[test]
fn validation_aggregates_identity_catalogue_and_layout_failures() {
    let mut world = parse(GUILD_WORLD).expect("fixture parses");
    world.accounts[1].id = world.accounts[0].id.clone();
    world.accounts[1].characters[0].id = "master".to_string();
    world.accounts[1].characters[0].name = "测试掌门".to_string();
    world.accounts[0].characters[0].location.x = 9999;
    let duplicate_equipment = world.accounts[0].characters[0].equipment[0].clone();
    world.accounts[0].characters[0]
        .equipment
        .push(duplicate_equipment);
    world.accounts[0].characters[0]
        .bag
        .push(xlqy3_test_world::BagItemSeed {
            slot: 200,
            item: "不存在物品".to_string(),
            wear: None,
            quantity: 0,
            enchant: 0,
            bound: false,
            quality: 0,
            item_class: 0,
            appearance_flags: 0,
            identified: true,
            wu_xing: 0,
            gem_count: 0,
        });
    world.accounts[0].characters[0]
        .quick_skills
        .push(xlqy3_test_world::QuickSkillSeed {
            slot: 1,
            skill: "未学习技能".to_string(),
        });
    let mut catalogue = catalogue();
    catalogue
        .blocked_positions
        .insert(("杭州城".to_string(), 9999, 7777));

    let errors = world
        .resolve(&catalogue)
        .expect_err("world must be invalid");
    let codes: BTreeSet<_> = errors.issues().iter().map(|issue| issue.code).collect();

    for expected in [
        "account.id.duplicate",
        "character.id.duplicate",
        "character.name.duplicate",
        "character.location.blocked",
        "character.equipment.slot.duplicate",
        "character.bag.slot.range",
        "character.item.unknown",
        "character.item.quantity.zero",
        "character.quick_skill.unlearned",
    ] {
        assert!(
            codes.contains(expected),
            "missing validation code {expected}"
        );
    }
    assert!(errors.issues().len() >= 9);
}

#[test]
fn account_ids_the_source_login_would_refuse_are_rejected() {
    // Arrange
    let mut world = parse(GUILD_WORLD).expect("fixture parses");
    world.accounts[0].id = "a".repeat(xlqy3_test_world::SOURCE_ACCOUNT_MAX_BYTES + 1);
    world.accounts[1].id = "Upper-Case".to_string();
    world.accounts[2].id = "a".repeat(xlqy3_test_world::SOURCE_ACCOUNT_MAX_BYTES);

    // Act
    let errors = world
        .resolve(&catalogue())
        .expect_err("world must be invalid");

    // Assert
    let invalid_paths: BTreeSet<_> = errors
        .issues()
        .iter()
        .filter(|issue| issue.code == "account.id.source_invalid")
        .map(|issue| issue.path.as_str())
        .collect();
    assert_eq!(
        invalid_paths,
        BTreeSet::from(["accounts[0].id", "accounts[1].id"])
    );
}

#[test]
fn every_fixture_account_id_passes_the_source_login_rule() {
    // Arrange
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let paths: Vec<_> = std::fs::read_dir(&fixtures)
        .expect("fixture directory")
        .map(|entry| entry.expect("fixture entry").path())
        .filter(|path| path.to_string_lossy().ends_with(".world.json"))
        .collect();

    // Act
    let refused: Vec<_> = paths
        .iter()
        .flat_map(|path| {
            let world = parse(&std::fs::read_to_string(path).expect("read fixture"))
                .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            world
                .accounts
                .into_iter()
                .filter_map(|account| {
                    xlqy3_test_world::source_account_id_problem(&account.id)
                        .map(|problem| format!("{}: {:?}: {problem}", path.display(), account.id))
                })
                .collect::<Vec<_>>()
        })
        .collect();

    // Assert
    assert!(!paths.is_empty());
    assert!(refused.is_empty(), "{refused:#?}");
}

#[test]
fn guild_requires_one_master_unique_membership_and_source_capacity() {
    let mut world = parse(GUILD_WORLD).expect("fixture parses");
    world.guilds[0].members[0].authority = xlqy3_test_world::GuildAuthoritySeed::Deputy;
    world.guilds.push(world.guilds[0].clone());
    world.guilds[1].id = "second-guild".to_string();
    world.guilds[1].name = "第二帮派".to_string();
    for index in 0..8 {
        let mut member = world.guilds[0].members[2].clone();
        member.character = format!("missing-{index}");
        world.guilds[0].members.push(member);
    }

    let errors = world
        .resolve(&catalogue())
        .expect_err("guild must be invalid");
    let codes: BTreeSet<_> = errors.issues().iter().map(|issue| issue.code).collect();
    assert!(codes.contains("guild.master.count"));
    assert!(codes.contains("guild.member.multiple_guilds"));
    assert!(codes.contains("guild.members.capacity"));
    assert!(codes.contains("guild.member.character.unknown"));
}

#[test]
fn literal_password_shape_is_not_part_of_the_schema() {
    let source = GUILD_WORLD.replacen(
        "{ \"kind\": \"test-default\" }",
        "{ \"kind\": \"literal\", \"value\": \"do-not-store-me\" }",
        1,
    );
    let error = parse(&source).expect_err("literal credentials must not parse");
    assert!(error.message.contains("unknown variant `literal`"));
}

#[test]
fn wash_heart_checkpoint_starts_after_real_xianzhen_completion() {
    let world = parse(MAIN_STORY_WASH_HEART_WORLD).expect("wash-heart fixture parses");
    assert_eq!(world.id, "tasks/main-story-wash-heart");
    assert_eq!(world.accounts.len(), 2);
    for account in &world.accounts {
        let character = &account.characters[0];
        assert!(character
            .tasks
            .completed
            .iter()
            .any(|task| task == "弦真之虑"));
        assert_eq!(character.tasks.variables.get("弦真之虑"), Some(&3));
        assert_eq!(character.tasks.active.len(), 1);
        assert_eq!(character.tasks.active[0].id, "洗心先贤");
        assert_eq!(character.tasks.variables.get("洗心先贤"), Some(&2));
        assert_eq!(character.tasks.active[0].step, 1);
        assert!(character
            .tasks
            .completed
            .iter()
            .all(|task| !task.starts_with("【启缘篇】")));
    }
}

#[test]
fn wash_heart_after_east_shi_checkpoint_preserves_real_reward_state() {
    let world = parse(MAIN_STORY_WASH_HEART_AFTER_EAST_SHI_WORLD)
        .expect("post-East-Shi wash-heart fixture parses");
    assert_eq!(world.id, "tasks/main-story-wash-heart-after-east-shi");
    assert_eq!(world.accounts.len(), 2);

    let primary = &world.accounts[0].characters[0];
    assert_eq!(primary.experience, 6_500);
    assert_eq!(primary.numen, 0);
    assert_eq!(primary.fame, 1);
    assert_eq!(primary.currencies.gold, Some(110));
    assert!(primary
        .tasks
        .completed
        .iter()
        .any(|task| task == "【启缘篇】东施借镜"));
    assert_eq!(primary.tasks.variables.get("东施借镜"), Some(&3));
    assert_eq!(primary.tasks.variables.get("【启缘篇】东施借镜"), Some(&2));
    assert_eq!(primary.tasks.active.len(), 1);
    assert_eq!(primary.tasks.active[0].id, "洗心先贤");
    assert_eq!(primary.tasks.active[0].step, 1);

    let partner = &world.accounts[1].characters[0];
    assert!(!partner
        .tasks
        .completed
        .iter()
        .any(|task| task == "【启缘篇】东施借镜"));
}

#[test]
fn wash_heart_after_lost_package_checkpoint_preserves_real_reward_state() {
    let world = parse(MAIN_STORY_WASH_HEART_AFTER_LOST_PACKAGE_WORLD)
        .expect("post-lost-package wash-heart fixture parses");
    assert_eq!(world.id, "tasks/main-story-wash-heart-after-lost-package");
    assert_eq!(world.accounts.len(), 2);

    let primary = &world.accounts[0].characters[0];
    assert_eq!(primary.level, 12);
    assert_eq!(primary.experience, 20_554);
    assert_eq!(primary.numen, 2);
    assert_eq!(primary.fame, 2);
    assert_eq!(primary.currencies.gold, Some(140));
    assert_eq!(primary.location.x, 15_392);
    assert_eq!(primary.location.y, 11_408);
    assert!(primary
        .tasks
        .completed
        .iter()
        .any(|task| task == "【启缘篇】失而复得"));
    assert_eq!(primary.tasks.variables.get("【启缘篇】失而复得"), Some(&1));
    assert!(!primary.tasks.variables.contains_key("失而复得"));
    assert_eq!(primary.tasks.active.len(), 1);
    assert_eq!(primary.tasks.active[0].id, "洗心先贤");
    assert_eq!(primary.tasks.active[0].step, 1);
    assert!(primary
        .bag
        .iter()
        .any(|item| item.slot == 1 && item.item == "苍松" && item.quantity == 1));
    assert!(primary
        .bag
        .iter()
        .any(|item| item.slot == 3 && item.item == "止血散" && item.quantity == 8));

    let partner = &world.accounts[1].characters[0];
    assert_eq!(partner.experience, 2);
    assert_eq!(partner.location.x, 436);
    assert_eq!(partner.location.y, 18_870);
}

#[test]
fn wash_heart_goat_wool_checkpoint_preserves_real_reward_and_mount_state() {
    let world =
        parse(MAIN_STORY_WASH_HEART_GOAT_WOOL_WORLD).expect("goat-wool wash-heart fixture parses");
    assert_eq!(world.id, "tasks/main-story-wash-heart-goat-wool");
    let primary = &world.accounts[0].characters[0];
    assert_eq!(primary.level, 15);
    assert_eq!(primary.experience, 40_554);
    assert_eq!(primary.fame, 4);
    assert_eq!(primary.currencies.gold, Some(210));
    assert_eq!((primary.location.x, primary.location.y), (18_144, 14_160));
    assert!(primary
        .equipment
        .iter()
        .any(|item| { item.slot == EquipmentSlotSeed::Mount && item.item == "苍松" }));
    assert!(primary
        .tasks
        .completed
        .iter()
        .any(|task| task == "【启缘篇】情定终生"));
    assert!(primary
        .tasks
        .completed
        .iter()
        .any(|task| task == "【启缘篇】手足情深"));
    assert!(primary
        .tasks
        .active
        .iter()
        .any(|task| { task.id == "【启缘篇】搜集羊毛" && task.step == 0 }));
    assert!(primary
        .bag
        .iter()
        .any(|item| { item.slot == 4 && item.item == "清酒" && item.quantity == 3 }));
    let partner = &world.accounts[1].characters[0];
    assert_eq!((partner.location.x, partner.location.y), (18_144, 14_160));
}

#[test]
fn wash_heart_mantis_eggs_checkpoint_preserves_captured_combat_state() {
    let world = parse(MAIN_STORY_WASH_HEART_MANTIS_EGGS_WORLD)
        .expect("mantis-eggs wash-heart fixture parses");
    assert_eq!(world.id, "tasks/main-story-wash-heart-mantis-eggs");
    let primary = &world.accounts[0].characters[0];
    assert_eq!((primary.level, primary.experience), (16, 52_899));
    assert_eq!((primary.numen, primary.fame), (12, 5));
    assert_eq!(primary.currencies.gold, Some(270));
    assert_eq!((primary.location.x, primary.location.y), (10_592, 16_784));
    assert!(primary
        .tasks
        .completed
        .iter()
        .any(|task| task == "【启缘篇】搜集羊毛"));
    assert!(primary
        .tasks
        .active
        .iter()
        .any(|task| { task.id == "【启缘篇】救死扶伤" && task.step == 0 }));
    assert!(primary
        .bag
        .iter()
        .any(|item| { item.slot == 6 && item.item == "蝴蝶粉末" && item.quantity == 5 }));
    let partner = &world.accounts[1].characters[0];
    assert_eq!(partner.experience, 17);
    assert_eq!((partner.location.x, partner.location.y), (10_592, 16_784));
}

#[test]
fn wash_heart_flower_butterflies_checkpoint_preserves_captured_reward_state() {
    let world = parse(MAIN_STORY_WASH_HEART_FLOWER_BUTTERFLIES_WORLD)
        .expect("flower-butterflies wash-heart fixture parses");
    assert_eq!(world.id, "tasks/main-story-wash-heart-flower-butterflies");
    let primary = &world.accounts[0].characters[0];
    assert_eq!((primary.level, primary.experience), (17, 73_991));
    assert_eq!((primary.numen, primary.fame), (16, 6));
    assert_eq!(primary.currencies.gold, Some(345));
    assert!(primary
        .tasks
        .completed
        .iter()
        .any(|task| task == "【启缘篇】救死扶伤"));
    assert!(primary
        .tasks
        .active
        .iter()
        .any(|task| { task.id == "【启缘篇】消灭害虫" && task.step == 1 }));
    let pest_task = primary
        .tasks
        .active
        .iter()
        .find(|task| task.id == "【启缘篇】消灭害虫")
        .expect("active pest task");
    assert!(pest_task.kill_objectives.iter().any(|objective| {
        objective.target == "花蝴蝶" && objective.required == 20 && objective.initial == 0
    }));
    assert!(primary
        .bag
        .iter()
        .any(|item| { item.slot == 6 && item.item == "花雕戒指" && item.quantity == 1 }));
    let partner = &world.accounts[1].characters[0];
    assert_eq!(partner.experience, 21);
    assert_eq!((partner.location.x, partner.location.y), (7_840, 16_432));
}

#[test]
fn wash_heart_beast_king_checkpoint_preserves_fixed_enemy_objective_state() {
    let world = parse(MAIN_STORY_WASH_HEART_BEAST_KING_WORLD)
        .expect("beast-king wash-heart fixture parses");
    assert_eq!(world.id, "tasks/main-story-wash-heart-beast-king");
    let primary = &world.accounts[0].characters[0];
    assert_eq!((primary.level, primary.experience), (18, 84_451));
    assert_eq!((primary.numen, primary.fame), (36, 7));
    assert_eq!(primary.currencies.gold, Some(390));
    assert!(primary
        .tasks
        .completed
        .iter()
        .any(|task| task == "【启缘篇】消灭害虫"));
    assert!(primary
        .tasks
        .active
        .iter()
        .any(|task| { task.id == "【启缘篇】清除隐患" && task.step == 0 }));
    assert!(primary
        .bag
        .iter()
        .any(|item| { item.slot == 7 && item.item == "碧玉笄" && item.quantity == 1 }));
    let partner = &world.accounts[1].characters[0];
    assert_eq!(partner.experience, 41);
    assert_eq!((partner.location.x, partner.location.y), (2_400, 10_448));
}

#[test]
fn wash_heart_ready_for_liu_checkpoint_preserves_all_twelve_good_deeds() {
    let world = parse(MAIN_STORY_WASH_HEART_READY_FOR_LIU_WORLD)
        .expect("ready-for-liu wash-heart fixture parses");
    assert_eq!(world.id, "tasks/main-story-wash-heart-ready-for-liu");
    let primary = &world.accounts[0].characters[0];
    assert_eq!((primary.level, primary.experience), (20, 142_092));
    assert_eq!((primary.numen, primary.fame), (42, 11));
    assert_eq!(primary.currencies.gold, Some(550));
    for task_id in [
        "【启缘篇】清除隐患",
        "【启缘篇】红蚂蚁粉",
        "【启缘篇】行侠仗义",
        "【启缘篇】送桂花糕",
    ] {
        assert!(primary.tasks.completed.iter().any(|task| task == task_id));
    }
    assert!(primary
        .tasks
        .active
        .iter()
        .any(|task| task.id == "洗心先贤" && task.step == 1));
    assert!(primary
        .bag
        .iter()
        .any(|item| item.slot == 10 && item.item == "馒头" && item.quantity == 1));
    let partner = &world.accounts[1].characters[0];
    assert_eq!(partner.experience, 47);
    assert_eq!((partner.location.x, partner.location.y), (10_080, 15_632));
}

#[test]
fn liu_courtyard_checkpoint_comes_from_the_reconnected_wash_heart_terminal_frame() {
    let world =
        parse(MAIN_STORY_LIU_COURTYARD_WORLD).expect("liu-courtyard checkpoint fixture parses");
    assert_eq!(world.id, "tasks/main-story-liu-courtyard");
    let primary = &world.accounts[0].characters[0];
    assert_eq!((primary.level, primary.experience), (20, 142_092));
    assert!(primary
        .tasks
        .completed
        .iter()
        .any(|task| task == "洗心先贤"));
    assert!(primary
        .tasks
        .active
        .iter()
        .any(|task| task.id == "柳家大院" && task.step == 0));
    assert_eq!(primary.tasks.variables["洗心先贤"], 3);
    assert_eq!(primary.tasks.variables["柳家大院"], 1);
    assert!(primary
        .bag
        .iter()
        .any(|item| item.slot == 4 && item.item == "清酒" && item.quantity == 10));
    let partner = &world.accounts[1].characters[0];
    assert_eq!(partner.experience, 47);
    assert_eq!((partner.location.x, partner.location.y), (15_712, 5_808));
}

#[test]
fn liu_courtyard_candle_checkpoint_comes_from_the_real_post_reward_frame() {
    let world = parse(MAIN_STORY_LIU_COURTYARD_CANDLE_WORLD)
        .expect("liu-courtyard candle checkpoint fixture parses");
    assert_eq!(world.id, "tasks/main-story-liu-courtyard-candle");
    let primary = &world.accounts[0].characters[0];
    assert_eq!((primary.location.x, primary.location.y), (10_528, 8_567));
    assert_eq!(primary.tasks.variables["柳家大院"], 3);
    let active = primary
        .tasks
        .active
        .iter()
        .find(|task| task.id == "柳家大院" && task.step == 1)
        .expect("柳家大院 kill step remains active");
    assert_eq!(active.kill_objectives.len(), 1);
    let objective = &active.kill_objectives[0];
    assert_eq!(objective.id, "柳家大院/鬼魂");
    assert_eq!(objective.target, "鬼魂");
    assert_eq!((objective.initial, objective.required), (0, 1));
    assert!(primary
        .bag
        .iter()
        .any(|item| item.slot == 4 && item.item == "清酒" && item.quantity == 8));
    assert!(primary
        .bag
        .iter()
        .any(|item| item.slot == 11 && item.item == "凤烛" && item.quantity == 1));
    let partner = &world.accounts[1].characters[0];
    assert_eq!(partner.experience, 47);
    assert_eq!((partner.location.x, partner.location.y), (15_712, 5_808));
}

#[test]
fn lingyin_monk_checkpoint_preserves_the_painted_boat_terminal_state() {
    let world =
        parse(MAIN_STORY_LINGYIN_MONK_WORLD).expect("lingyin-monk checkpoint fixture parses");
    assert_eq!(world.id, "tasks/main-story-lingyin-monk");
    let primary = &world.accounts[0].characters[0];
    assert_eq!(
        (
            primary.location.map.as_str(),
            primary.location.x,
            primary.location.y
        ),
        ("桃花岛", 13_486, 14_551)
    );
    assert_eq!((primary.level, primary.experience), (20, 142_593));
    assert_eq!(primary.currencies.gold, Some(400));
    // The original reward script stores raw variable 4 while publishing the
    // completed task-log step as 3. 柳如烟 gates the next story on raw 4.
    assert_eq!(primary.tasks.variables["杭州画舫"], 4);
    assert!(primary
        .tasks
        .completed
        .iter()
        .any(|task| task == "杭州画舫"));
    assert!(primary.tasks.active.is_empty());
    assert!(!primary.bag.iter().any(|item| {
        item.item == "柳府腰牌" || item.item == "年画" || item.item == "凤烛"
    }));
    let partner = &world.accounts[1].characters[0];
    assert_eq!(partner.location.map, "桃花岛");
    assert_eq!((partner.location.x, partner.location.y), (13_430, 14_530));
}

#[test]
fn active_task_fixture_is_strict_and_declarative() {
    let world = parse(TASK_WORLD).expect("task fixture parses");
    let report = world.resolve(&catalogue()).expect("task fixture resolves");
    let task = &world.accounts[0].characters[0].tasks.active[0];

    assert_eq!(report.id, "tasks/hud-active");
    assert_eq!(task.id, "【启缘篇】消灭害虫");
    assert_eq!(task.step, 0);
    assert_eq!(
        world.accounts[0].characters[0]
            .tasks
            .variables
            .get("消灭害虫"),
        Some(&1)
    );
}

#[test]
fn dialogue_item_input_fixture_declares_the_real_source_item() {
    let world = parse(DIALOGUE_WORLD).expect("dialogue fixture parses");
    let report = world
        .resolve(&catalogue())
        .expect("dialogue fixture resolves");
    let character = &world.accounts[0].characters[0];

    assert_eq!(report.id, "dialogue/item-input");
    assert_eq!(character.id, "dialogue-player");
    assert_eq!(character.bag[0].item, "奇门遁甲符");
    assert_eq!(character.bag[0].quantity, 1);
}

#[test]
fn compact_bag_ranges_validate_capacity_and_overlap_without_expanding_json() {
    let mut world = parse(GUILD_WORLD).expect("fixture parses");
    let character = &mut world.accounts[0].characters[0];
    character.bag.clear();
    character.bag_ranges.push(BagRangeSeed {
        first_slot: 0,
        last_slot: 199,
        wear: None,
        item: "金鳞刀".into(),
        quantity: 1,
        enchant: 0,
        bound: false,
        quality: 0,
        item_class: 0,
        appearance_flags: 0,
        identified: true,
        wu_xing: 0,
        gem_count: 0,
    });
    world
        .resolve(&catalogue())
        .expect("full declarative bag range is valid");

    world.accounts[0].characters[0]
        .bag
        .push(xlqy3_test_world::BagItemSeed {
            slot: 199,
            item: "金鳞刀".into(),
            wear: None,
            quantity: 1,
            enchant: 0,
            bound: false,
            quality: 0,
            item_class: 0,
            appearance_flags: 0,
            identified: true,
            wu_xing: 0,
            gem_count: 0,
        });
    let errors = world
        .resolve(&catalogue())
        .expect_err("explicit and ranged slots must not overlap");
    assert!(errors
        .issues()
        .iter()
        .any(|issue| issue.code == "character.bag.slot.duplicate"));
}
