use super::capture::Pending;
use super::*;
use crate::afk::{AfkAction, AfkCommission, AfkRequest, AfkStatus};
use crate::event::ServerAction;
use crate::model::{UiModel, WindowId};
use crate::welfare::{
    WelfareAction, WelfareCalendarEvent, WelfareChest, WelfarePointSource, WelfareStatus,
};
use crate::world::{Convo, Quest, QuestObj, WorldSnapshot};
use crate::{DialogueChoice, DialogueNodeKind, UiEvent};

fn chest(tier: u8, points: u16, claimed: bool, reached: u16) -> WelfareChest {
    WelfareChest {
        tier,
        points_required: points,
        claimed,
        claimable: !claimed && reached >= points,
        contents: format!("仙币{}万", tier + 1),
    }
}

fn welfare(points: u16, signed: bool) -> WelfareStatus {
    WelfareStatus {
        points,
        points_cap: 100,
        signed_today: signed,
        sign_daily_contents: "仙币5万、元神50".into(),
        chests: (0..5).map(|t| chest(t, (u16::from(t) + 1) * 20, false, points)).collect(),
        sources: ["循环任务", "在线时长", "定时活动", "世界首领（手动）", "通天塔", "灵兽谷/御风台", "每日委托"]
            .iter()
            .map(|label| WelfarePointSource { label: (*label).into(), points: 0, max_points: 10 })
            .collect(),
        ..WelfareStatus::default()
    }
}

fn commission(target: &str, accepted: bool, completed: bool) -> AfkCommission {
    AfkCommission {
        kind: 0,
        target: target.into(),
        map: "杭州城外".into(),
        required: 10,
        progress: if completed { 10 } else { 2 },
        accepted,
        completed,
        reward: "元神30、仙币1万".into(),
    }
}

fn afk(commissions: Vec<AfkCommission>) -> AfkStatus {
    AfkStatus { cycle_max: 10, cycle_done_today: 3, commissions, ..AfkStatus::default() }
}

fn model_with(welfare: WelfareStatus, afk: AfkStatus) -> UiModel {
    let mut model = UiModel::default();
    model.activity_hub.welfare = Some(welfare);
    model.assistant.tasks.afk = Some(afk);
    model
}

fn choice(id: &str, label: &str) -> DialogueChoice {
    DialogueChoice { id: id.into(), label: label.into(), ..DialogueChoice::default() }
}

fn daily_page(choices: Vec<DialogueChoice>) -> Convo {
    Convo {
        interaction_id: "ambassador-7".into(),
        node_id: capture::NODE_DAILY.into(),
        kind: DialogueNodeKind::ChoiceTable,
        speaker: "活动大使".into(),
        choices,
        requires_response: true,
        ..Convo::default()
    }
}

fn info_line(text: &str) -> Convo {
    Convo {
        interaction_id: "ambassador-7".into(),
        node_id: capture::NODE_INFO.into(),
        kind: DialogueNodeKind::Line,
        text: text.into(),
        requires_response: true,
        ..Convo::default()
    }
}

fn offers_page() -> Convo {
    daily_page(vec![
        choice("activity:commission/c2", "接取：每日委托：击败野狼"),
        choice("activity:daily/tower", "接取：每日通天塔"),
        choice("activity:daily/beast_valley", "接取：每日灵兽谷"),
        choice("back", "返回"),
    ])
}

fn card<'a>(view: &'a DailyPanelView, id: &str) -> &'a DailyCard {
    view.cards.iter().find(|card| card.id == id).unwrap_or_else(|| panic!("no card {id}"))
}

#[test]
fn an_unsigned_day_shows_sign_in_as_claimable_and_first() {
    // Arrange
    let model = model_with(welfare(0, false), afk(Vec::new()));

    // Act
    let view = project(&model, &WorldSnapshot::default(), &[]);

    // Assert
    assert_eq!(view.cards[0].id, "signin");
    assert_eq!(view.cards[0].status, CardStatus::Claimable);
    assert_eq!(view.cards[0].action, Some(CardAction::SignIn));
    assert_eq!(view.cards[0].action_label(), Some("领取"));
}

#[test]
fn a_signed_day_shows_sign_in_as_done_with_no_button() {
    // Arrange
    let model = model_with(welfare(0, true), afk(Vec::new()));

    // Act
    let view = project(&model, &WorldSnapshot::default(), &[]);

    // Assert
    let sign = card(&view, "signin");
    assert_eq!(sign.status, CardStatus::Done);
    assert_eq!(sign.action_label(), None);
    assert_eq!(view.cards.last().map(|c| c.status), Some(CardStatus::Done));
}

#[test]
fn the_chest_card_claims_the_lowest_reached_tier() {
    // Arrange
    let mut status = welfare(45, true);
    status.chests[0].claimed = true;
    status.chests[0].claimable = false;
    let model = model_with(status, afk(Vec::new()));

    // Act
    let view = project(&model, &WorldSnapshot::default(), &[]);

    // Assert
    let chest = card(&view, "chest");
    assert_eq!(chest.status, CardStatus::Claimable);
    assert_eq!(chest.action, Some(CardAction::ClaimChest(1)));
    assert_eq!((chest.progress, chest.required), (45, 40));
    assert_eq!(view.summary.chests[0], (20, true, false));
    assert_eq!(view.summary.chests[1], (40, false, true));
}

#[test]
fn cards_sort_claimable_then_acceptable_then_in_progress_then_done() {
    // Arrange
    let model = model_with(
        welfare(10, false),
        afk(vec![commission("野狼", false, false), commission("毒蛇", true, false), commission("山贼", true, true)]),
    );
    let mut world = WorldSnapshot::default();
    world.daily_offers.offers = vec![DailyOffer { key: "commission/c1".into(), title: "x".into() }];

    // Act
    let view = project(&model, &world, &[]);

    // Assert
    let statuses: Vec<CardStatus> = view.cards.iter().map(|c| c.status).collect();
    let mut sorted = statuses.clone();
    sorted.sort();
    assert_eq!(statuses, sorted);
    assert_eq!(card(&view, "commission.0").status, CardStatus::Acceptable);
    assert_eq!(card(&view, "commission.1").status, CardStatus::InProgress);
    assert_eq!(card(&view, "commission.2").status, CardStatus::Done);
    assert_eq!(view.summary.claimable, 1);
    assert_eq!(view.summary.acceptable, 1);
}

#[test]
fn an_open_commission_accepts_its_own_offer_row() {
    // Arrange
    let model = model_with(
        welfare(0, true),
        afk(vec![commission("毒蛇", true, false), commission("野狼", false, false)]),
    );
    let mut world = WorldSnapshot::default();
    world.daily_offers.offers = vec![
        DailyOffer { key: "commission/c2".into(), title: "每日委托：击败野狼".into() },
        DailyOffer { key: "daily/tower".into(), title: "每日通天塔".into() },
    ];

    // Act
    let view = project(&model, &world, &[]);

    // Assert
    assert_eq!(card(&view, "commission.1").action, Some(CardAction::Accept("commission/c2".into())));
    assert_eq!(card(&view, "activity.daily/tower").action, Some(CardAction::Accept("daily/tower".into())));
}

#[test]
fn an_accepted_activity_task_shows_progress_and_a_go_button() {
    // Arrange
    let model = model_with(welfare(0, true), afk(Vec::new()));
    let mut world = WorldSnapshot::default();
    world.quests.push(Quest {
        id: "activity:daily/tower".into(),
        title: "每日通天塔".into(),
        activity: true,
        reward_text: "元神30".into(),
        objectives: vec![QuestObj { progress: 0, required: 1, ..QuestObj::default() }],
        ..Quest::default()
    });

    // Act
    let view = project(&model, &world, &[]);

    // Assert
    let tower = card(&view, "activity.daily/tower");
    assert_eq!(tower.status, CardStatus::InProgress);
    assert_eq!(tower.action, Some(CardAction::Ambassador("tower".into())));
    assert_eq!(tower.action_label(), Some("前往"));
}

#[test]
fn the_cycle_card_walks_to_the_cycle_npc_on_this_map() {
    // Arrange
    let model = model_with(welfare(0, true), afk(Vec::new()));
    let npcs = [crate::MapNpcPlacement { name: "钟步庭".into(), x: 640, y: 320, behavior: Default::default() }];

    // Act
    let view = project(&model, &WorldSnapshot::default(), &npcs);

    // Assert
    let cycle = card(&view, "cycle");
    assert_eq!((cycle.progress, cycle.required), (3, 10));
    assert_eq!(cycle.action, Some(CardAction::FindNpc { name: "钟步庭".into(), x: 640, y: 320 }));
}

#[test]
fn opening_with_a_world_asks_for_the_daily_page_and_marks_a_scan() {
    // Arrange
    let mut model = UiModel::default();
    let mut world = WorldSnapshot::default();

    // Act
    let out = crate::dispatch_with_world(&mut model, UiEvent::DailyPanel(DailyEvent::Open(DailyTab::Today)), &mut world);

    // Assert
    assert!(model.is_open(WindowId::DailyPanel));
    assert_eq!(world.daily_offers.pending, Pending::Scan);
    assert_eq!(
        out,
        vec![
            ServerAction::Welfare(WelfareAction::Status),
            ServerAction::Afk(AfkRequest::new(AfkAction::Status)),
            ServerAction::Welfare(WelfareAction::OpenAmbassador("daily".into())),
        ]
    );
}

#[test]
fn opening_without_a_world_never_asks_for_the_ambassador_page() {
    // Arrange
    let mut model = UiModel::default();

    // Act
    let out = crate::reduce(&mut model, UiEvent::DailyPanel(DailyEvent::Open(DailyTab::Calendar)));

    // Assert
    assert_eq!(model.daily_panel.tab, DailyTab::Calendar);
    assert!(!out.iter().any(|a| matches!(a, ServerAction::Welfare(WelfareAction::OpenAmbassador(_)))));
}

#[test]
fn a_scan_reads_the_offers_and_hides_the_choice_window() {
    // Arrange
    let mut world = WorldSnapshot::default();
    world.daily_offers.request_scan();
    world.convo = Some(offers_page());

    // Act
    let step = take_ambassador_step(&mut world);

    // Assert
    assert_eq!(step, None);
    assert!(world.convo.is_none());
    assert!(world.daily_offers.loaded);
    assert_eq!(world.daily_offers.pending, Pending::Idle);
    let keys: Vec<&str> = world.daily_offers.offers.iter().map(|o| o.key.as_str()).collect();
    assert_eq!(keys, ["commission/c2", "daily/tower", "daily/beast_valley"]);
    assert_eq!(world.daily_offers.offers[1].title, "每日通天塔");
}

#[test]
fn an_accept_chooses_the_row_then_keeps_the_result_and_continues() {
    // Arrange
    let mut model = UiModel::default();
    let mut world = WorldSnapshot::default();
    let accept = DailyEvent::Act(CardAction::Accept("daily/tower".into()));
    let out = crate::dispatch_with_world(&mut model, UiEvent::DailyPanel(accept), &mut world);
    world.convo = Some(offers_page());

    // Act
    let choose = take_ambassador_step(&mut world);
    world.convo = Some(info_line("已接取「每日通天塔」，已加入任务日志（活动任务）。"));
    let cont = take_ambassador_step(&mut world);
    let mut page = offers_page();
    page.choices.retain(|choice| choice.id != "activity:daily/tower");
    world.convo = Some(page);
    let rescan = take_ambassador_step(&mut world);

    // Assert
    assert_eq!(out, vec![ServerAction::Welfare(WelfareAction::OpenAmbassador("daily".into()))]);
    assert_eq!(choose.and_then(|s| s.choice_id), Some("activity:daily/tower".into()));
    let cont = cont.expect("continue");
    assert_eq!((cont.node_id.as_str(), cont.choice_id), (capture::NODE_INFO, None));
    assert!(world.convo.is_none());
    assert_eq!(rescan, None);
    assert_eq!(world.daily_offers.notice, "已接取「每日通天塔」，完成后自动发奖。");
    assert_eq!(world.daily_offers.pending, Pending::Idle);
}

#[test]
fn accept_all_takes_each_offer_once_and_stops_on_a_refusal() {
    // Arrange
    let mut world = WorldSnapshot::default();
    world.daily_offers.request_accept_all();
    let mut chosen = Vec::new();

    // Act: the server refuses everything, so the page keeps every row.
    for _ in 0..10 {
        world.convo = Some(offers_page());
        match take_ambassador_step(&mut world) {
            Some(step) => chosen.extend(step.choice_id),
            None => break,
        }
        world.convo = Some(info_line("这个活动现在不能接取。"));
        let _ = take_ambassador_step(&mut world);
    }

    // Assert
    assert_eq!(world.daily_offers.notice, "这个活动现在不能接取。");
    assert_eq!(chosen, ["activity:commission/c2", "activity:daily/tower", "activity:daily/beast_valley"]);
    assert_eq!(world.daily_offers.pending, Pending::Idle);
}

#[test]
fn closing_the_panel_stops_answering_the_ambassador() {
    // Arrange
    let mut model = UiModel::default();
    let mut world = WorldSnapshot::default();
    crate::dispatch_with_world(&mut model, UiEvent::DailyPanel(DailyEvent::Open(DailyTab::Today)), &mut world);

    // Act
    crate::dispatch_with_world(&mut model, UiEvent::DailyPanel(DailyEvent::Close), &mut world);
    world.convo = Some(offers_page());
    let step = take_ambassador_step(&mut world);

    // Assert
    assert!(!model.is_open(WindowId::DailyPanel));
    assert_eq!(step, None);
    assert!(world.convo.is_some(), "a page the player opened at the NPC stays visible");
}

#[test]
fn other_dialogues_are_never_touched() {
    // Arrange
    let mut world = WorldSnapshot::default();
    world.daily_offers.request_scan();
    let mut other = offers_page();
    other.node_id = "npc/欧冶子".into();
    world.convo = Some(other);

    // Act
    let step = take_ambassador_step(&mut world);

    // Assert
    assert_eq!(step, None);
    assert!(world.convo.is_some());
    assert_eq!(world.daily_offers.pending, Pending::Scan);
}

fn event(name: &str, weekday: u8, start: (u16, u16), end: (u16, u16), all_day: bool) -> WelfareCalendarEvent {
    WelfareCalendarEvent {
        name: name.into(),
        place: "杭州城".into(),
        weekday,
        start_minute: start.0 * 60 + start.1,
        end_minute: end.0 * 60 + end.1,
        all_day,
    }
}

fn schedule() -> Vec<WelfareCalendarEvent> {
    vec![
        event("七星洞二层", 0, (0, 0), (24, 0), true),
        event("小金猪·灵鼠", 0, (8, 0), (12, 0), false),
        event("怪物攻城", 7, (9, 0), (11, 0), false),
        event("五行妖王", 0, (12, 0), (13, 0), false),
        event("试炼幻境", 0, (12, 0), (13, 0), false),
        event("万邪岭除邪", 0, (20, 0), (22, 0), false),
    ]
}

#[test]
fn same_hours_share_one_slot_and_all_day_comes_first() {
    // Arrange
    let rows = schedule();

    // Act
    let calendar = week_calendar(&rows, 3, 10 * 60, 0);

    // Assert
    let hours: Vec<&str> = calendar.slots.iter().map(|s| s.hours.as_str()).collect();
    assert_eq!(hours, ["全天", "08:00-12:00", "12:00-13:00", "20:00-22:00"]);
    assert_eq!(calendar.slots[2].names, ["五行妖王", "试炼幻境"]);
    assert_eq!(calendar.day, 3);
    assert!(calendar.days[2].today && calendar.days[2].selected);
    assert_eq!(calendar.days[6].events, 6, "Sunday also has 怪物攻城");
}

#[test]
fn the_next_slot_today_is_highlighted() {
    // Arrange
    let rows = schedule();

    // Act
    let calendar = week_calendar(&rows, 3, 13 * 60 + 30, 0);

    // Assert
    let statuses: Vec<SlotStatus> = calendar.slots.iter().map(|s| s.status).collect();
    assert_eq!(statuses, [SlotStatus::Running, SlotStatus::Ended, SlotStatus::Ended, SlotStatus::Next]);
    assert_eq!(calendar.banner, "下一场：今天 20:00 万邪岭除邪（还有6小时30分）");
}

#[test]
fn after_the_last_event_the_banner_names_tomorrows_first() {
    // Arrange
    let rows = schedule();

    // Act
    let calendar = week_calendar(&rows, 6, 23 * 60, 0);

    // Assert
    assert_eq!(calendar.banner, "下一场：周日 08:00 小金猪·灵鼠（还有9小时）");
    assert!(calendar.slots.iter().all(|s| s.status != SlotStatus::Next));
}

#[test]
fn a_running_event_fills_the_banner_and_another_day_has_no_status() {
    // Arrange
    let rows = schedule();

    // Act
    let today = week_calendar(&rows, 7, 9 * 60 + 30, 0);
    let monday = week_calendar(&rows, 7, 9 * 60 + 30, 1);

    // Assert
    assert_eq!(today.banner, "正在进行：小金猪·灵鼠、怪物攻城");
    assert!(today.slots.iter().any(|s| s.weekly && s.names == ["怪物攻城"]));
    assert_eq!(monday.day, 1);
    assert!(monday.slots.iter().all(|s| s.status == SlotStatus::OtherDay));
    assert!(!monday.slots.iter().any(|s| s.names.contains(&"怪物攻城".to_owned())));
}

#[test]
fn every_explainer_page_has_a_lead_and_lines() {
    // Arrange
    let pages = topics();

    // Act
    let ids: Vec<&str> = pages.iter().map(|t| t.id).collect();

    // Assert
    assert_eq!(ids, ["claim", "enhance", "aptitude", "starter-pet"]);
    assert!(pages.iter().all(|t| !t.lead.is_empty() && t.lines.len() >= 3));
    assert!(pages[3].lead.contains("+5"));
}

#[test]
fn a_server_that_pays_nothing_offline_shows_no_offline_card() {
    // Arrange
    let mut model = UiModel::default();
    model.assistant.tasks.afk = Some(afk(Vec::new()));

    // Act
    let view = project(&model, &WorldSnapshot::default(), &[]);

    // Assert
    assert!(view.cards.iter().all(|card| card.id != "offline"));
}

#[test]
fn offline_afk_is_a_switch_outside_the_done_count() {
    // Arrange
    let mut model = UiModel::default();
    let mut world = WorldSnapshot::default();
    model.assistant.tasks.afk = Some(AfkStatus { offline_percent: 25, ..afk(Vec::new()) });

    // Act
    let view = project(&model, &world, &[]);
    let offline = card(&view, "offline");
    let action = offline.action.clone().unwrap();
    let out = crate::dispatch_with_world(&mut model, UiEvent::DailyPanel(DailyEvent::Act(action)), &mut world);

    // Assert
    assert_eq!((offline.status_label(), offline.action_label()), ("已关闭", Some("开启")));
    assert_eq!(view.summary.total, view.cards.len() - 1);
    assert_eq!(out, vec![ServerAction::Afk(AfkRequest::offline(true))]);
}

#[test]
fn a_panel_closed_by_the_window_manager_stops_waiting() {
    // Arrange
    let mut model = UiModel::default();
    let mut world = WorldSnapshot::default();
    crate::dispatch_with_world(&mut model, UiEvent::DailyPanel(DailyEvent::Open(DailyTab::Today)), &mut world);

    // Act
    crate::dispatch_with_world(&mut model, UiEvent::CloseWindow(WindowId::DailyPanel), &mut world);

    // Assert
    assert_eq!(world.daily_offers.pending, Pending::Idle);
}

#[test]
fn a_refused_request_ends_the_accept_run() {
    // Arrange
    let mut model = UiModel::default();
    let mut world = WorldSnapshot::default();
    crate::dispatch_with_world(&mut model, UiEvent::DailyPanel(DailyEvent::Open(DailyTab::Today)), &mut world);
    crate::dispatch_with_world(&mut model, UiEvent::DailyPanel(DailyEvent::AcceptAll), &mut world);
    let refused = WelfareStatus { result: 8, message: "死亡状态不能打开活动。".into(), ..welfare(0, true) };

    // Act
    let event = crate::activity_hub::ActivityHubEvent::WelfareStatus(Box::new(refused));
    crate::dispatch_with_world(&mut model, UiEvent::ActivityHub(event), &mut world);

    // Assert
    assert_eq!(world.daily_offers.pending, Pending::Idle);
    assert!(!project(&model, &world, &[]).busy);
}
