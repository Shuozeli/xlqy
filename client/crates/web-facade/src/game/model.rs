use std::collections::VecDeque;

use xlqy_core::navigation::Navigator;
use xlqy_core::MapNavDigest;

/// Notices kept for the 消息 list (newest last).
pub const NOTICE_LIMIT: usize = 30;

/// The NPC panel the server opened (source `TaskPanel`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Panel {
    #[default]
    None,
    /// 商店: the shop list arrives as `S2cShopList` (`world.shop`).
    Shop,
    /// 仓库 at the 客栈 NPC: deposit and withdraw are allowed.
    Warehouse { npc_id: String },
}

/// Gameplay state beside the shared world projection.
#[derive(Debug, Default)]
pub struct GameState {
    pub(crate) v3: Option<xlqy_core::v3_ui::V3LiveState>,
    pub(crate) navigator: Navigator,
    /// Facade API v2: the touch hero on the shared walker and cast rules.
    pub(crate) hero: super::HeroState,
    /// The touch renderer's map frame and effect cues.
    pub(crate) scene: super::SceneState,
    /// Navigation table of the current map (NPC placements, obstacle grid).
    pub(crate) map: Option<MapNavDigest>,
    pub(crate) last_tick_ms: Option<u64>,
    /// Talk to this NPC once it is in sight after arriving at its placement.
    pub(crate) talk_on_arrival: Option<String>,
    pub(crate) panel: Panel,
    pub(crate) notices: VecDeque<String>,
    pub(crate) assistant: Option<xlqy_wire::AssistantServerState>,
    pub(crate) assistant_request_id: u64,
    pub(crate) guild_request_id: u64,
    /// 挂机设置 draft (shared editor).
    pub(crate) assistant_editor: xlqy_wire::assistant_editor::AssistantConfigEditor,
    /// 其他地图 being browsed (its NPC table is fetched like the current map).
    pub(crate) browse: Option<super::BrowsedMap>,
    /// Active cross-map 前往 (planned again after every map change).
    pub(crate) route: Option<super::CrossMapRoute>,
    /// The current walk heads into a portal trap.
    pub(crate) portal_walk: bool,
    /// A 被打断 held back while the expected map change may still arrive:
    /// (text, page time after which it is shown).
    pub(crate) held_interruption: Option<(String, u64)>,
    /// 日志 paging state (entries of the current filter, newest first).
    pub(crate) log: xlqy_core::player_log::PlayerLog,
    /// 福利 (活跃度, 宝箱, 签到): the newest server status.
    pub(crate) welfare: super::WelfareState,
    /// 邮箱: the newest server status (answers and pushes alike).
    pub(crate) mailbox: super::MailboxState,
    /// 过关特效: the last stage clear and how many arrived.
    pub(crate) celebration: super::CelebrationState,
    /// 每日委托 / 离线挂机: the newest server 挂机 status.
    pub(crate) afk: super::AfkState,
    /// ! / ? over task NPCs of the current map (server `S2cNpcTaskMarks`).
    pub(crate) task_marks: xlqy_core::npc_task_marks::NpcTaskMarks,
    /// Cast of the last firework notice: the actor's own direct copy and the
    /// map broadcast carry the same cast id and yield one notice.
    pub(crate) last_firework_cast: String,
    /// Source `KmGame::m_PkTimer` for the PK-mode switch interval.
    pub(crate) pk_switch_timer_ms: Option<u64>,
    /// Source `m_LogoutTimer`: 退出 in a PK mode outside town counts down.
    pub(crate) logout_countdown: Option<xlqy_core::pk_mode::LogoutCountdown>,
    pub(crate) ranking: super::RankingState,
    pub(crate) feedback_answer: Option<String>,
    pub(crate) open_panel_request: Option<String>,
    pub(crate) enhance_prompt: Option<String>,
    pub(crate) craft_prompt: Option<(u8, bool, String)>,
}

impl GameState {
    pub fn notices(&self) -> impl Iterator<Item = &str> {
        self.notices.iter().map(String::as_str)
    }

    /// Seconds left of a pending PK-mode exit countdown.
    pub fn logout_countdown(&self) -> Option<u8> {
        self.logout_countdown.map(|countdown| countdown.shown_seconds())
    }

    pub fn panel(&self) -> &Panel {
        &self.panel
    }

    pub fn navigator(&self) -> &Navigator {
        &self.navigator
    }

    pub fn hero(&self) -> &super::HeroState {
        &self.hero
    }

    pub fn scene(&self) -> &super::SceneState {
        &self.scene
    }

    pub fn assistant_editor(&self) -> &xlqy_wire::assistant_editor::AssistantConfigEditor {
        &self.assistant_editor
    }

    pub fn route(&self) -> Option<&super::CrossMapRoute> {
        self.route.as_ref()
    }

    pub fn log(&self) -> &xlqy_core::player_log::PlayerLog {
        &self.log
    }

    pub fn welfare(&self) -> &super::WelfareState {
        &self.welfare
    }

    pub fn mailbox(&self) -> &super::MailboxState {
        &self.mailbox
    }

    pub fn celebration(&self) -> &super::CelebrationState {
        &self.celebration
    }

    pub fn afk(&self) -> &super::AfkState {
        &self.afk
    }

    pub fn task_marks(&self) -> &xlqy_core::npc_task_marks::NpcTaskMarks {
        &self.task_marks
    }

    pub fn map(&self) -> Option<&MapNavDigest> {
        self.map.as_ref()
    }

    pub(crate) fn notice(&mut self, text: impl Into<String>) {
        let text = text.into();
        if text.is_empty() {
            return;
        }
        self.notices.push_back(text);
        while self.notices.len() > NOTICE_LIMIT {
            self.notices.pop_front();
        }
    }
}
