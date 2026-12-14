use super::*;
use xlqy_core::afk::{AfkStatus, DailyTask, DailyTasks};

fn model() -> ui::UiModel {
    let mut model = ui::UiModel::default();
    let task = |target: &str, chosen| DailyTask {
        target: target.into(),
        map: "杭州城".into(),
        required: 30,
        chosen,
        ..DailyTask::default()
    };
    model.assistant.tasks.afk = Some(AfkStatus {
        cycle_max: 10,
        daily: Some(DailyTasks {
            revision: 7,
            picks: 3,
            tasks: vec![task("野兔", true), task("野狗", false)],
            ..DailyTasks::default()
        }),
        ..AfkStatus::default()
    });
    model
}

fn open_panel(model: &mut ui::UiModel) {
    let tab = model.daily_panel.tab;
    let _ = daily_panel::reduce_event(model, DailyEvent::Open(tab));
}

#[test]
fn a_panel_tab_opens_the_panel_and_then_switches_inside_it() {
    let mut model = model();

    let closed = select_tab(&model, "tasks");
    open_panel(&mut model);
    let open = select_tab(&model, "tasks");

    assert!(matches!(
        closed[..],
        [ui::UiEvent::DailyPanel(DailyEvent::Open(DailyTab::Tasks))]
    ));
    assert!(matches!(
        open[..],
        [ui::UiEvent::DailyPanel(DailyEvent::SelectTab(DailyTab::Tasks))]
    ));
}

#[test]
fn the_shown_tab_is_the_hub_tab_once_the_panel_closed() {
    let mut model = model();
    model.activity_hub.active_tab = ActivityTab::Welfare;
    model.daily_panel.tab = DailyTab::Purchase;

    let closed = active_tab(&model);
    open_panel(&mut model);
    let open = active_tab(&model);

    assert_eq!((closed, open), ("welfare", "purchase"));
}

#[test]
fn options_carry_state_and_the_way_to_a_chosen_one() {
    let mut world = ui::WorldSnapshot::default();
    world.char.map = "仙霞岭".into();

    let shown = project(&model(), &world, &[]);

    assert_eq!(shown["tasks"]["options"][0]["state"], "chosen");
    assert_eq!(shown["tasks"]["options"][0]["go"], "travel");
    assert_eq!(shown["tasks"]["options"][1]["state"], "open");
    assert_eq!(shown["tasks"]["options"][1]["go"], Value::Null);
}

#[test]
fn buttons_become_panel_events() {
    let world = ui::WorldSnapshot::default();
    let model = model();

    let event = |verb, index, option| task_event(&model, &world, &[], verb, index, option);

    assert_eq!(
        event("choose", 1, 0),
        Some(DailyEvent::Task(TaskCommand::Choose(1)))
    );
    assert_eq!(
        event("pick_deliver", 0, 2),
        Some(DailyEvent::Task(TaskCommand::Pick {
            deliver: true,
            option: 2
        }))
    );
    assert_eq!(
        event("go", 0, 0),
        Some(DailyEvent::Act(CardAction::Travel("杭州城".into())))
    );
    assert_eq!(event("go", 1, 0), None);
    assert_eq!(
        card_event(&model, &world, &[], "tasks"),
        Some(DailyEvent::Act(CardAction::Tasks))
    );
}
