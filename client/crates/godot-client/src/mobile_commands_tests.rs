use super::*;
use crate::screen_ui::dialogue::DialogueState;
use crate::ui::{ServerAction, SystemOption, UiEvent, UiModel, WindowId, WorldSnapshot};
use xlqy_core::{player_log, ranking};

/// One phone command through the bridge and the shared reducer.
fn act(model: &mut UiModel, world: &WorldSnapshot, verb: &str, a: i32) -> Vec<ServerAction> {
    act_with(model, world, verb, "", a)
}

fn act_with(
    model: &mut UiModel,
    world: &WorldSnapshot,
    verb: &str,
    arg: &str,
    a: i32,
) -> Vec<ServerAction> {
    let mut events = Vec::new();
    execute_commands(
        vec![MobileCmd { verb: verb.into(), arg: arg.into(), a, b: 0 }],
        &mut MobileRuntimeState::default(),
        true,
        0.0,
        &mut Vec::new(),
        world,
        model,
        &mut Walker::default(),
        &MapGrid::default(),
        &mut Actions::default(),
        &mut events,
        &mut DialogueState::default(),
    );
    events.into_iter().flat_map(|event| ui::reduce(model, event)).collect()
}

fn prompt(model: &UiModel, world: &WorldSnapshot) -> Option<serde_json::Value> {
    crate::mobile_snapshot_impl::project_prompt(model, &ui::build_view(model, world))
}

#[test]
fn a_ranking_row_becomes_the_one_to_whisper_to() {
    // Arrange
    let mut model = UiModel::default();
    let rows = ["甲", "乙"].map(|name| ranking::RankingRow {
        cells: [name.into(), "男".into(), "道士".into(), "80".into()],
    });
    model.ranking.receive(ranking::RankingCategory::Level, rows.to_vec()).unwrap();
    ui::reduce(&mut model, UiEvent::OpenWindow(WindowId::TopTen));
    // Act
    act(&mut model, &WorldSnapshot::default(), "ranking_row", 1);
    // Assert
    assert_eq!(model.chat_target, "乙");
}

#[test]
fn the_end_of_the_log_asks_for_the_older_page() {
    // Arrange
    let mut model = UiModel::default();
    ui::reduce(&mut model, UiEvent::OpenWindow(WindowId::PlayerLog));
    let entry = |seq| player_log::LogEntry { seq, ..Default::default() };
    ui::reduce(
        &mut model,
        UiEvent::PlayerLog(player_log::PlayerLogEvent::Page(player_log::LogPage {
            entries: (71..=100).rev().map(entry).collect(),
            request_before_seq: 0,
            category: player_log::LogCategory::All,
            next_before_seq: 71,
            throttled: false,
        })),
    );
    // Act
    let actions = act(&mut model, &WorldSnapshot::default(), "log_more", 0);
    // Assert
    assert!(matches!(
        actions.as_slice(),
        [ServerAction::RequestPlayerLog(request)] if request.before_seq == 71
    ));
}

#[test]
fn the_interface_size_is_the_shared_setting() {
    // Arrange
    let mut model = UiModel::default();
    // Act
    act(&mut model, &WorldSnapshot::default(), "set_ui_scale", 80);
    // Assert
    assert_eq!(model.settings.ui_scale, xlqy_core::system_settings::UiScale::Eighty);
}

#[test]
fn a_notice_has_nothing_to_refuse() {
    // Arrange
    let world = WorldSnapshot::default();
    let mut model = UiModel::default();
    ui::reduce(&mut model, UiEvent::ShowNotice("背包已满".into()));
    // Act
    let shown = prompt(&model, &world).expect("a prompt");
    // Assert
    assert_eq!(shown["kind"], "notice");
    assert_eq!(shown["msg"], "背包已满");
}

#[test]
fn giving_up_an_activity_quest_asks_first() {
    // Arrange
    let mut world = WorldSnapshot::default();
    world.char.name = "甲".into();
    let mut model = UiModel::default();
    // Act
    let mut events = Vec::new();
    execute_commands(
        vec![MobileCmd { verb: "activity_abandon".into(), arg: "commission:1".into(), a: 3, b: 0 }],
        &mut MobileRuntimeState::default(),
        true,
        0.0,
        &mut Vec::new(),
        &world,
        &mut model,
        &mut Walker::default(),
        &MapGrid::default(),
        &mut Actions::default(),
        &mut events,
        &mut DialogueState::default(),
    );
    let sent: Vec<_> = events.into_iter().flat_map(|event| ui::reduce(&mut model, event)).collect();
    // Assert
    assert!(sent.is_empty());
    assert_eq!(prompt(&model, &world).expect("a prompt")["kind"], "confirm");
    let confirmed = act(&mut model, &world, "modal_confirm", 0);
    assert_eq!(confirmed.len(), 1);
}

#[test]
fn every_offered_switch_names_its_option() {
    // Arrange
    let mut model = UiModel::default();
    let before = model.system_options[SystemOption::StallAdvertisement.index()];
    // Act
    act(&mut model, &WorldSnapshot::default(), "toggle_opt", 1);
    // Assert
    assert_ne!(model.system_options[SystemOption::StallAdvertisement.index()], before);
}

#[test]
fn a_change_in_the_assistant_does_not_fetch_the_settings_over_itself() {
    // Arrange: 应用设置 has closed the shared window; the sheet still shows.
    use xlqy_core::assistant::window::WindowCommand;
    let sync = ServerAction::AssistantWindow(WindowCommand::Sync);
    let mut model = UiModel::default();
    // Act
    let actions = act_with(&mut model, &WorldSnapshot::default(), "assistant_set", "medicine.enabled", 0);
    // Assert
    assert_eq!(actions.len(), 1, "{actions:?}");
    assert!(!actions.contains(&sync));
    assert!(model.is_open(WindowId::Assistant));
}

#[test]
fn a_feedback_written_on_the_phone_is_sent_with_the_facts_of_the_phone() {
    // Arrange
    let mut model = UiModel::default();
    let world = WorldSnapshot::default();
    act(&mut model, &world, "feedback_open", 0);
    act_with(&mut model, &world, "feedback_edit", "地图打不开", 0);

    // Act
    let sent = act_with(&mut model, &world, "feedback_send", "android 3.0.2", 0);

    // Assert
    let request = xlqy_core::feedback::FeedbackRequest {
        text: "地图打不开".into(),
        details: "android 3.0.2".into(),
    };
    assert_eq!(sent, [ServerAction::Feedback(request)]);
}
