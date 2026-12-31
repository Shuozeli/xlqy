//! XLQY Semantic Test DSL contracts (`xlqy_testkit`) for the modernized minimap
//! activity shortcuts, floating daily tracker, and standalone Activity Hub.
//!
//! Per `docs/semantic-test-dsl-design.md`:
//! - Contracts are typed Rust DSL declarations (`ScenarioPlan`, `UiContract`,
//!   `ContractSet`, `SemanticFrame`) evaluated against real resolved
//!   `UiRenderTree` traces — producing structured field-level diffs.
//! - Screenshots / GIFs live in `snapshot_tests.rs` strictly as human review
//!   evidence, never as the test oracle.

use xlqy_core::activity_hub::{ActivityHubEvent, ActivityTab};
use xlqy_core::activity_shortcuts::ActivityShortcut;
use xlqy_core::afk::{AfkAction, AfkRequest};
use xlqy_core::welfare::WelfareAction;
use xlqy_core::{build_view, reduce, ServerAction, UiEvent, WindowId};
use xlqy_testkit::{
    always, at_start, at_time, compare_ui_tree, during_times, every, logical_ms, logical_time_ms,
    render_first_difference_html, scenario, ui_coverage, ui_node, Category, ContractProvenance,
    ContractSet, DiffKind, FixtureProvenance, FixtureSpec, LogicalRect, SemanticFrame,
    StateProvenance, TestCommand, TestLayer, TraceEvent, UiCommand, UiContract, UiDiffKind,
    UiNodeContract, UiNodeKind, UiObservationPolicy, UiPaintTrace, UiRenderNode, UiRenderTree,
};

use super::snapshot_tests::{
    assert_no_hud_overlaps, click_node, demo_fixture, draw_full_demo_scene, EguiSoftwareRenderer,
};

fn text_paint(value: &str, role: &str, font_size_centi: i32, color: &str) -> Vec<UiPaintTrace> {
    vec![UiPaintTrace::Text {
        value: value.into(),
        role: role.into(),
        font_size_centi,
        color: color.into(),
    }]
}

fn button_contract(
    id: &str,
    parent: &str,
    rect: (f32, f32, f32, f32),
    label: &str,
    role: &str,
    font_size_centi: i32,
    color: &str,
) -> UiNodeContract {
    let mut node = UiNodeContract::layout(
        id,
        ContractProvenance::ApprovedExtension,
        parent,
        UiNodeKind::Button,
        LogicalRect::from_f32(rect.0, rect.1, rect.2, rect.3),
    );
    node.paint = Some(text_paint(label, role, font_size_centi, color));
    node.interaction = Some("typed_ui_event".into());
    node
}

fn hud_base_nodes() -> Vec<UiNodeContract> {
    let mut nodes = vec![
        UiNodeContract::layout(
            "hud.activity-shortcuts",
            ContractProvenance::ApprovedExtension,
            "ui.screen-tree",
            UiNodeKind::Container,
            LogicalRect::from_f32(570.0, 19.0, 68.0, 118.0),
        ),
        UiNodeContract::layout(
            "hud.daily-tracker",
            ContractProvenance::ApprovedExtension,
            "ui.screen-tree",
            UiNodeKind::Container,
            LogicalRect::from_f32(630.0, 141.0, 166.0, 168.0),
        ),
        button_contract(
            "hud.daily-tracker.toggle",
            "hud.daily-tracker",
            (632.0, 142.0, 82.0, 22.0),
            "任务追踪",
            "hud.daily-tracker.title",
            1050,
            "text",
        ),
        button_contract(
            "hud.daily-tracker.claim",
            "hud.daily-tracker",
            (736.0, 280.0, 54.0, 19.0),
            "领宝箱(1)",
            "hud.daily-tracker.claim",
            940,
            "text",
        ),
    ];

    for (idx, (id, label)) in [
        ("activity", "活动"),
        ("daily", "每日"),
        ("welfare", "福利"),
        ("weekly", "周常"),
        ("dungeon", "副本"),
        ("calendar", "日历"),
    ]
    .into_iter()
    .enumerate()
    {
        nodes.push(button_contract(
            &format!("hud.activity-shortcuts.{id}"),
            "hud.activity-shortcuts",
            (570.0, 19.0 + idx as f32 * 20.0, 68.0, 18.0),
            label,
            "hud.activity-shortcut.label",
            1020,
            "ui.text",
        ));
    }

    for (idx, text) in [
        "[委托] 毒蟾蜍 26/40",
        "[委托] 三级药草 完成",
        "[活动] 通天塔挑战 0/1",
    ]
    .into_iter()
    .enumerate()
    {
        let mut row = UiNodeContract::layout(
            format!("hud.daily-tracker.row.{idx}"),
            ContractProvenance::ApprovedExtension,
            "hud.daily-tracker",
            UiNodeKind::Text,
            LogicalRect::from_f32(636.0, 167.0 + idx as f32 * 30.0, 154.0, 26.0),
        );
        row.paint = Some(text_paint(text, "hud.daily-tracker.row", 940, "text"));
        nodes.push(row);
    }

    nodes
}

fn hub_shell_nodes() -> Vec<UiNodeContract> {
    let mut nodes = vec![
        UiNodeContract::layout(
            "window.ActivityHub",
            ContractProvenance::ApprovedExtension,
            "ui.screen-tree",
            UiNodeKind::Window,
            LogicalRect::from_f32(16.0, 52.0, 548.0, 434.0),
        ),
        button_contract(
            "activity-hub.close",
            "window.ActivityHub",
            (530.0, 66.0, 22.0, 22.0),
            "×",
            "activity-hub.close",
            1200,
            "text",
        ),
        button_contract(
            "window.ActivityHub.guide",
            "window.ActivityHub",
            (125.0, 64.0, 14.0, 14.0),
            "?",
            "guide",
            960,
            "#f6d58a",
        ),
    ];

    let slot_w = (520.0 - 5.0) / 6.0;
    for (idx, (id, label)) in [
        ("daily", "今日日常"),
        ("welfare", "福利签到"),
        ("weekly", "周常赛季"),
        ("dungeon", "试炼副本"),
        ("calendar", "活动日历"),
        ("guide", "玩法介绍"),
    ]
    .into_iter()
    .enumerate()
    {
        nodes.push(button_contract(
            &format!("activity-hub.tab.{id}"),
            "window.ActivityHub",
            (32.5 + idx as f32 * slot_w, 102.5, slot_w, 23.0),
            label,
            "activity-hub.tab",
            1100,
            "text",
        ));
    }
    nodes
}

fn build_contract(id: &str, extra_nodes: Vec<UiNodeContract>) -> UiContract {
    let mut nodes = hud_base_nodes();
    nodes.extend(extra_nodes);
    UiContract {
        id: id.into(),
        logical_size: [800, 600],
        scope_prefixes: vec![
            "hud.activity-shortcuts".into(),
            "hud.daily-tracker".into(),
            "window.ActivityHub".into(),
            "activity-hub.".into(),
        ],
        reject_unexpected_nodes: true,
        observation_policy: UiObservationPolicy {
            reject_invalid_ownership: true,
            ..UiObservationPolicy::default()
        },
        nodes,
    }
}

fn daily_tab_nodes() -> Vec<UiNodeContract> {
    let mut nodes = hub_shell_nodes();
    let chest_w = (420.0 - 24.0) / 5.0;
    for (idx, label) in [
        "20点 已领",
        "40点 已领",
        "60点 领取",
        "80点 未达",
        "100点 未达",
    ]
    .into_iter()
    .enumerate()
    {
        nodes.push(button_contract(
            &format!("activity-hub.daily.chest.{idx}"),
            "activity-hub.daily",
            (118.0 + idx as f32 * (chest_w + 6.0), 176.0, chest_w, 48.0),
            label,
            "activity-hub.chest",
            1050,
            "text",
        ));
    }
    nodes.extend([
        button_contract(
            "activity-hub.daily.accept-commissions",
            "activity-hub.daily",
            (454.0, 240.0, 96.0, 20.0),
            "选每日任务",
            "activity-hub.action",
            1020,
            "text",
        ),
        button_contract(
            "activity-hub.daily.commission.1.accept",
            "activity-hub.daily",
            (216.0, 341.0, 148.0, 22.0),
            "选这个",
            "activity-hub.action",
            1020,
            "text",
        ),
        button_contract(
            "activity-hub.daily.more-offers",
            "activity-hub.daily",
            (263.6, 385.0, 58.0, 18.0),
            "专项大厅",
            "activity-hub.action",
            1020,
            "text",
        ),
        {
            let mut node = UiNodeContract::layout(
                "activity-hub.daily.track-rule",
                ContractProvenance::ApprovedExtension,
                "activity-hub.daily",
                UiNodeKind::Text,
                LogicalRect::from_f32(349.6, 446.0, 190.4, 22.0),
            );
            node.paint = Some(text_paint(
                "华东/秘境可挂机 · 华中手打",
                "activity-hub.track-rule",
                980,
                "text",
            ));
            node
        },
    ]);
    nodes
}

fn welfare_tab_nodes() -> Vec<UiNodeContract> {
    let mut nodes = hub_shell_nodes();
    nodes.extend([
        button_contract(
            "activity-hub.welfare.sign-in",
            "activity-hub.daily",
            (440.0, 151.0, 96.0, 26.0),
            "立即签到",
            "activity-hub.action",
            1020,
            "text",
        ),
        button_contract(
            "activity-hub.welfare.day.21",
            "activity-hub.welfare",
            (47.0, 372.0, 43.2, 36.0),
            "21",
            "activity-hub.sign-day",
            1100,
            "text",
        ),
    ]);
    nodes
}

fn weekly_tab_nodes() -> Vec<UiNodeContract> {
    let mut nodes = hub_shell_nodes();
    let cw = (520.0 - 28.0 - 16.0) / 3.0;
    for (idx, label) in ["300 领取", "500 未达到", "700 未达到"]
        .into_iter()
        .enumerate()
    {
        nodes.push(button_contract(
            &format!("activity-hub.weekly.chest.{idx}"),
            "activity-hub.weekly",
            (44.0 + idx as f32 * (cw + 8.0), 178.0, cw, 52.0),
            label,
            "activity-hub.weekly-chest",
            1050,
            "text",
        ));
    }
    nodes.extend([
        button_contract(
            "activity-hub.weekly.season-claim-all",
            "activity-hub.daily",
            (440.0, 255.0, 96.0, 22.0),
            "一键领取(2)",
            "activity-hub.action",
            1020,
            "text",
        ),
        button_contract(
            "activity-hub.weekly.ach.0",
            "activity-hub.daily",
            (484.0, 387.0, 52.0, 19.0),
            "领取",
            "activity-hub.action",
            1020,
            "text",
        ),
    ]);
    nodes
}

fn dungeon_tab_nodes() -> Vec<UiNodeContract> {
    let mut nodes = hub_shell_nodes();
    nodes.extend([
        button_contract(
            "activity-hub.dungeon.tower-enter",
            "activity-hub.daily",
            (432.0, 154.0, 104.0, 24.0),
            "入塔 / 扫荡",
            "activity-hub.action",
            1020,
            "text",
        ),
        button_contract(
            "activity-hub.dungeon.spirit",
            "activity-hub.daily",
            (432.0, 186.0, 104.0, 24.0),
            "灵兽使者兑换",
            "activity-hub.action",
            1020,
            "text",
        ),
    ]);
    let tw = (520.0 - 10.0) / 2.0;
    let dw = (tw - 28.0) / 3.0;
    for idx in 0..2 {
        let tx = 30.0 + idx as f32 * (tw + 10.0);
        for (di, dlabel) in ["普通", "困难", "噩梦"].into_iter().enumerate() {
            nodes.push(button_contract(
                &format!("activity-hub.dungeon.trial.{idx}.diff.{di}"),
                "activity-hub.daily",
                (tx + 14.0 + di as f32 * dw, 290.0, dw, 22.0),
                dlabel,
                "activity-hub.action",
                980,
                "text",
            ));
        }
        nodes.push(button_contract(
            &format!("activity-hub.dungeon.trial.{idx}.enter"),
            "activity-hub.daily",
            (tx + 12.0, 360.0, tw - 24.0, 24.0),
            "进入挑战（普通）",
            "activity-hub.action",
            1020,
            "text",
        ));
    }
    nodes
}

fn render_settled(
    model: &xlqy_core::UiModel,
    world: &xlqy_core::world::WorldSnapshot,
) -> UiRenderTree {
    let mut renderer = EguiSoftwareRenderer::new();
    let _ = renderer.render_frame(Vec::new(), None, |ctx, plane, ev, tr| {
        draw_full_demo_scene(ctx, plane, model, world, 1.25, ev, tr);
    });
    let (_, trace, _) = renderer.render_frame(Vec::new(), None, |ctx, plane, ev, tr| {
        draw_full_demo_scene(ctx, plane, model, world, 1.25, ev, tr);
    });
    trace
}

/// 1. Strongly-typed `xlqy_testkit::UiContract` verification across HUD idle
///    and all 5 ActivityHub tabs with `reject_unexpected_nodes: true` and 1px
///    rounding tolerance (`100` centipixels).
#[test]
fn dsl_ui_contracts_verify_hud_and_all_five_tabs_with_reject_unexpected_nodes() {
    let cases: [(&str, Option<ActivityTab>, Vec<UiNodeContract>); 6] = [
        ("activity-hub/hud-idle", None, Vec::new()),
        ("activity-hub/tab-daily", Some(ActivityTab::Daily), daily_tab_nodes()),
        ("activity-hub/tab-welfare", Some(ActivityTab::Welfare), welfare_tab_nodes()),
        ("activity-hub/tab-weekly", Some(ActivityTab::Weekly), weekly_tab_nodes()),
        ("activity-hub/tab-dungeon", Some(ActivityTab::Dungeon), dungeon_tab_nodes()),
        ("activity-hub/tab-calendar", Some(ActivityTab::Calendar), hub_shell_nodes()),
    ];

    for (contract_id, maybe_tab, extra_nodes) in cases {
        let (mut model, world) = demo_fixture();
        if let Some(tab) = maybe_tab {
            let _ = reduce(&mut model, UiEvent::ActivityHub(ActivityHubEvent::SelectTab(tab)));
        }
        let actual = render_settled(&model, &world);
        assert_no_hud_overlaps(&actual, contract_id);

        let contract = build_contract(contract_id, extra_nodes);
        let report = compare_ui_tree(&contract, &actual, 100);
        assert!(
            report.passed,
            "DSL UiContract `{contract_id}` failed with {} diffs:\n{:#?}",
            report.diffs.len(),
            report.diffs
        );
        assert_eq!(report.expected_nodes, report.actual_nodes_in_scope);
    }
}

/// 2. Full `xlqy_testkit` ScenarioPlan + SemanticFrame Timeline + Temporal
///    ContractSet DSL verifying the complete daily-activity lifecycle and
///    strict isolation from normal `WindowId::Task` quests.
#[test]
fn dsl_scenario_plan_and_temporal_contracts_verify_full_daily_lifecycle() {
    const SCENARIO_ID: &str = "activity-hub/daily-lifecycle-and-task-isolation";

    let plan = scenario(SCENARIO_ID)
        .category(Category::Task)
        .layer(TestLayer::Component)
        .fixture(FixtureSpec::new(
            "hangzhou-daily-activity-fixture",
            FixtureProvenance::PureModel,
        ))
        .observe(every(logical_ms(100)).during(logical_ms(600)))
        .when(
            "open-welfare",
            at_start(),
            TestCommand::Ui(UiCommand::ClickActivityShortcut("welfare".into())),
        )
        .after(
            "sign-in",
            "open-welfare",
            TestCommand::Ui(UiCommand::DailySignIn),
        )
        .after(
            "tab-weekly",
            "sign-in",
            TestCommand::Ui(UiCommand::SelectActivityTab("weekly".into())),
        )
        .after(
            "claim-weekly-300",
            "tab-weekly",
            TestCommand::Ui(UiCommand::ClaimWeeklyChest(0)),
        )
        .after(
            "tab-dungeon",
            "claim-weekly-300",
            TestCommand::Ui(UiCommand::SelectActivityTab("dungeon".into())),
        )
        .after(
            "select-nightmare",
            "tab-dungeon",
            TestCommand::Ui(UiCommand::SelectTrialDifficulty {
                trial_index: 0,
                difficulty: 2,
            }),
        )
        .after(
            "close-hub",
            "select-nightmare",
            TestCommand::CloseWindow(WindowId::ActivityHub),
        )
        .build()
        .expect("DSL ScenarioPlan must validate cleanly");
    assert_eq!(plan.steps().len(), 7);

    // Execute every typed PlanStep against the real egui UI & xlqy_core reducer,
    // recording deterministic SemanticFrames at t = 0..=700ms.
    let mut renderer = EguiSoftwareRenderer::new();
    let (mut model, mut world) = demo_fixture();

    // Verify normal Task window strictly excludes `activity: true` quests
    reduce(&mut model, UiEvent::OpenWindow(WindowId::Task));
    let normal_tasks = build_view(&model, &world).task.expect("task view");
    assert_eq!(normal_tasks.quests.len(), 1);
    assert_eq!(normal_tasks.quests[0].title, "杭州城奇遇");
    reduce(&mut model, UiEvent::CloseWindow(WindowId::Task));

    let mut frames = Vec::new();
    let mut seq = 0u64;
    let capture = |renderer: &mut EguiSoftwareRenderer,
                   model: &xlqy_core::UiModel,
                   world: &xlqy_core::world::WorldSnapshot,
                   ms: u64,
                   seq: u64,
                   event_kind: &str| {
        let (_, tree, _) = renderer.render_frame(Vec::new(), None, |ctx, plane, ev, tr| {
            draw_full_demo_scene(ctx, plane, model, world, 1.25, ev, tr);
        });
        assert_no_hud_overlaps(&tree, event_kind);
        SemanticFrame::new(SCENARIO_ID, logical_time_ms(ms), seq + 1)
            .with_provenance(StateProvenance {
                client_apply_sequence: seq,
                view_revision: seq + 1,
                ..StateProvenance::default()
            })
            .with_event(TraceEvent {
                kind: event_kind.into(),
                sequence: Some(seq),
            })
            .with_ui_tree(tree)
    };

    // t = 0ms: idle HUD before first step
    let _ = renderer.render_frame(Vec::new(), None, |ctx, plane, ev, tr| {
        draw_full_demo_scene(ctx, plane, &model, &world, 1.25, ev, tr);
    });
    frames.push(capture(&mut renderer, &model, &world, 0, seq, "hud.idle"));

    for (step_idx, step) in plan.steps().iter().enumerate() {
        let target_node = match &step.command {
            TestCommand::Ui(UiCommand::ClickActivityShortcut(id)) => {
                format!("hud.activity-shortcuts.{id}")
            }
            TestCommand::Ui(UiCommand::SelectActivityTab(tab)) => {
                format!("activity-hub.tab.{tab}")
            }
            TestCommand::Ui(UiCommand::DailySignIn) => "activity-hub.welfare.sign-in".to_owned(),
            TestCommand::Ui(UiCommand::ClaimWeeklyChest(tier)) => {
                format!("activity-hub.weekly.chest.{tier}")
            }
            TestCommand::Ui(UiCommand::SelectTrialDifficulty {
                trial_index,
                difficulty,
            }) => format!("activity-hub.dungeon.trial.{trial_index}.diff.{difficulty}"),
            TestCommand::CloseWindow(WindowId::ActivityHub) => "activity-hub.close".to_owned(),
            other => panic!("unexpected plan command: {other:?}"),
        };

        let (_, emitted) = click_node(&mut renderer, &model, &world, &target_node);
        assert_eq!(emitted.len(), 1, "step {} emitted {:?}", step.id, emitted.len());
        let ev = emitted.into_iter().next().unwrap();
        let actions = reduce(&mut model, ev);

        // Verify typed protocol actions & simulate authoritative server ack
        match &step.command {
            TestCommand::Ui(UiCommand::ClickActivityShortcut(id)) if id == "welfare" => {
                assert_eq!(
                    actions,
                    vec![
                        ServerAction::Welfare(WelfareAction::Status),
                        ServerAction::Afk(AfkRequest::new(AfkAction::Status)),
                    ]
                );
            }
            TestCommand::Ui(UiCommand::DailySignIn) => {
                assert_eq!(actions, vec![ServerAction::Welfare(WelfareAction::SignIn)]);
                if let Some(w) = model.activity_hub.welfare.as_mut() {
                    w.signed_today = true;
                    w.sign_mask |= 1u32 << 20;
                }
            }
            TestCommand::Ui(UiCommand::ClaimWeeklyChest(0)) => {
                assert_eq!(actions, vec![ServerAction::Welfare(WelfareAction::ClaimWeekly(0))]);
                if let Some(w) = model.activity_hub.welfare.as_mut() {
                    w.weekly_chests[0].claimed = true;
                    w.weekly_chests[0].claimable = false;
                }
            }
            TestCommand::CloseWindow(WindowId::ActivityHub) => {
                assert!(!model.is_open(WindowId::ActivityHub));
                // Server pushes while the hub was open: the accepted 委托
                // was hunted to completion (by hand or the normal 仙侣助手).
                if let Some(afk) = model.assistant.tasks.afk.as_mut() {
                    afk.commissions[0].progress = 40;
                    afk.commissions[0].completed = true;
                }
                if let Some(w) = model.activity_hub.welfare.as_mut() {
                    w.points = 75;
                }
                world.quests[1].objectives[0].progress = 1;
                world.quests[1].objectives[0].complete = true;
                world.quests[1].status = "已完成".into();
            }
            _ => {}
        }

        seq += 1;
        let ms = (step_idx as u64 + 1) * 100;
        frames.push(capture(&mut renderer, &model, &world, ms, seq, &step.id));
    }

    SemanticFrame::validate_sequence(&frames).expect("valid monotonic semantic trace");

    let paint_sig = |value: &str, role: &str, size: i32, color: &str| {
        serde_json::to_string(&text_paint(value, role, size, color)).unwrap()
    };

    let result = ContractSet::new(SCENARIO_ID)
        // HUD shortcuts & tracker stay visible, stable, and interactive across the entire timeline
        .expect(always(), ui_node("hud.activity-shortcuts.daily").visible().eq(true))
        .expect(always(), ui_node("hud.activity-shortcuts.daily").rect().stable())
        .expect(
            always(),
            ui_node("hud.activity-shortcuts.daily")
                .interaction()
                .eq("typed_ui_event".to_owned()),
        )
        .expect(always(), ui_node("hud.daily-tracker").visible().eq(true))
        .expect(always(), ui_node("hud.daily-tracker").rect().stable())
        .expect(always(), ui_coverage().ownership_issues().eq(0))
        // While ActivityHub is open (t = 100ms..=600ms), window geometry stays locked
        .expect(
            during_times(logical_time_ms(100), logical_time_ms(600)),
            ui_node("window.ActivityHub")
                .rect()
                .eq("[16.00, 52.00, 548.00, 434.00]".to_owned()),
        )
        .expect(
            during_times(logical_time_ms(100), logical_time_ms(600)),
            ui_node("activity-hub.tab.daily").rect().stable(),
        )
        // t = 100ms (open-welfare): sign-in CTA and today's calendar day are visible
        .expect(
            at_time(logical_time_ms(100)),
            ui_node("activity-hub.welfare.sign-in")
                .paint_signature()
                .eq(paint_sig("立即签到", "activity-hub.action", 1020, "text")),
        )
        // t = 300ms (tab-weekly): 300点 weekly chest & season claim-all visible
        .expect(
            at_time(logical_time_ms(300)),
            ui_node("activity-hub.weekly.chest.0")
                .paint_signature()
                .eq(paint_sig("300 领取", "activity-hub.weekly-chest", 1050, "text")),
        )
        // t = 400ms (claim-weekly-300): 300点 weekly chest transitions to 已领
        .expect(
            at_time(logical_time_ms(400)),
            ui_node("activity-hub.weekly.chest.0")
                .paint_signature()
                .eq(paint_sig("300 已领", "activity-hub.weekly-chest", 1050, "text")),
        )
        // t = 600ms (select-nightmare): trial 0 enter CTA updates to 噩梦
        .expect(
            at_time(logical_time_ms(600)),
            ui_node("activity-hub.dungeon.trial.0.enter")
                .paint_signature()
                .eq(paint_sig("进入挑战（噩梦）", "activity-hub.action", 1020, "text")),
        )
        // t = 700ms (close-hub): tracker reflects updated live completion state
        .expect(
            at_time(logical_time_ms(700)),
            ui_node("hud.daily-tracker.row.0")
                .paint_signature()
                .eq(paint_sig("[委托] 毒蟾蜍 完成", "hud.daily-tracker.row", 940, "text")),
        )
        .expect(
            at_time(logical_time_ms(700)),
            ui_node("hud.daily-tracker.row.2")
                .paint_signature()
                .eq(paint_sig("[活动] 通天塔挑战 完成", "hud.daily-tracker.row", 940, "text")),
        )
        .evaluate(&frames);

    assert!(
        result.passed(),
        "DSL temporal ContractSet failed ({} diffs):\n{:#?}",
        result.diffs.len(),
        result.diffs
    );
    assert_eq!(result.frame_count, 8);
    assert_eq!(result.contract_count, 14);
}

/// 今日日常 and 活动日历 of the tab bar hand over to the 每日日常 panel.
#[test]
fn the_daily_and_calendar_tabs_open_the_daily_panel() {
    use xlqy_core::daily_panel::{DailyEvent, DailyTab};
    for (tab, panel) in [("daily", DailyTab::Today), ("calendar", DailyTab::Calendar)] {
        // Arrange
        let mut renderer = EguiSoftwareRenderer::new();
        let (mut model, world) = demo_fixture();
        reduce(&mut model, UiEvent::ActivityHub(ActivityHubEvent::SelectTab(ActivityTab::Weekly)));
        let _ = renderer.render_frame(Vec::new(), None, |ctx, plane, ev, tr| {
            draw_full_demo_scene(ctx, plane, &model, &world, 1.25, ev, tr);
        });

        // Act
        let (_, events) = click_node(&mut renderer, &model, &world, &format!("activity-hub.tab.{tab}"));

        // Assert
        assert!(matches!(
            events.as_slice(),
            [UiEvent::ActivityHub(ActivityHubEvent::Close), UiEvent::DailyPanel(DailyEvent::Open(open))]
                if *open == panel
        ));
    }
}

/// 3. Fail-closed proof: mutating geometry, injecting unexpected nodes, dropping
///    required nodes, or breaking semantic text MUST fail with exact structured
///    DSL diffs (`UiDiffKind`, `DiffKind`, and first-difference HTML report).
#[test]
fn dsl_contracts_fail_closed_and_render_structured_diffs() {
    let (mut model, world) = demo_fixture();
    let _ = reduce(&mut model, UiEvent::ActivityShortcut(ActivityShortcut::Daily));
    let clean_tree = render_settled(&model, &world);
    let contract = build_contract("activity-hub/tab-daily", daily_tab_nodes());
    assert!(compare_ui_tree(&contract, &clean_tree, 100).passed);

    // Mutation A: shift 60点 chest rect by +8px -> UiDiffKind::WrongValue on `rect`
    let mut shifted = clean_tree.clone();
    let chest = shifted
        .nodes
        .iter_mut()
        .find(|n| n.id == "activity-hub.daily.chest.2")
        .unwrap();
    chest.rect.as_mut().unwrap().x += 800;
    let rep_shift = compare_ui_tree(&contract, &shifted, 100);
    assert!(!rep_shift.passed);
    assert!(rep_shift.diffs.iter().any(|d| {
        d.node_id == "activity-hub.daily.chest.2"
            && d.path == "rect"
            && d.kind == UiDiffKind::WrongValue
    }));

    // Mutation B: inject an uncontracted node -> UiDiffKind::UnexpectedNode
    let mut rogue = clean_tree.clone();
    rogue.nodes.push(UiRenderNode {
        id: "activity-hub.unexpected.banner".into(),
        parent_id: Some("window.ActivityHub".into()),
        kind: UiNodeKind::Panel,
        rect: Some(LogicalRect::from_f32(40.0, 40.0, 100.0, 20.0)),
        clip_rect: None,
        declared_z: Some(100),
        computed_order: Some(99),
        trace_metadata_present: true,
        visible: true,
        paint: Vec::new(),
        interaction: None,
        components: Default::default(),
    });
    let rep_rogue = compare_ui_tree(&contract, &rogue, 100);
    assert!(!rep_rogue.passed);
    assert!(rep_rogue.diffs.iter().any(|d| {
        d.node_id == "activity-hub.unexpected.banner" && d.kind == UiDiffKind::UnexpectedNode
    }));

    // Mutation C: remove required node -> UiDiffKind::MissingNode
    let mut missing = clean_tree.clone();
    missing
        .nodes
        .retain(|n| n.id != "activity-hub.daily.chest.2");
    let rep_missing = compare_ui_tree(&contract, &missing, 100);
    assert!(!rep_missing.passed);
    assert!(rep_missing.diffs.iter().any(|d| {
        d.node_id == "activity-hub.daily.chest.2" && d.kind == UiDiffKind::MissingNode
    }));

    // Mutation D: Temporal ContractSet structured diff + HTML diff report
    let pass_frame =
        SemanticFrame::new("activity-hub/mutation", logical_time_ms(0), 1).with_ui_tree(clean_tree);
    let fail_frame =
        SemanticFrame::new("activity-hub/mutation", logical_time_ms(0), 1).with_ui_tree(shifted);
    let contracts = ContractSet::new("activity-hub/mutation").expect(
        at_time(logical_time_ms(0)),
        ui_node("activity-hub.daily.chest.2")
            .rect()
            .eq("[288.40, 176.00, 79.20, 48.00]".to_owned()),
    );
    let passing = contracts.evaluate(&[pass_frame]);
    let failing = contracts.evaluate(&[fail_frame]);
    assert!(passing.passed(), "expected passing diff report: {:?}", passing.diffs);
    assert!(!failing.passed());
    assert_eq!(failing.first_diff().unwrap().kind, DiffKind::WrongValue);

    let html = render_first_difference_html("ActivityHub DSL Diff", &passing, &failing);
    assert!(html.contains("ui.activity-hub.daily.chest.2.rect"));
    assert!(html.contains("EXPECTED FAIL"));
}

#[test]
fn daily_quest_acceptance_and_special_hall_never_pop_legacy_ambassador_dialogue() {
    let mut renderer = EguiSoftwareRenderer::new();
    let (mut model, world) = demo_fixture();
    let _ = reduce(&mut model, UiEvent::ActivityHub(ActivityHubEvent::SelectTab(ActivityTab::Daily)));

    // 1. Both ways to pick a daily task open the 每日任务 tab of the 每日日常 panel.
    for node in ["activity-hub.daily.accept-commissions", "activity-hub.daily.commission.1.accept"] {
        let (_, emitted) = click_node(&mut renderer, &model, &world, node);
        let event = emitted.into_iter().next().expect(node);
        assert!(matches!(event, UiEvent::ActivityHub(ActivityHubEvent::ChooseDailyTasks)), "{node}");
        let (mut chosen, _) = demo_fixture();
        reduce(&mut chosen, event);
        assert!(chosen.is_open(xlqy_core::WindowId::DailyPanel), "{node}");
        assert_eq!(chosen.daily_panel.tab, xlqy_core::daily_panel::DailyTab::Tasks, "{node}");
    }

    // 2. Clicking "专项大厅" toggles the inline glass hall (0 network requests), then clicking an offer
    //    accepts it through the 每日日常 panel, which answers the 活动大使 page itself.
    let (_, emitted_hall) = click_node(&mut renderer, &model, &world, "activity-hub.daily.more-offers");
    let ev_hall = emitted_hall.into_iter().next().expect("more-offers event");
    assert!(matches!(ev_hall, UiEvent::ActivityHub(ActivityHubEvent::ToggleSpecialHall)));
    assert!(reduce(&mut model, ev_hall).is_empty());
    assert!(model.activity_hub.special_hall_open);

    // In demo_fixture, special.0 (daily/tower) is active, special.1 (daily/beast_valley) is done -> special.2 (daily/wind_terrace) is accept!
    let (_, emitted_offer) = click_node(&mut renderer, &model, &world, "activity-hub.daily.special.2.accept");
    let ev_offer = emitted_offer.into_iter().next().expect("special.2.accept event");
    assert!(matches!(
        &ev_offer,
        UiEvent::ActivityHub(ActivityHubEvent::AcceptActivityOffer(k)) if k == "daily/wind_terrace"
    ));
    let (mut accepting, mut asked) = demo_fixture();
    let actions_offer = xlqy_core::dispatch_with_world(&mut accepting, ev_offer, &mut asked);
    assert!(actions_offer.contains(&ServerAction::Welfare(WelfareAction::OpenAmbassador("daily".into()))));
    assert!(accepting.is_open(xlqy_core::WindowId::DailyPanel));
    let (_, emitted_back) = click_node(&mut renderer, &model, &world, "activity-hub.daily.special-hall.back");
    let ev_back = emitted_back.into_iter().next().expect("special-hall.back event");
    assert!(reduce(&mut model, ev_back).is_empty());
    assert!(!model.activity_hub.special_hall_open);
}

/// An accepted quest and a newcomer's first one: one click walks there.
#[test]
fn a_click_on_a_tracked_quest_walks_to_its_next_place() {
    use xlqy_core::world::{Quest, QuestObj};
    let accepted = Quest {
        id: "【启缘篇】消灭害虫".into(),
        title: "消灭害虫".into(),
        status: "进行中".into(),
        npc: "严老汉".into(),
        objectives: vec![QuestObj {
            target: "花蝴蝶".into(),
            progress: 3,
            required: 20,
            ..QuestObj::default()
        }],
        ..Quest::default()
    };
    for (quests, words, place) in [
        (vec![accepted], "消灭害虫 花蝴蝶 3/20", "花蝴蝶"),
        (Vec::new(), "消灭害虫 去找严老汉", "严老汉"),
    ] {
        // Arrange
        let mut renderer = EguiSoftwareRenderer::new();
        let (model, mut world) = demo_fixture();
        world.char.level = 2;
        world.char.map = "杭州城".into();
        world.quests.retain(|quest| quest.activity);
        world.quests.extend(quests);

        // Act
        let (_, events) = click_node(&mut renderer, &model, &world, "hud.daily-tracker.quest.0");
        let (_, trace, _) = renderer.render_frame(Vec::new(), None, |ctx, plane, ev, tr| {
            draw_full_demo_scene(ctx, plane, &model, &world, 1.25, ev, tr);
        });

        // Assert
        let [UiEvent::GoTo(link)] = &events[..] else { panic!("{} events", events.len()) };
        assert_eq!(link.name, place);
        let row = trace.nodes.iter().find(|node| node.id == "hud.daily-tracker.quest.0");
        assert_eq!(
            row.expect("the row").paint,
            text_paint(words, "hud.daily-tracker.quest", 940, "text")
        );
        assert_no_hud_overlaps(&trace, words);
    }
}
