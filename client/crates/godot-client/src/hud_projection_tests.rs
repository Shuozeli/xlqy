use super::*;
use xlqy_core::{ItemInstance, StatusEffect, TeamMember};

fn world() -> ui::WorldSnapshot {
    let mut world = ui::WorldSnapshot::default();
    world.char.name = "我".into();
    world.char.level = 10;
    world
}

fn section(world: &ui::WorldSnapshot, state: &mut HudState, now_ms: u64) -> Option<Value> {
    state.due(
        world,
        &ui::UiModel::default(),
        &xlqy_core::ControlClock::default(),
        now_ms,
        now_ms as f64 / 1_000.0,
    )
}

fn say(channel: u8, from: &str, text: &str) -> ui::ChatLine {
    ui::ChatLine {
        channel,
        from: from.into(),
        text: text.into(),
        ..Default::default()
    }
}

#[test]
fn experience_counts_inside_the_current_level() {
    // Arrange: level 10 runs from 9^4 to 10^4.
    let mut world = world();
    world.char.exp = 6_561 + 100;
    // Act
    let hud = section(&world, &mut HudState::default(), 0).unwrap();
    // Assert
    assert_eq!(hud["exp"], json!([100, 10_000 - 6_561]));
}

#[test]
fn every_effect_counts_down_between_server_updates() {
    // Arrange: ten effects, more than the old limit of eight.
    let mut world = world();
    world.status_effects = (0..10)
        .map(|index| StatusEffect {
            effect_id: format!("effect-{index}"),
            remaining_seconds: 30,
            hint: vec!["第一行".into(), "第二行".into()],
            ..Default::default()
        })
        .collect();
    let mut state = HudState::default();
    section(&world, &mut state, 0);
    // Act
    let hud = section(&world, &mut state, 3_000).unwrap();
    // Assert
    let buffs = hud["buffs"].as_array().unwrap();
    assert_eq!(buffs.len(), 10);
    assert_eq!(buffs[9]["secs"], 27);
    assert_eq!(buffs[0]["hint"], json!(["第一行", "第二行"]));
}

#[test]
fn the_team_list_leaves_out_the_local_character() {
    // Arrange
    let mut world = world();
    world.team.leader = "队长".into();
    world.team.members = vec![
        TeamMember { name: "我".into(), hp: [5, 10], ..Default::default() },
        TeamMember {
            name: "队长".into(),
            hp: [25, 100],
            online_client: xlqy_core::OnlineClient::Desktop,
            ..Default::default()
        },
        TeamMember { name: "下线的".into(), hp: [80, 100], ..Default::default() },
    ];
    // Act
    let hud = section(&world, &mut HudState::default(), 0).unwrap();
    // Assert
    assert_eq!(
        hud["team"],
        json!([
            { "name": "队长", "leader": true, "prof": "释", "offline": false, "hpPct": 25.0 },
            { "name": "下线的", "leader": false, "prof": "离线", "offline": true, "hpPct": 0.0 },
        ])
    );
}

#[test]
fn the_carried_pet_shows_level_experience_and_loyalty() {
    // Arrange
    let mut world = world();
    world.equip = vec![ItemInstance {
        i: PET_SLOT,
        name: "雪刃虎".into(),
        pet_level: 10,
        pet_exp: 40,
        pet_life: 70,
        pet_faith: 85,
        item_class: 1,
        ..Default::default()
    }];
    // Act
    let hud = section(&world, &mut HudState::default(), 0).unwrap();
    // Assert
    assert_eq!(hud["pet"]["name"], "雪刃虎");
    assert_eq!(hud["pet"]["exp"], json!([40, 2_000]));
    assert_eq!(hud["pet"]["life"][0], 70);
    assert_eq!(hud["pet"]["faith"], 85);
}

#[test]
fn chat_system_and_gm_lines_have_their_own_places() {
    // Arrange: one chat line, then more system lines than fit.
    let mut world = world();
    let mut lines = vec![say(0, "甲", "你好"), say(7, "", "维护")];
    lines.extend((0..9).map(|index| say(6, "", &format!("你得到了{index}经验"))));
    world.chat_log = std::sync::Arc::new(lines);
    // Act
    let hud = section(&world, &mut HudState::default(), 0).unwrap();
    // Assert
    assert_eq!(hud["log"]["chat"][0]["text"], "【公】甲：你好");
    assert_eq!(hud["log"]["gm"][0]["text"], "【GM】维护");
    let system = hud["log"]["system"].as_array().unwrap();
    assert_eq!(system.len(), SYSTEM_LINES);
    assert_eq!(system[SYSTEM_LINES - 1]["text"], "【系】你得到了8经验");
}

#[test]
fn log_lines_carry_their_number_so_a_window_shows_only_news() {
    // Arrange: a line hidden by its channel is still the newest.
    let mut world = world();
    let log = std::sync::Arc::make_mut(&mut world.chat_log);
    for line in [say(6, "", "旧"), say(6, "", "新"), say(0, "甲", "你好")] {
        xlqy_core::chat_route::push_capped_line(log, line);
    }
    // Act
    let hud = section(&world, &mut HudState::default(), 0).unwrap();
    // Assert
    assert_eq!(hud["log"]["system"][1]["n"], 2);
    assert_eq!(hud["log"]["n"], 3);
}

#[test]
fn the_section_rebuilds_five_times_a_second() {
    // Arrange
    let (world, mut state) = (world(), HudState::default());
    // Act
    let due: Vec<bool> = [0, 100, 200, 350, 400]
        .map(|now| section(&world, &mut state, now).is_some())
        .to_vec();
    // Assert
    assert_eq!(due, [true, false, true, false, true]);
}

#[test]
fn the_chat_page_leaves_out_the_system_lines_the_options_hide() {
    // Arrange
    let mut world = world();
    let receipt = ui::ChatLine {
        item_receipt: true,
        ..say(6, "", "你得到了馒头")
    };
    world.chat_log = vec![receipt, say(6, "", "装备已经锁定")].into();
    let mut model = ui::UiModel::default();
    model.system_options[ui::SystemOption::ItemAcquisitionTip.index()] = false;
    // Act
    let chat = crate::chat_page::ChatPage::default().project(&world, &model);
    // Assert
    let lines = chat["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["text"], "装备已经锁定");
}

#[test]
fn the_hero_card_learns_that_its_owner_leads() {
    // Arrange
    let mut world = world();
    world.team.leader = "我".into();
    world.team.members = ["我", "道友"]
        .map(|name| TeamMember {
            name: name.into(),
            prof: "道家".into(),
            online_client: xlqy_core::OnlineClient::Web,
            ..Default::default()
        })
        .to_vec();
    // Act
    let hud = section(&world, &mut HudState::default(), 0).unwrap();
    // Assert
    assert_eq!(hud["leads"], true);
    assert_eq!(hud["team"][0]["prof"], "道");
}

#[test]
fn the_jump_key_counts_its_three_seconds() {
    // Arrange
    let mut control = xlqy_core::ControlClock::default();
    control.start_jump_cooldown(10.0);
    // Act
    let fresh = jump_seconds(&control);
    let ready = jump_seconds(&xlqy_core::ControlClock::default());
    // Assert
    assert_eq!((fresh, ready), (3, 0));
}

#[test]
fn own_pet_hud_strip_surfaces_active_transmog_skin() {
    let mut world = world();
    world.equip = vec![ItemInstance {
        i: PET_SLOT,
        name: "齐天大圣".into(),
        pet_name: "小乖乖".into(),
        pet_level: 90,
        pet_life: 5000,
        ..Default::default()
    }];
    world.entities.push(ui::Entity {
        id: "entity/pet/我".into(),
        kind: "pet".into(),
        name: "小乖乖".into(),
        owner_name: "我".into(),
        pet_species: "齐天大圣".into(),
        transmog_skin: "冬之仙子".into(),
        ..Default::default()
    });
    let hud = section(&world, &mut HudState::default(), 0).unwrap();
    assert_eq!(hud["pet"]["name"], "小乖乖");
    assert_eq!(hud["pet"]["species"], "齐天大圣");
    assert_eq!(hud["pet"]["transmogSkin"], "冬之仙子");
    assert_eq!(hud["pet"]["transmogTag"], "幻化：冬之仙子");
}
