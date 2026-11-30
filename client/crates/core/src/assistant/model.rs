#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AssistantTab {
    #[default]
    Basic,
    Skills,
    Items,
    Protection,
    Chat,
    Tasks,
    Filters,
    Statistics,
}

impl AssistantTab {
    pub const ALL: [Self; 8] = [
        Self::Basic,
        Self::Skills,
        Self::Items,
        Self::Protection,
        Self::Chat,
        Self::Tasks,
        Self::Filters,
        Self::Statistics,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Basic => "基本设置",
            Self::Skills => "技能助手",
            Self::Items => "物品助手",
            Self::Protection => "保护助手",
            Self::Chat => "聊天助手",
            Self::Tasks => "任务助手",
            Self::Filters => "过滤助手",
            Self::Statistics => "助手统计",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AssistantSetting {
    AutoAttack,
    AutoPickup,
    AutoEat,
    AutoSit,
    AutoGather,
    AutoDig,
    AutoPeel,
    AutoEscape,
    ShowLife,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AssistantConfig {
    pub auto_attack: bool,
    pub auto_pickup: bool,
    pub auto_eat: bool,
    pub auto_sit: bool,
    pub auto_gather: bool,
    pub auto_dig: bool,
    pub auto_peel: bool,
    pub auto_escape: bool,
    pub auto_chat: bool,
    pub auto_team: bool,
    pub auto_mount: bool,
    pub auto_open_package: bool,
    pub auto_repair: bool,
    pub auto_identify: bool,
    pub show_life: bool,
    pub attack_filter: Vec<String>,
}

impl Default for AssistantConfig {
    fn default() -> Self {
        Self {
            auto_attack: true,
            auto_pickup: true,
            auto_eat: true,
            auto_sit: true,
            auto_gather: true,
            auto_dig: true,
            auto_peel: true,
            auto_escape: true,
            auto_chat: true,
            auto_team: true,
            auto_mount: true,
            auto_open_package: true,
            auto_repair: true,
            auto_identify: true,
            // Monster life numbers are shown by default (user decision
            // 2026-11-14; the original KmOption 生命数值 defaulted to 0).
            show_life: true,
            attack_filter: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AssistantActivity {
    #[default]
    Stopped,
    Idle,
    Engaging,
    Fighting,
    RecordedKill,
    TargetLost,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AssistantRuntime {
    pub running: bool,
    pub selected_tab: AssistantTab,
    pub ticks: u64,
    pub target_id: Option<String>,
    pub target_name: Option<String>,
    pub attack_attempts: u8,
    pub kills: u64,
    pub activity: AssistantActivity,
    pub learning_discipline: super::basic::LearningDiscipline,
    pub exchange_kind: super::basic::ExchangeKind,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AssistantModel {
    /// Source FormShow appends available names; consumption does not clear them.
    pub medicine_choices: [Vec<String>; 4],
    pub window: super::window::AssistantWindow,
    pub config: AssistantConfig,
    pub runtime: AssistantRuntime,
    pub items: super::items::ItemListModel,
    pub tasks: super::tasks::TaskPageModel,
}

impl AssistantModel {
    pub fn toggle_running(&mut self) {
        self.runtime.running = !self.runtime.running;
        self.runtime.activity = if self.runtime.running {
            AssistantActivity::Idle
        } else {
            self.runtime.target_id = None;
            self.runtime.target_name = None;
            AssistantActivity::Stopped
        };
    }

    pub fn toggle_setting(&mut self, setting: AssistantSetting) {
        if setting == AssistantSetting::ShowLife {
            let displayed = self.window.show_life_draft.unwrap_or(self.config.show_life);
            self.window.show_life_draft = Some(!displayed);
            return;
        }
        let value = match setting {
            AssistantSetting::AutoAttack => &mut self.config.auto_attack,
            AssistantSetting::AutoPickup => &mut self.config.auto_pickup,
            AssistantSetting::AutoEat => &mut self.config.auto_eat,
            AssistantSetting::AutoSit => &mut self.config.auto_sit,
            AssistantSetting::AutoGather => &mut self.config.auto_gather,
            AssistantSetting::AutoDig => &mut self.config.auto_dig,
            AssistantSetting::AutoPeel => &mut self.config.auto_peel,
            AssistantSetting::AutoEscape => &mut self.config.auto_escape,
            AssistantSetting::ShowLife => unreachable!("handled as a source form draft"),
        };
        *value = !*value;
    }
}
