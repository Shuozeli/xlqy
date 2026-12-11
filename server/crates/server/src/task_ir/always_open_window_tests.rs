//! Remake rule: the 花雨洞二层 entry scroll ignores its `CheckTime` window
//! while the event calendar keeps the cave always open (user 2026-11-19).

use super::*;
use xlqy3_shared::models::PlayerState;

const SCROLL: &str = r"task\物品\七宝卷轴.txt";
const REFUSAL: &str = "活动没有开始或已经结束。";

fn three_am_ms() -> u64 {
    use chrono::TimeZone;
    let date = chrono::NaiveDate::from_ymd_opt(2026, 11, 19).unwrap();
    chrono::Local
        .from_local_datetime(&date.and_hms_opt(3, 0, 0).unwrap())
        .earliest()
        .unwrap()
        .timestamp_millis() as u64
}

/// Use 七宝卷轴 at 03:00 with `open_scripts`; the player and its messages.
fn use_scroll_at_three_am(open_scripts: Vec<String>) -> (PlayerState, Vec<String>) {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let crafting = crate::crafting::CraftingCatalogue::load(&data, &items).expect("crafting");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("portals");
    let flowers = crate::flowers::SourceFlowerCatalogue::default();
    let mut rewards = crate::death_scripts::SourceDeathScriptCatalogue::default();
    let maps = HashMap::new();
    let mut player = PlayerState {
        name: "挂机玩家".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "杭州城".into(),
            ..Default::default()
        },
        ..PlayerState::default()
    };
    let script = ir.script(SCROLL).expect("七宝卷轴 script").clone();
    let mut session =
        TaskDialogueSession::new(&script, "item/七宝卷轴".into(), &player).expect("session");
    session.apply_source_unix_ms(three_am_ms());
    session.apply_always_open_time_window_scripts(open_scripts);
    let advance = session
        .start_with_world_runtime(
            &mut player,
            &objectives,
            &items,
            &crafting,
            &skills,
            &ir,
            &maps,
            &portals,
            &flowers,
            &mut rewards,
        )
        .expect("七宝卷轴 runs");
    (player, advance.effects.system_messages)
}

#[test]
fn the_scroll_admits_at_three_am_while_the_cave_is_always_open() {
    // Arrange
    let open = vec![SCROLL.to_string()];

    // Act
    let (player, messages) = use_scroll_at_three_am(open);

    // Assert
    assert!(!messages.iter().any(|text| text == REFUSAL), "{messages:?}");
    assert_eq!(player.location.map, "花雨洞二层");
}

#[test]
fn the_scroll_refuses_at_three_am_with_the_source_window() {
    // Arrange
    let closed = Vec::new();

    // Act
    let (player, messages) = use_scroll_at_three_am(closed);

    // Assert
    assert!(messages.iter().any(|text| text == REFUSAL), "{messages:?}");
    assert_eq!(player.location.map, "杭州城");
}
