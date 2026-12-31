use super::*;
use crate::afk::{
    AfkAction, AfkCommission, AfkRequest, AfkStatus, DailyTask, DailyTasks, MaterialPurchase,
    MaterialSource,
};
use crate::assistant::tasks::TaskPageEvent;
use crate::event::ServerAction;
use crate::model::UiModel;
use crate::welfare::{WelfareAction, WelfareStatus};
use crate::world::{ItemInstance, Quest, QuestObj, WorldSnapshot};
use crate::{dispatch_with_world, MapNpcPlacement, UiEvent};

const TODAY: i32 = 100;

fn kill(target: &str, map: &str) -> DailyTask {
    DailyTask { target: target.into(), map: map.into(), required: 30, ..DailyTask::default() }
}

fn hand_in(target: &str, skill: &str, map: &str, from: &str) -> DailyTask {
    DailyTask {
        deliver: true,
        target: target.into(),
        required: 10,
        skill: skill.into(),
        sources: vec![MaterialSource { map: map.into(), from: vec![from.into()] }],
        ..DailyTask::default()
    }
}

fn daily() -> DailyTasks {
    DailyTasks {
        revision: 7,
        picks: 3,
        points: 35,
        reward: "元神×80".into(),
        tasks: vec![
            kill("野兔", "杭州城"),
            kill("野狗", "仙霞岭"),
            hand_in("铁矿石", "挖矿", "杭州城", "初级矿藏"),
            hand_in("灯芯草", "采集", "杭州城", "初级药草"),
            hand_in("兔毛", "剥取", "杭州城", "野兔"),
        ],
        purchases_left: 5,
        purchases: vec![MaterialPurchase {
            material: "铁矿石".into(),
            skill: "挖矿".into(),
            count: 10,
            reward: "钱×5000".into(),
            ..MaterialPurchase::default()
        }],
        kill_choices: vec!["强化宝石×1".into(), "兽魂石×1".into(), "洗练石×1".into()],
        deliver_choices: vec!["强化宝石×2".into(), "兽魂石×2".into(), "洗练石×1".into()],
        ..DailyTasks::default()
    }
}

/// The open panel with `daily` as the newest status.
fn model_with(daily: Option<DailyTasks>) -> UiModel {
    let mut model = UiModel::default();
    model.activity_hub.welfare = Some(WelfareStatus { points_cap: 100, ..WelfareStatus::default() });
    model.assistant.tasks.afk =
        Some(AfkStatus { cycle_max: 10, commission_day: TODAY, daily, ..AfkStatus::default() });
    model.daily_panel.tab = DailyTab::Tasks;
    model
}

fn item(name: &str, qty: i64) -> ItemInstance {
    ItemInstance { name: name.into(), qty, ..ItemInstance::default() }
}

fn view(model: &UiModel, world: &WorldSnapshot) -> DailyTasksView {
    project(model, world, &[]).tasks.expect("tasks")
}

fn send(model: &mut UiModel, command: TaskCommand) -> Vec<ServerAction> {
    let event = UiEvent::DailyPanel(DailyEvent::Task(command));
    dispatch_with_world(model, event, &mut WorldSnapshot::default())
}

fn kill_row(number: usize, progress: i64, complete: bool) -> Quest {
    Quest {
        id: format!("activity:commission/{number}"),
        activity: true,
        objectives: vec![QuestObj {
            progress: progress as _,
            required: 30,
            complete,
            ..QuestObj::default()
        }],
        ..Quest::default()
    }
}

#[test]
fn a_hand_in_counts_the_usable_stacks_of_the_bag() {
    // Arrange
    let mut daily = daily();
    daily.tasks[2].chosen = true;
    let model = model_with(Some(daily));
    let bound = ItemInstance { bound: true, ..item("铁矿石", 50) };
    let expired = ItemInstance { expires_at_day: TODAY - 1, ..item("铁矿石", 50) };
    let mut world = WorldSnapshot::default();
    world.bag = vec![item("铁矿石", 4), bound, item("灯芯草", 9), item("铁矿石", 3), expired];

    // Act
    let short = view(&model, &world);
    world.bag.push(item("铁矿石", 3));
    let enough = view(&model, &world);

    // Assert
    assert_eq!((short.options[2].progress, short.options[2].ready()), (7, false));
    assert_eq!((enough.options[2].progress, enough.options[2].ready()), (10, true));
    assert!(!enough.options[3].ready(), "not picked");
    assert_eq!(enough.options[2].place, "杭州城（初级矿藏）");
    assert_eq!(enough.purchases[0].have, 10);
}

#[test]
fn three_picks_close_the_other_options() {
    // Arrange
    let mut daily = daily();
    for index in [0, 2, 3] {
        daily.tasks[index].chosen = true;
    }
    daily.tasks[2].completed = true;

    // Act
    let view = view(&model_with(Some(daily)), &WorldSnapshot::default());

    // Assert
    let states: Vec<_> = view.options.iter().map(|option| option.state).collect();
    use TaskState::{Chosen, Closed, Done};
    assert_eq!(states, [Chosen, Closed, Done, Chosen, Closed]);
    assert_eq!((view.picked, view.done, view.picks), (3, 1, 3));
}

#[test]
fn a_command_carries_the_seen_revision_and_is_not_repeated_until_answered() {
    // Arrange
    let mut model = model_with(Some(daily()));

    // Act
    let first = send(&mut model, TaskCommand::Deliver(2));
    let double_click = send(&mut model, TaskCommand::Deliver(2));
    let answer = Box::new(model.assistant.tasks.afk.clone().unwrap());
    crate::reduce(&mut model, UiEvent::AssistantTasks(TaskPageEvent::AfkStatus(answer)));
    let after_the_answer = send(&mut model, TaskCommand::Deliver(2));

    // Assert
    let request = AfkRequest { index: 2, revision: 7, ..AfkRequest::new(AfkAction::DeliverDaily) };
    let expected =
        vec![ServerAction::Afk(request), ServerAction::Welfare(WelfareAction::Status)];
    assert_eq!(first, expected);
    assert_eq!(double_click, []);
    assert_eq!(after_the_answer, expected);
}

#[test]
fn every_command_names_its_row_and_choice() {
    // Arrange
    let commands = [
        TaskCommand::Choose(1),
        TaskCommand::Drop(4),
        TaskCommand::Pick { deliver: true, option: 2 },
        TaskCommand::Sell { index: 5, pet: true },
    ];

    // Act
    let sent = commands.map(|command| {
        let request = command.request(9);
        (request.action, request.index, request.option, request.revision)
    });

    // Assert
    assert_eq!(
        sent,
        [
            (AfkAction::ChooseDaily, 1, 0, 9),
            (AfkAction::DropDaily, 4, 0, 9),
            (AfkAction::PickDailyReward, 1, 2, 9),
            (AfkAction::SellMaterial, 5, 1, 9),
        ]
    );
}

#[test]
fn an_older_server_gets_no_task_tabs_and_no_new_requests() {
    // Arrange
    let mut model = model_with(None);

    // Act
    let view = project(&model, &WorldSnapshot::default(), &[]);
    let sent = send(&mut model, TaskCommand::Choose(0));

    // Assert
    assert_eq!(view.tabs, [DailyTab::Today, DailyTab::Calendar, DailyTab::Explain]);
    assert_eq!(view.tab, DailyTab::Today);
    assert!(view.tasks.is_none());
    assert_eq!(sent, []);
}

#[test]
fn unpicked_rewards_are_listed_per_kind_even_on_another_day() {
    // Arrange
    let daily = DailyTasks { deliver_picks: 2, ..daily() };
    let model = model_with(Some(daily));

    // Act
    let panel = project(&model, &WorldSnapshot::default(), &[]);

    // Assert
    let rewards = &panel.tasks.as_ref().unwrap().rewards;
    assert_eq!(rewards.len(), 1);
    assert_eq!((rewards[0].deliver, rewards[0].count), (true, 2));
    assert_eq!(rewards[0].choices[0], "强化宝石×2");
    let card = panel.cards.iter().find(|card| card.id == "tasks").expect("summary card");
    assert_eq!(card.status, CardStatus::Claimable);
    assert_eq!(card.action, Some(CardAction::Tasks));
}

#[test]
fn the_new_tasks_replace_the_old_commission_cards() {
    // Arrange: the server also sends its tasks as commissions for old clients.
    let mut model = model_with(Some(daily()));
    model.assistant.tasks.afk.as_mut().unwrap().commissions = vec![AfkCommission::default()];

    // Act
    let view = project(&model, &WorldSnapshot::default(), &[]);

    // Assert
    assert!(view.cards.iter().any(|card| card.id == "tasks"));
    assert!(!view.cards.iter().any(|card| card.id.starts_with("commission.")));
    assert_eq!(view.summary.acceptable, 0);
}

#[test]
fn the_update_day_still_shows_the_old_commissions() {
    // Arrange
    let mut model = model_with(Some(DailyTasks { tasks: Vec::new(), ..daily() }));
    model.assistant.tasks.afk.as_mut().unwrap().commissions =
        vec![AfkCommission { accepted: true, ..AfkCommission::default() }];

    // Act
    let view = project(&model, &WorldSnapshot::default(), &[]);

    // Assert
    assert!(view.cards.iter().any(|card| card.id == "commission.0"));
    assert!(view.tasks.unwrap().options.is_empty());
}

#[test]
fn kills_follow_the_task_log_and_a_finished_one_asks_for_a_status_once() {
    // Arrange
    let mut daily = daily();
    daily.tasks[0].chosen = true;
    daily.tasks[0].progress = 4;
    let mut model = model_with(Some(daily));
    let mut world = WorldSnapshot::default();

    // Act
    world.quests = vec![kill_row(1, 12, false)];
    let running = (view(&model, &world).options[0].progress, missing_status(&model, &world));
    world.quests = vec![kill_row(1, 30, true)];
    let missing = missing_status(&model, &world);
    let asked = dispatch_with_world(
        &mut model,
        UiEvent::DailyPanel(DailyEvent::Sync(missing.unwrap())),
        &mut world,
    );
    let again = missing_status(&model, &world);

    // Assert
    assert_eq!(running, (12, None));
    assert_eq!(missing, Some((7, 1)));
    assert!(asked.contains(&ServerAction::Afk(AfkRequest::new(AfkAction::Status))));
    assert_eq!(again, None);
}

#[test]
fn going_there_walks_to_the_nearest_source_or_names_the_map() {
    // Arrange
    let mut daily = daily();
    daily.tasks[1].chosen = true;
    daily.tasks[2].chosen = true;
    let mut model = model_with(Some(daily));
    let mut world = WorldSnapshot::default();
    world.char.map = "杭州城".into();
    let node = |x| MapNpcPlacement { name: "初级矿藏".into(), x, y: 5, ..MapNpcPlacement::default() };

    // Act
    let options = project(&model, &world, &[node(900), node(40), node(300)]).tasks.unwrap().options;
    let travel = options[1].go.clone().unwrap();
    let sent = dispatch_with_world(&mut model, UiEvent::DailyPanel(DailyEvent::Act(travel)), &mut world);

    // Assert
    let near = CardAction::FindNpc { name: "初级矿藏".into(), x: 40, y: 5 };
    assert_eq!(options[2].go, Some(near));
    assert_eq!(sent, []);
    assert_eq!(view(&model, &world).notice, "先到仙霞岭，再点一次前往。");
}

#[test]
fn the_notice_says_how_far_a_trade_is_until_there_is_an_answer() {
    // Arrange
    let model = |finished_days, answer: &str| {
        let mut model = model_with(Some(DailyTasks { finished_days, trade_days: 7, ..daily() }));
        model.assistant.tasks.afk.as_mut().unwrap().message = answer.into();
        model
    };

    // Act
    let notices = [(2, ""), (2, "已选"), (7, "")]
        .map(|(days, answer)| view(&model(days, answer), &WorldSnapshot::default()).notice);

    // Assert
    assert!(notices[0].contains("满7天就能交易和摆摊") && notices[0].contains("现在2天"));
    assert_eq!(notices[1..], ["已选", ""]);
}
