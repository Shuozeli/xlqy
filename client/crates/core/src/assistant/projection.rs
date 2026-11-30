use super::{AssistantActivity, AssistantModel, AssistantTab};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AssistantView {
    pub medicine_choices: [Vec<String>; 4],
    pub window: super::window::AssistantWindow,
    pub items: super::items::ItemListView,
    pub tasks: super::tasks::TaskPageView,
    pub running: bool,
    pub selected_tab: AssistantTab,
    pub tabs: Vec<(AssistantTab, &'static str)>,
    pub auto_attack: bool,
    pub auto_pickup: bool,
    pub auto_eat: bool,
    pub auto_sit: bool,
    pub auto_gather: bool,
    pub auto_dig: bool,
    pub auto_peel: bool,
    pub auto_escape: bool,
    pub show_life: bool,
    pub target_name: Option<String>,
    pub kills: u64,
    pub ticks: u64,
    pub activity: AssistantActivity,
    pub learning_discipline: super::basic::LearningDiscipline,
    pub exchange_kind: super::basic::ExchangeKind,
}

pub fn project_assistant(model: &AssistantModel) -> AssistantView {
    AssistantView {
        medicine_choices: model.medicine_choices.clone(),
        window: model.window.clone(),
        items: super::items::project_items(&model.items, &Default::default()),
        tasks: super::tasks::project_tasks(&model.tasks, &Default::default()),
        running: model.runtime.running,
        selected_tab: model.runtime.selected_tab,
        tabs: AssistantTab::ALL
            .into_iter()
            .map(|tab| (tab, tab.title()))
            .collect(),
        auto_attack: model.config.auto_attack,
        auto_pickup: model.config.auto_pickup,
        auto_eat: model.config.auto_eat,
        auto_sit: model.config.auto_sit,
        auto_gather: model.config.auto_gather,
        auto_dig: model.config.auto_dig,
        auto_peel: model.config.auto_peel,
        auto_escape: model.config.auto_escape,
        show_life: model
            .window
            .show_life_draft
            .unwrap_or(model.config.show_life),
        target_name: model.runtime.target_name.clone(),
        kills: model.runtime.kills,
        ticks: model.runtime.ticks,
        activity: model.runtime.activity,
        learning_discipline: model.runtime.learning_discipline,
        exchange_kind: model.runtime.exchange_kind,
    }
}

pub fn project_assistant_with_world(
    model: &AssistantModel,
    world: &crate::WorldSnapshot,
) -> AssistantView {
    let mut view = project_assistant(model);
    view.items = super::items::project_items(&model.items, world);
    view.tasks = super::tasks::project_tasks(&model.tasks, world);
    view
}
