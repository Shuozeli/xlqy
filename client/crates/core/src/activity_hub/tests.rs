use super::*;
use crate::activity_shortcuts::ActivityShortcut;
use crate::afk::{AfkAction, AfkCommission, AfkRequest, AfkStatus};
use crate::event::{ServerAction, UiEvent};
use crate::model::{UiModel, WindowId};
use crate::reduce::reduce;
use crate::view::build_view;
use crate::welfare::{
    WelfareAction, WelfareCalendarEvent, WelfareChest, WelfareStatus, WelfareTrialInfo,
    WelfareWeeklyChest,
};
use crate::world::{Quest, QuestObj, WorldSnapshot};

fn sample_model_and_world() -> (UiModel, WorldSnapshot) {
    let mut model = UiModel::default();
    model.activity_hub.clock_override = Some((19, 15, false));
    model.activity_hub.welfare = Some(WelfareStatus {
        points: 65,
        points_cap: 100,
        chests: vec![
            WelfareChest {
                tier: 0,
                points_required: 20,
                claimed: true,
                claimable: false,
                contents: "铜钱×20000、元神×20".into(),
            },
            WelfareChest {
                tier: 2,
                points_required: 60,
                claimed: false,
                claimable: true,
                contents: "洗练石×1、元神×50".into(),
            },
        ],
        signed_today: false,
        sign_month_days: 30,
        sign_today: 21,
        week_points: 320,
        weekly_chests: vec![WelfareWeeklyChest {
            tier: 0,
            points_required: 300,
            claimed: false,
            claimable: true,
            contents: "元宝×30、强化宝石×2".into(),
        }],
        calendar: vec![
            WelfareCalendarEvent {
                name: "五毒虫王".into(),
                place: "仙霞岭".into(),
                weekday: 0,
                start_minute: 19 * 60,
                end_minute: 19 * 60 + 55,
                all_day: false,
            },
            WelfareCalendarEvent {
                name: "万邪岭除邪".into(),
                place: "万邪岭".into(),
                weekday: 0,
                start_minute: 20 * 60,
                end_minute: 22 * 60,
                all_day: false,
            },
        ],
        ..WelfareStatus::default()
    });
    model.assistant.tasks.afk = Some(AfkStatus {
        cycle_done_today: 4,
        cycle_max: 10,
        commissions: vec![
            AfkCommission {
                kind: 0,
                target: "毒蟾蜍".into(),
                map: "太湖".into(),
                required: 40,
                progress: 26,
                accepted: true,
                completed: false,
                reward: "元神×60、铜钱×20000".into(),
            },
            AfkCommission {
                kind: 0,
                target: "竹叶青".into(),
                map: "武夷山".into(),
                required: 40,
                progress: 0,
                accepted: false,
                completed: false,
                reward: "元神×60、铜钱×20000".into(),
            },
        ],
        ..AfkStatus::default()
    });
    let world = WorldSnapshot {
        quests: vec![
            Quest {
                id: "main/story_01".into(),
                title: "初入杭州".into(),
                status: "进行中".into(),
                activity: false,
                ..Quest::default()
            },
            Quest {
                id: "activity:daily/tower".into(),
                revision: 7,
                title: "通天塔挑战".into(),
                status: "进行中".into(),
                location: "杭州城".into(),
                reward_text: "元神×30、铜钱×10000".into(),
                activity: true,
                objectives: vec![QuestObj {
                    kind: "scripted".into(),
                    target: "通天塔".into(),
                    progress: 0,
                    required: 1,
                    complete: false,
                }],
                ..Quest::default()
            },
        ],
        ..WorldSnapshot::default()
    };
    (model, world)
}

#[test]
fn clicking_shortcut_opens_standalone_activity_hub_and_refreshes_status() {
    let mut model = UiModel::default();

    let actions = reduce(&mut model, UiEvent::ActivityShortcut(ActivityShortcut::Welfare));

    assert!(model.is_open(WindowId::ActivityHub));
    assert_eq!(model.activity_hub.active_tab, ActivityTab::Welfare);
    assert_eq!(
        actions,
        vec![
            ServerAction::Welfare(WelfareAction::Status),
            ServerAction::Afk(AfkRequest::new(AfkAction::Status)),
        ]
    );
}

#[test]
fn normal_task_window_excludes_custom_activity_quests() {
    let (mut model, world) = sample_model_and_world();
    reduce(&mut model, UiEvent::OpenWindow(WindowId::Task));

    let view = build_view(&model, &world);
    let task_view = view.task.expect("normal task view");

    assert_eq!(task_view.quests.len(), 1);
    assert_eq!(task_view.quests[0].title, "初入杭州");
}

#[test]
fn floating_daily_tracker_shows_only_custom_daily_items() {
    let (model, world) = sample_model_and_world();

    let tracker = project_tracker(&model, &world);

    assert_eq!(tracker.points, 65);
    assert_eq!(tracker.claimable_chests, 1);
    assert_eq!(tracker.unaccepted_commissions, 1);
    assert_eq!(tracker.rows.len(), 2);
    assert_eq!(tracker.rows[0].title, "毒蟾蜍");
    assert_eq!(tracker.rows[1].title, "通天塔挑战");
}

#[test]
fn shortcut_badges_aggregate_live_actionable_counts() {
    let (model, world) = sample_model_and_world();

    let b = badges(&model, &world);

    assert_eq!(b.count_for(ActivityShortcut::Daily), 2);
    assert_eq!(b.count_for(ActivityShortcut::Welfare), 2);
    assert_eq!(b.count_for(ActivityShortcut::Weekly), 1);
    assert_eq!(b.count_for(ActivityShortcut::Dungeon), 1);
    assert_eq!(b.count_for(ActivityShortcut::Calendar), 1);
}

#[test]
fn hub_actions_emit_typed_welfare_and_afk_server_actions() {
    let (mut model, _world) = sample_model_and_world();

    assert_eq!(
        reduce(&mut model, UiEvent::ActivityHub(ActivityHubEvent::ClaimChest(2))),
        vec![ServerAction::Welfare(WelfareAction::ClaimChest(2))]
    );
    assert_eq!(
        reduce(&mut model, UiEvent::ActivityHub(ActivityHubEvent::SignIn)),
        vec![ServerAction::Welfare(WelfareAction::SignIn)]
    );
}

#[test]
fn giving_an_activity_quest_up_asks_first() {
    // Arrange
    let (mut model, _world) = sample_model_and_world();
    let abandon = || {
        UiEvent::ActivityHub(ActivityHubEvent::AbandonActivity {
            task_id: "activity:daily/tower".into(),
            revision: 7,
        })
    };
    // Act
    let asked = reduce(&mut model, abandon());
    let refused = reduce(&mut model, UiEvent::ModalCancel);
    reduce(&mut model, abandon());
    let confirmed = reduce(&mut model, UiEvent::ModalConfirm);
    // Assert
    assert!(asked.is_empty() && refused.is_empty());
    assert_eq!(
        confirmed,
        vec![ServerAction::act("abandon_task", "activity:daily/tower", 7)]
    );
    assert!(model.modal.is_none());
}

#[test]
fn guide_tab_is_last_and_lists_the_beginner_guide_first() {
    // Arrange
    let tabs = ActivityTab::ALL;

    // Act
    let entries = guide_entries();

    // Assert
    assert_eq!(tabs.last(), Some(&ActivityTab::Guide));
    assert_eq!(ActivityTab::Guide.label(), "玩法介绍");
    let titles: Vec<&str> = entries.iter().map(|entry| entry.title).collect();
    assert_eq!(
        titles,
        [
            "新手入门",
            "日常活动",
            "限时活动",
            "装备增强",
            "宝石镶嵌",
            "宝箱与钥匙",
            "宠物与坐骑",
            "升级与飞升",
            "组队与PK",
        ]
    );
    assert!(entries.iter().all(|entry| !entry.sections.is_empty()
        && entry.sections.iter().all(|section| !section.lines.is_empty())));
    let mut ids: Vec<&str> = entries.iter().map(|entry| entry.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), entries.len(), "guide ids must be unique");
}

#[test]
fn selecting_a_guide_entry_resets_its_page_without_a_server_request() {
    // Arrange
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::ActivityHub(ActivityHubEvent::SelectTab(ActivityTab::Guide)));
    let page_actions = reduce(&mut model, UiEvent::ActivityHub(ActivityHubEvent::SelectGuidePage(2)));

    // Act
    let entry_actions = reduce(&mut model, UiEvent::ActivityHub(ActivityHubEvent::SelectGuideEntry(3)));

    // Assert
    assert!(page_actions.is_empty() && entry_actions.is_empty());
    assert_eq!(model.activity_hub.guide_entry, 3);
    assert_eq!(model.activity_hub.guide_page, 0);
    let hub = build_view(&model, &WorldSnapshot::default())
        .activity_hub
        .expect("activity hub view");
    assert_eq!((hub.guide_entry, hub.guide_page), (3, 0));
}

#[test]
fn selecting_a_guide_entry_is_local_and_clamped() {
    // Arrange
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::ActivityHub(ActivityHubEvent::SelectTab(ActivityTab::Guide)));

    // Act
    let actions = reduce(&mut model, UiEvent::ActivityHub(ActivityHubEvent::SelectGuideEntry(9)));

    // Assert
    assert!(actions.is_empty());
    let last = guide_entries().len() - 1;
    assert_eq!(usize::from(model.activity_hub.guide_entry), last);
    let view = build_view(&model, &WorldSnapshot::default());
    let hub = view.activity_hub.expect("activity hub view");
    assert_eq!(hub.active_tab, ActivityTab::Guide);
    assert_eq!(hub.guide_entry, last);
}

#[test]
fn calendar_lists_the_server_rows_at_the_server_clock() {
    // Arrange
    let (mut model, world) = sample_model_and_world();
    model.activity_hub.clock_override = None;
    let welfare = model.activity_hub.welfare.as_mut().expect("welfare");
    welfare.calendar.push(WelfareCalendarEvent {
        name: "七星洞二层".into(),
        place: "七星洞二层".into(),
        weekday: 0,
        start_minute: 0,
        end_minute: 1440,
        all_day: true,
    });
    welfare.calendar.push(WelfareCalendarEvent {
        name: "怪物攻城".into(),
        place: "杭州城".into(),
        weekday: 7,
        start_minute: 9 * 60,
        end_minute: 11 * 60,
        all_day: false,
    });
    welfare.calendar_weekday = 3;
    welfare.calendar_minute = 20 * 60 + 30;

    // Act
    let view = project_hub(&model, &world);

    // Assert
    let rows: Vec<_> = view
        .calendar
        .iter()
        .map(|entry| (entry.name.as_str(), entry.hours.as_str(), entry.status))
        .collect();
    assert_eq!(
        rows,
        [
            ("五毒虫王", "19:00-19:55", CalendarStatus::Ended),
            ("万邪岭除邪", "20:00-22:00", CalendarStatus::Running),
            ("七星洞二层", "全天开放", CalendarStatus::Running),
            ("怪物攻城", "09:00-11:00", CalendarStatus::SundayOnly),
        ]
    );
}

#[test]
fn calendar_is_empty_before_the_first_status() {
    // Arrange
    let model = UiModel::default();

    // Act
    let view = project_hub(&model, &WorldSnapshot::default());

    // Assert
    assert!(view.calendar.is_empty());
}

#[test]
fn entering_a_trial_carries_the_selected_difficulty_to_the_server() {
    // Arrange
    let (mut model, _world) = sample_model_and_world();
    model.activity_hub.welfare.as_mut().expect("welfare").trials = vec![
        WelfareTrialInfo {
            id: "beast_valley".into(),
            ..WelfareTrialInfo::default()
        },
        WelfareTrialInfo {
            id: "wind_terrace".into(),
            ..WelfareTrialInfo::default()
        },
    ];
    reduce(
        &mut model,
        UiEvent::ActivityHub(ActivityHubEvent::SelectTrialDifficulty {
            trial_index: 1,
            difficulty: 2,
        }),
    );

    // Act
    let actions = reduce(&mut model, UiEvent::ActivityHub(ActivityHubEvent::EnterTrial(1)));

    // Assert
    assert_eq!(
        actions,
        vec![ServerAction::Welfare(WelfareAction::OpenAmbassador(
            "trial:wind_terrace:2".into()
        ))]
    );
}

#[test]
fn only_what_the_server_lets_go_can_be_given_up() {
    for (task_id, expected) in [
        ("activity:daily/tower", false),
        ("activity:weekly/active", false),
        ("activity:commission/1", true),
        ("主线/初入仙途", true),
    ] {
        // Act
        let allowed = crate::can_give_up(task_id);

        // Assert
        assert_eq!(allowed, expected, "{task_id}");
    }
}

#[test]
fn the_tracker_has_room_for_the_two_latest_quests_above_the_daily_goals() {
    // Arrange
    let (model, mut world) = sample_model_and_world();
    for npc in ["严老汉", "欧冶子", "马致远"] {
        world.quests.push(Quest {
            id: npc.into(),
            title: npc.into(),
            status: "进行中".into(),
            npc: npc.into(),
            ..Quest::default()
        });
    }

    // Act
    let tracker = project_tracker(&model, &world);

    // Assert
    let titles: Vec<_> = tracker.quests.iter().map(|quest| quest.title.as_str()).collect();
    assert_eq!(titles, ["马致远", "欧冶子"]);
    assert_eq!(tracker.rows.len(), 2);
}
