use super::*;
use xlqy_core::afk::{AfkCommission, AfkStatus};
use xlqy_core::daily_panel::{project, CardAction};
use xlqy_core::welfare::{WelfareCalendarEvent, WelfareChest, WelfareStatus};
use xlqy_core::{dispatch_with_world, ServerAction, UiModel, WindowId, WorldSnapshot};

fn welfare(signed: bool) -> WelfareStatus {
    WelfareStatus {
        points: 25,
        points_cap: 100,
        signed_today: signed,
        sign_daily_contents: "仙币5万、元神50、强化宝石1".into(),
        chests: (0..5u8)
            .map(|tier| WelfareChest {
                tier,
                points_required: (u16::from(tier) + 1) * 20,
                claimed: false,
                claimable: tier == 0,
                contents: "仙币1万".into(),
            })
            .collect(),
        calendar: vec![
            WelfareCalendarEvent { name: "五行妖王".into(), place: "五行山山洞三".into(), weekday: 0, start_minute: 720, end_minute: 780, all_day: false },
            WelfareCalendarEvent { name: "万邪岭除邪".into(), place: "万邪岭".into(), weekday: 0, start_minute: 1200, end_minute: 1320, all_day: false },
        ],
        calendar_weekday: 3,
        calendar_minute: 14 * 60,
        ..WelfareStatus::default()
    }
}

fn afk() -> AfkStatus {
    AfkStatus {
        cycle_max: 10,
        commissions: vec![AfkCommission {
            target: "野狼".into(),
            map: "杭州城外".into(),
            required: 10,
            progress: 10,
            accepted: true,
            completed: true,
            reward: "元神30".into(),
            ..AfkCommission::default()
        }],
        ..AfkStatus::default()
    }
}

/// An open panel on `tab` after a status arrived.
fn model_on(tab: DailyTab, signed: bool) -> (UiModel, WorldSnapshot) {
    let mut model = UiModel::default();
    let mut world = WorldSnapshot::default();
    dispatch_with_world(&mut model, event(DailyEvent::Open(tab)), &mut world);
    model.activity_hub.welfare = Some(welfare(signed));
    model.assistant.tasks.afk = Some(afk());
    (model, world)
}

fn view_on(tab: DailyTab, signed: bool) -> DailyPanelView {
    let (model, world) = model_on(tab, signed);
    project(&model, &world, &[])
}

fn render(context: &egui::Context, view: &DailyPanelView, input: Vec<egui::Event>) -> (UiRenderTree, Vec<UiEvent>) {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let mut trace = UiRenderTree::default();
    let mut events = Vec::new();
    let mut interactive = Vec::new();
    let _ = context.run_ui(
        egui::RawInput { screen_rect: Some(bounds), events: input, ..Default::default() },
        |_| {
            draw(context, SourcePlane::from_viewport(bounds), view, &mut interactive, &mut events, &mut trace);
            context.move_to_top(crate::screen_ui::root::window_layer_id(WindowId::DailyPanel));
        },
    );
    (trace, events)
}

fn node<'a>(trace: &'a UiRenderTree, id: &str) -> &'a xlqy_testkit::UiRenderNode {
    trace.nodes.iter().find(|node| node.id == id).unwrap_or_else(|| panic!("{id} not painted"))
}

fn texts(trace: &UiRenderTree, id: &str) -> Vec<String> {
    node(trace, id)
        .paint
        .iter()
        .filter_map(|paint| match paint {
            xlqy_testkit::UiPaintTrace::Text { value, .. } => Some(value.clone()),
            _ => None,
        })
        .collect()
}

fn click(view: &DailyPanelView, id: &str) -> Vec<UiEvent> {
    let context = egui::Context::default();
    let (trace, _) = render(&context, view, Vec::new());
    let rect = node(&trace, id).rect.clone().expect("rect");
    let point = egui::pos2(
        (rect.x as f32 + rect.width as f32 / 2.0) / 100.0,
        (rect.y as f32 + rect.height as f32 / 2.0) / 100.0,
    );
    render(&context, view, vec![egui::Event::PointerMoved(point)]);
    let mut events = Vec::new();
    for pressed in [true, false] {
        let button = egui::Event::PointerButton {
            pos: point,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        events.extend(render(&context, view, vec![button]).1);
    }
    events
}

#[test]
fn the_sheet_opens_inside_the_plane_left_of_the_hud_column() {
    // Arrange
    let context = egui::Context::default();
    let view = view_on(DailyTab::Today, false);

    // Act
    let (trace, _) = render(&context, &view, Vec::new());

    // Assert
    let rect = node(&trace, PARENT).rect.clone().unwrap();
    assert_eq!((rect.x, rect.y, rect.width, rect.height), (2000, 5000, 54000, 43600));
    assert!(SHEET.0 + SHEET.2 < 570.0, "clear of the 活动 shortcut column");
    assert_eq!(node(&trace, PARENT).interaction.as_deref(), Some("screen_input_capture"));
    assert_eq!(texts(&trace, "daily-panel.tab.today"), ["今日"]);
}

#[test]
fn every_painted_node_stays_inside_the_sheet_and_cards_do_not_overlap() {
    // Arrange
    let context = egui::Context::default();
    let view = view_on(DailyTab::Today, false);

    // Act
    let (trace, _) = render(&context, &view, Vec::new());

    // Assert
    let inside = |r: &xlqy_testkit::LogicalRect| {
        r.x >= 2000 && r.y >= 5000 && r.x + r.width <= 56000 && r.y + r.height <= 48600
    };
    let ours: Vec<_> = trace.nodes.iter().filter(|n| n.id.starts_with("daily-panel")).collect();
    assert!(ours.iter().all(|n| n.rect.as_ref().is_none_or(inside)));
    let cards: Vec<_> = ours
        .iter()
        .filter(|n| n.id.starts_with("daily-panel.card.") && !n.id.ends_with(".action"))
        .filter_map(|n| n.rect.clone())
        .collect();
    assert!(cards.len() >= 4);
    for (i, a) in cards.iter().enumerate() {
        for b in &cards[i + 1..] {
            let apart = a.x + a.width <= b.x || b.x + b.width <= a.x || a.y + a.height <= b.y || b.y + b.height <= a.y;
            assert!(apart, "cards overlap: {a:?} {b:?}");
        }
    }
}

#[test]
fn clicking_the_calendar_tab_selects_it() {
    // Arrange
    let view = view_on(DailyTab::Today, false);

    // Act
    let events = click(&view, "daily-panel.tab.calendar");

    // Assert
    assert!(matches!(events.as_slice(), [UiEvent::DailyPanel(DailyEvent::SelectTab(DailyTab::Calendar))]));
}

#[test]
fn claiming_the_sign_in_card_sends_the_sign_in_request() {
    // Arrange
    let (mut model, mut world) = model_on(DailyTab::Today, false);
    let view = project(&model, &world, &[]);

    // Act
    let events = click(&view, "daily-panel.card.signin.action");
    let sent: Vec<ServerAction> = events
        .into_iter()
        .flat_map(|ev| dispatch_with_world(&mut model, ev, &mut world))
        .collect();

    // Assert
    assert_eq!(sent, [ServerAction::Welfare(xlqy_core::welfare::WelfareAction::SignIn)]);
}

#[test]
fn a_reached_chest_pip_claims_its_tier() {
    // Arrange
    let view = view_on(DailyTab::Today, true);

    // Act
    let events = click(&view, "daily-panel.chest.0");

    // Assert
    assert!(matches!(events.as_slice(), [UiEvent::DailyPanel(DailyEvent::Act(CardAction::ClaimChest(0)))]));
}

#[test]
fn a_done_activity_shows_done_and_has_no_button() {
    // Arrange
    let context = egui::Context::default();
    let view = view_on(DailyTab::Today, true);

    // Act
    let (trace, _) = render(&context, &view, Vec::new());

    // Assert
    assert!(texts(&trace, "daily-panel.card.signin").contains(&"已完成".to_owned()));
    assert!(texts(&trace, "daily-panel.card.commission.0").contains(&"已完成".to_owned()));
    assert!(!trace.nodes.iter().any(|n| n.id == "daily-panel.card.signin.action"));
    assert!(!trace.nodes.iter().any(|n| n.id == "daily-panel.card.commission.0.action"));
}

#[test]
fn the_calendar_highlights_the_next_event() {
    // Arrange
    let context = egui::Context::default();
    let view = view_on(DailyTab::Calendar, true);

    // Act
    let (trace, _) = render(&context, &view, Vec::new());

    // Assert
    assert_eq!(texts(&trace, "daily-panel.calendar.banner"), ["下一场：今天 20:00 万邪岭除邪（还有6小时）"]);
    assert_eq!(texts(&trace, "daily-panel.calendar.slot.1")[0], "下一场");
    assert_eq!(texts(&trace, "daily-panel.calendar.slot.0")[0], "已结束");
    assert!(texts(&trace, "daily-panel.calendar.day.3")[0].contains("今天"));
}

#[test]
fn picking_another_day_on_the_strip_selects_it() {
    // Arrange
    let view = view_on(DailyTab::Calendar, true);

    // Act
    let events = click(&view, "daily-panel.calendar.day.7");

    // Assert
    assert!(matches!(events.as_slice(), [UiEvent::DailyPanel(DailyEvent::SelectDay(7))]));
}

#[test]
fn the_explainer_answers_in_one_line_then_explains() {
    // Arrange
    let context = egui::Context::default();
    let (mut model, mut world) = model_on(DailyTab::Explain, true);
    dispatch_with_world(&mut model, event(DailyEvent::SelectTopic(1)), &mut world);
    let view = project(&model, &world, &[]);

    // Act
    let (trace, _) = render(&context, &view, Vec::new());

    // Assert
    let lead = &texts(&trace, "daily-panel.explain.lead")[0];
    assert!(lead.contains("强化宝石") && lead.contains("兽魂石"), "{lead}");
    let bottom = trace
        .nodes
        .iter()
        .filter(|n| n.id.starts_with("daily-panel.explain.line."))
        .filter_map(|n| n.rect.as_ref().map(|r| r.y + r.height))
        .max()
        .unwrap();
    assert!(bottom <= 47400, "the page fits the sheet: {bottom}");
}

#[test]
fn unaccepted_offers_show_the_declared_goal_and_reward() {
    // Arrange: the declaration the server loads. The goals that pay items
    // start by themselves and are never offered.
    let data: serde_json::Value =
        serde_json::from_str(include_str!("../../../../data/afk/activity_tasks.json")).unwrap();
    let pays_items = |task: &&serde_json::Value| {
        let mut rewards = task["rewards"].as_array().unwrap().iter();
        rewards.any(|reward| reward["kind"] == "item")
    };
    let tasks: Vec<_> = data["tasks"].as_array().unwrap().iter().filter(|task| !pays_items(task)).collect();
    let mut world = WorldSnapshot::default();
    world.daily_offers.offers = tasks
        .iter()
        .map(|task| xlqy_core::daily_panel::DailyOffer { key: task["id"].as_str().unwrap().into(), title: "x".into() })
        .collect();

    // Act
    let view = project(&UiModel::default(), &world, &[]);

    // Assert
    for task in tasks {
        let id = format!("activity.{}", task["id"].as_str().unwrap());
        let shown = view.cards.iter().find(|card| card.id == id).expect("offer card");
        let expected: Vec<String> = task["rewards"]
            .as_array()
            .unwrap()
            .iter()
            .map(|reward| match reward["kind"].as_str().unwrap() {
                "numen" => format!("元神{}", reward["amount"]),
                "gold" => format!("{}万钱", reward["amount"].as_u64().unwrap() / 10_000),
                "random_inlay_gem" => format!("随机属性宝石{}", reward["count"]),
                other => panic!("no card text for {other}"),
            })
            .collect();
        assert_eq!(shown.reward, expected.join("、"));
        assert!(shown.detail.contains(&task["count"].to_string()), "{}", shown.detail);
    }
}

/// [`view_on`] a server with 每日任务 v2: task 0 (kill) open, task 1
/// (hand-in) picked with `have` of ten in the bag, one reward to pick.
fn tasks_view(tab: DailyTab, have: i64) -> DailyPanelView {
    use xlqy_core::afk::{DailyTask, DailyTasks, MaterialPurchase};
    let (mut model, mut world) = model_on(tab, true);
    let hand_in = DailyTask { deliver: true, target: "铁矿石".into(), skill: "挖矿".into(), required: 10, chosen: true, ..DailyTask::default() };
    let kill = DailyTask { target: "野兔".into(), map: "杭州城".into(), required: 30, ..DailyTask::default() };
    let purchase = MaterialPurchase {
        material: "铁矿石".into(),
        count: 10,
        reward: "钱×5000".into(),
        pet_reward: "灵泉露×1".into(),
        ..MaterialPurchase::default()
    };
    model.assistant.tasks.afk.as_mut().unwrap().daily = Some(DailyTasks {
        picks: 3,
        points: 35,
        tasks: vec![kill, hand_in],
        kill_picks: 1,
        kill_choices: vec!["强化宝石×1".into(), "兽魂石×1".into(), "洗练石×1".into()],
        purchases_left: 5,
        purchases: vec![purchase],
        ..DailyTasks::default()
    });
    world.bag = vec![xlqy_core::ItemInstance { name: "铁矿石".into(), qty: have, ..Default::default() }];
    project(&model, &world, &[])
}

/// The 每日任务 commands one click on `id` sends.
fn commands(view: &DailyPanelView, id: &str) -> Vec<xlqy_core::daily_panel::TaskCommand> {
    let command = |sent: UiEvent| match sent {
        UiEvent::DailyPanel(DailyEvent::Task(command)) => Some(command),
        _ => None,
    };
    click(view, id).into_iter().filter_map(command).collect()
}

#[test]
fn the_task_tab_buttons_send_their_commands() {
    // Arrange
    use xlqy_core::daily_panel::TaskCommand::{Choose, Deliver, Drop, Pick};
    let view = tasks_view(DailyTab::Tasks, 10);

    // Act
    let sent = [
        "daily-panel.task.0.choose",
        "daily-panel.task.1.deliver",
        "daily-panel.task.1.drop",
        "daily-panel.reward.kill.2",
    ]
    .map(|id| commands(&view, id));

    // Assert
    let expected = [Choose(0), Deliver(1), Drop(1), Pick { deliver: false, option: 2 }];
    assert_eq!(sent, expected.map(|command| vec![command]));
}

#[test]
fn a_short_bag_shows_the_count_and_disables_the_hand_in() {
    // Arrange
    let context = egui::Context::default();
    let view = tasks_view(DailyTab::Tasks, 7);

    // Act
    let (trace, _) = render(&context, &view, Vec::new());
    let clicked = click(&view, "daily-panel.task.1.deliver");

    // Assert
    assert!(texts(&trace, "daily-panel.task.1").contains(&"背包 7/10".to_owned()));
    assert!(clicked.is_empty());
}

#[test]
fn the_purchase_tab_sells_for_gold_or_the_pet_material() {
    // Arrange
    use xlqy_core::daily_panel::TaskCommand::Sell;
    let view = tasks_view(DailyTab::Purchase, 10);

    // Act
    let gold = commands(&view, "daily-panel.purchase.0.sell");
    let pet = commands(&view, "daily-panel.purchase.0.sell-pet");

    // Assert
    assert_eq!(gold, [Sell { index: 0, pet: false }]);
    assert_eq!(pet, [Sell { index: 0, pet: true }]);
}
