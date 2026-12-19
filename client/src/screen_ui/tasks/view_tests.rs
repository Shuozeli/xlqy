use super::*;
use crate::screen_ui::root::SourcePlane;
use crate::screen_ui::tasks::detail_text::{parse_source_color_spans, wrap_colored_spans};
use crate::ui::{
    QueryRowView, QuestDetailView, QuestObjectiveView, QuestRewardView, QuestView,
};
use xlqy_testkit::{UiPaintTrace, UiRenderTree};

#[test]
fn source_color_tags_parse_into_colored_spans() {
    let spans = parse_source_color_spans("前往<color=255,0,0>杭州城</color>对话", TEXT);
    assert_eq!(
        spans,
        vec![
            ("前往".into(), TEXT),
            ("杭州城".into(), egui::Color32::from_rgb(255, 0, 0)),
            ("对话".into(), TEXT),
        ]
    );
}

#[test]
fn pixel_width_wrapping_packs_ascii_across_full_width() {
    let spans = vec![("abcdefghij".into(), TEXT)];
    let wrapped = wrap_colored_spans(&spans, 30.0);
    assert_eq!(wrapped.len(), 2);
    assert_eq!(wrapped[0], vec![("abcde".into(), TEXT)]);
    assert_eq!(wrapped[1], vec![("fghij".into(), TEXT)]);
}

#[test]
fn obsidian_gold_task_and_query_sheets_render_side_by_side_and_use_money_unit() {
    let ctx = egui::Context::default();
    ctx.set_fonts(crate::screen_ui::fonts::definitions());
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));

    let task = TaskView {
        quests: vec![
            QuestView {
                title: "初入仙途 · 拜访村长".into(),
                status: "进行中".into(),
                category: "主线任务".into(),
                hierarchy: vec!["杭州城".into()],
                selected: true,
            },
            QuestView {
                title: "华东采药试炼".into(),
                status: "已完成".into(),
                category: "支线任务".into(),
                hierarchy: vec!["华东".into()],
                selected: false,
            },
        ],
        selected: 0,
        detail: Some(QuestDetailView {
            id: "q-main-1".into(),
            title: "初入仙途 · 拜访村长".into(),
            category: "主线任务".into(),
            timer_remaining_seconds: None,
            text: "前往<color=246,213,138>杭州城</color>与村长交谈，了解三轨地图规则。".into(),
            description: "完成后即可解锁华中手打与秘境卷轴。".into(),
            reward_text: String::new(),
            npc: "村长".into(),
            reward: QuestRewardView {
                exp: 12000,
                gold: 150000,
                items: Vec::new(),
            },
            objectives: vec![QuestObjectiveView {
                kind: "talk".into(),
                target: "拜访村长".into(),
                progress: 0,
                required: 1,
                complete: false,
            }],
        }),
    };
    let query = TaskQueryView {
        rows: vec![
            QueryRowView {
                npc: "村长".into(),
                task: "初入仙途 · 拜访村长".into(),
                level: 1,
                taken: true,
                selected: true,
            },
            QueryRowView {
                npc: "铁匠欧冶子".into(),
                task: "胚子升品初探".into(),
                level: 15,
                taken: false,
                selected: false,
            },
        ],
        selected: 0,
        scroll_start: 0,
    };
    let placements = vec![MapNpcPlacement {
        name: "村长".into(),
        x: 1_300,
        y: 700,
        ..Default::default()
    }];

    let render = |input: Vec<egui::Event>| {
        let mut trace = UiRenderTree::default();
        let mut events = Vec::new();
        let mut interactive = Vec::new();
        let _ = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events: input,
                ..Default::default()
            },
            |_| {
                super::super::draw(
                    &ctx,
                    SourcePlane::from_viewport(bounds),
                    &ScreenAssets::default(),
                    WindowId::Task,
                    Some(&task),
                    None,
                    &placements,
                    &mut interactive,
                    &mut events,
                    &mut trace,
                );
                super::super::draw(
                    &ctx,
                    SourcePlane::from_viewport(bounds),
                    &ScreenAssets::default(),
                    WindowId::TaskQuery,
                    None,
                    Some(&query),
                    &placements,
                    &mut interactive,
                    &mut events,
                    &mut trace,
                );
            },
        );
        (trace, events)
    };

    // Warm up and render clean snapshot
    let _ = render(Vec::new());
    let (trace, _) = render(Vec::new());

    let task_rect = trace
        .nodes
        .iter()
        .find(|n| n.id == "window.Task")
        .and_then(|n| n.rect.as_ref())
        .expect("window.Task present");
    let query_rect = trace
        .nodes
        .iter()
        .find(|n| n.id == "window.TaskQuery")
        .and_then(|n| n.rect.as_ref())
        .expect("window.TaskQuery present");
    // Side-by-side non-overlapping guarantee
    assert!(
        task_rect.x + task_rect.width < query_rect.x,
        "Task and TaskQuery must sit side-by-side without overlapping"
    );

    // Reward text uses single currency 「钱」 (never legacy 「仙币」)
    let all_texts: Vec<String> = trace
        .nodes
        .iter()
        .flat_map(|n| {
            n.paint.iter().filter_map(|p| match p {
                UiPaintTrace::Text { value, .. } => Some(value.clone()),
                _ => None,
            })
        })
        .collect();
    assert!(
        all_texts.iter().any(|t| t.contains("15万钱")),
        "expected formatted 钱 reward in task detail, got: {all_texts:?}"
    );
    assert!(
        all_texts.iter().all(|t| !t.contains("仙币")),
        "legacy 仙币 must not appear in task detail"
    );

    // Pointer click on tasks.action.1 (查询) dispatches TaskAction(Query)
    let q_btn = trace
        .nodes
        .iter()
        .find(|n| n.id == "tasks.action.1")
        .and_then(|n| n.rect.as_ref())
        .expect("tasks.action.1 present");
    let pos = egui::pos2(
        (q_btn.x as f32 + q_btn.width as f32 * 0.5) / 100.0,
        (q_btn.y as f32 + q_btn.height as f32 * 0.5) / 100.0,
    );
    let _ = render(vec![egui::Event::PointerMoved(pos)]);
    let mut click_events = Vec::new();
    for pressed in [true, false] {
        click_events.extend(
            render(vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            }])
            .1,
        );
    }
    assert!(
        click_events
            .iter()
            .any(|ev| matches!(ev, UiEvent::TaskAction(TaskAct::Query))),
        "clicking 查询 capsule must emit TaskAction(Query), got {} events",
        click_events.len()
    );
}
