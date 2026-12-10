//! 活动大使 (design §6.1, decision 12): the 杭州城 NPC formerly called
//! 游戏推广员. All of its source options are gone; the server generates its
//! menu from today's data and sends it over the existing dialogue protocol
//! (`S2cDialogueNode` Choice/Line nodes answered by `C2sDialogueResponse`).
//!
//! Menu: 今日日常, 每日委托与挂机 (accept today's 每日委托, 离线挂机 on/off
//! and the last offline report), 本周周常 (with this week's 通天塔 floor and
//! 扫荡), 活跃度与福利 (points, chests, 签到), 进入通天塔 (progress, enter,
//! 扫荡), 灵兽谷与御风台 (pet/mount trials by difficulty), 灵兽使者 (灵泉
//! exchanges, 宠物资质, 坐骑升阶 — the design's 灵兽使者 lives here instead
//! of a new NPC), 赛季与成就 (batch 4: season track and achievements with
//! claims; 本周周常 also shows and claims the 周活跃 chests), 活动日历. Entering and 扫荡 run in the session
//! (`session::instance::ambassador_tower_action`); a refusal comes back as
//! dialogue text.

use chrono::{NaiveDate, NaiveTime, Timelike};
use xlqy3_shared::models::{
    DialogueChoice, DialogueNodeKind, DialogueResponseKind, PlayerState, S2cMsg,
};
use xlqy3_shared::welfare::WelfareStatus;

use super::schedule;

pub(crate) const NPC_NAME: &str = "活动大使";
pub(crate) const MAP_NAME: &str = "杭州城";
const PORTRAIT: &str = "\\Head\\城镇\\老板娘\\014.Img";

pub(crate) const NODE_MAIN: &str = "ambassador/main";
pub(crate) const NODE_WELFARE: &str = "ambassador/welfare";
pub(crate) const NODE_TOWER: &str = "ambassador/tower";
pub(crate) const NODE_WEEKLY: &str = "ambassador/weekly";
pub(crate) const NODE_TRIALS: &str = "ambassador/trials";
pub(crate) const NODE_SPIRIT: &str = "ambassador/spirit";
pub(crate) const NODE_AFK: &str = "ambassador/afk";
pub(crate) const NODE_GOALS: &str = "ambassador/goals";
/// 今日日常: today's activities with 接取 rows (活动任务).
pub(crate) const NODE_DAILY: &str = "ambassador/daily";
const NODE_INFO: &str = "ambassador/info";

/// Every 活动大使 menu is a source `KmChoice` list (title text, scrollable
/// rows, 确定/取消), never the compact `KmTalk` choice box: that box draws at
/// most three rows and no text, so 活跃度与福利, 进入通天塔 and the page
/// facts would be unreachable or invisible in the desktop client.
const MENU_KIND: DialogueNodeKind = DialogueNodeKind::ChoiceTable;

pub(crate) const CHOICE_DAILY: &str = "daily";
pub(crate) const CHOICE_WEEKLY: &str = "weekly";
pub(crate) const CHOICE_WELFARE: &str = "welfare";
pub(crate) const CHOICE_TOWER: &str = "tower";
pub(crate) const CHOICE_CALENDAR: &str = "calendar";
pub(crate) const CHOICE_LEAVE: &str = "leave";
pub(crate) const CHOICE_SIGN: &str = "sign";
pub(crate) const CHOICE_BACK: &str = "back";
pub(crate) const CHOICE_CHEST_PREFIX: &str = "chest:";
pub(crate) const CHOICE_ENTER: &str = "enter";
pub(crate) const CHOICE_SWEEP: &str = "sweep";
pub(crate) const CHOICE_TRIALS: &str = "trials";
pub(crate) const CHOICE_SPIRIT: &str = "spirit";
/// `trial:<id>:<difficulty index>`.
pub(crate) const CHOICE_TRIAL_PREFIX: &str = "trial:";
/// `spring:<exchange id>`.
pub(crate) const CHOICE_SPRING_PREFIX: &str = "spring:";
pub(crate) const CHOICE_APTITUDE: &str = "aptitude";
pub(crate) const CHOICE_MOUNT_TIER: &str = "mount_tier";
pub(crate) const CHOICE_AFK: &str = "afk";
pub(crate) const CHOICE_ACCEPT_COMMISSIONS: &str = "accept_commissions";
pub(crate) const CHOICE_OFFLINE_ON: &str = "offline_on";
pub(crate) const CHOICE_OFFLINE_OFF: &str = "offline_off";
pub(crate) const CHOICE_GOALS: &str = "goals";
/// `weekly_chest:<tier>`.
pub(crate) const CHOICE_WEEKLY_CHEST_PREFIX: &str = "weekly_chest:";
pub(crate) const CHOICE_SEASON_ALL: &str = "season_all";
/// `achievement:<id>`.
pub(crate) const CHOICE_ACHIEVEMENT_PREFIX: &str = "achievement:";
/// `activity:<key>`: accept a 活动任务 (`afk::activity::Offer::key`).
pub(crate) const CHOICE_ACTIVITY_PREFIX: &str = "activity:";
/// At most this many 成就 claim rows on the page (the rest via the web).
const ACHIEVEMENT_ROWS: usize = 5;

/// 进入通天塔 is live: the option opens the tower page (enter, 扫荡).
pub(crate) fn tower_entry_available() -> bool {
    true
}

/// Whether the talked-to NPC is the 活动大使.
pub(crate) fn is_ambassador(map: &str, npc_name: &str) -> bool {
    map == MAP_NAME && npc_name == NPC_NAME
}

/// Which node a Line answers back to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Parent {
    Main,
    Welfare,
    Tower,
    Trials,
    Spirit,
    Afk,
    Weekly,
    Goals,
    Daily,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Node {
    Daily { choices: Vec<String> },
    Main { choices: Vec<String> },
    Welfare { choices: Vec<String> },
    Tower { choices: Vec<String> },
    Weekly { choices: Vec<String> },
    Trials { choices: Vec<String> },
    Spirit { choices: Vec<String> },
    Afk { choices: Vec<String> },
    Goals { choices: Vec<String> },
    Info { parent: Parent },
}

impl Node {
    fn id(&self) -> &'static str {
        match self {
            Self::Main { .. } => NODE_MAIN,
            Self::Welfare { .. } => NODE_WELFARE,
            Self::Tower { .. } => NODE_TOWER,
            Self::Weekly { .. } => NODE_WEEKLY,
            Self::Trials { .. } => NODE_TRIALS,
            Self::Spirit { .. } => NODE_SPIRIT,
            Self::Afk { .. } => NODE_AFK,
            Self::Goals { .. } => NODE_GOALS,
            Self::Daily { .. } => NODE_DAILY,
            Self::Info { .. } => NODE_INFO,
        }
    }
}

/// One open 活动大使 conversation of a character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AmbassadorDialogue {
    pub(crate) interaction_id: String,
    pub(crate) npc_id: String,
    pub(crate) node: Node,
    /// Opened from a HUD 活动 shortcut (`WelfareAction::OpenAmbassador`):
    /// answers skip the NPC presence check; every action keeps its own
    /// validation (dead, bag, instance, daily caps).
    pub(crate) remote: bool,
}

/// The HUD shortcut page that opens the main menu itself; every other page
/// id is one of the main menu's choice ids.
pub(crate) const PAGE_MAIN: &str = "main";

/// This character's 通天塔 progress for the current week.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TowerFacts {
    pub(crate) week_best: u8,
    pub(crate) all_time_best: u8,
    pub(crate) next_floor: u8,
    pub(crate) top_floor: u8,
    /// Highest floor 扫荡 may reach this week (0: none).
    pub(crate) sweep_limit: u8,
    /// Floors 扫荡 may still cover today.
    pub(crate) sweep_left_today: u8,
}

impl TowerFacts {
    pub(crate) fn sweep_available(&self) -> bool {
        self.sweep_limit > self.week_best && self.sweep_left_today > 0
    }

    fn sweep_text(&self) -> String {
        if self.sweep_limit == 0 {
            xlqy3_shared::tr!("上周未登塔，本周不能扫荡").to_owned()
        } else if self.sweep_limit <= self.week_best {
            xlqy3_shared::tr!("可扫荡至第{}层，本周已超过", self.sweep_limit)
        } else if self.sweep_left_today == 0 {
            xlqy3_shared::tr!("可扫荡至第{}层，今日扫荡次数已用完", self.sweep_limit)
        } else {
            xlqy3_shared::tr!(
                "可扫荡至第{}层（今日还可扫荡{}层）",
                self.sweep_limit,
                self.sweep_left_today
            )
        }
    }
}

/// One trial's line on the 灵兽谷与御风台 page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TrialFacts {
    pub(crate) trial: xlqy3_shared::pet_mount::Trial,
    pub(crate) runs_used: u8,
    pub(crate) runs_max: u8,
    /// Equipped pet's 资质 / mount's 阶; `None` without one.
    pub(crate) progress: Option<u8>,
    /// Difficulty names and their required progress.
    pub(crate) difficulties: Vec<(String, u8)>,
}

/// One 灵兽使者 exchange row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExchangeFacts {
    pub(crate) id: String,
    pub(crate) cost: String,
    /// 灵泉 days the exchange adds.
    pub(crate) days: i32,
}

/// Pet/mount progression facts for the trial and 灵兽使者 pages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PetMountFacts {
    pub(crate) trials: Vec<TrialFacts>,
    pub(crate) pet: String,
    pub(crate) mount: String,
    /// "每5秒回复3%生命" rule text.
    pub(crate) spring_rule: String,
    pub(crate) exchanges: Vec<ExchangeFacts>,
    /// Next 资质 step (level, material, count) or why there is none.
    pub(crate) aptitude_next: Result<(u8, String, u16), String>,
    /// Next 升阶 step (tier, material, count) or why there is none.
    pub(crate) tier_next: Result<(u8, String, u16), String>,
}

/// What the menu shows besides the welfare status.
pub(crate) struct MenuFacts<'a> {
    pub(crate) status: &'a WelfareStatus,
    pub(crate) player: &'a PlayerState,
    pub(crate) date: NaiveDate,
    pub(crate) now: NaiveTime,
    /// `None` when no tower declaration is loaded.
    pub(crate) tower: Option<TowerFacts>,
    /// `None` when the pet/mount declarations are not loaded.
    pub(crate) pet_mount: Option<PetMountFacts>,
    /// The 活动任务 declarations and reward texts (`GameData::afk_display`).
    pub(crate) afk_display: Option<&'a crate::afk::activity::Display>,
}

/// A response the caller must act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Intent {
    /// Show a node (navigation only).
    Show(Target),
    ClaimChest(u8),
    SignIn,
    /// 进入通天塔 (the session runs `instance::enter_tower`).
    EnterTower,
    /// 一键扫荡.
    SweepTower,
    /// Enter 灵兽谷 / 御风台 at a difficulty index.
    EnterTrial(xlqy3_shared::pet_mount::Trial, u8),
    /// 灵兽使者: exchange into 灵泉 days (exchange id).
    SpringExchange(String),
    /// 灵兽使者: raise 宠物资质 or 坐骑升阶.
    Raise(crate::pet_mount::progression::Line),
    /// Accept today's 每日委托.
    AcceptCommissions,
    /// 今日日常: accept one 活动任务 (`afk::activity::Offer::key`).
    AcceptActivity(String),
    /// Turn 离线挂机 on or off.
    SetOffline(bool),
    /// Batch 4: claim a 周活跃 chest.
    ClaimWeekly(u8),
    /// Batch 4: claim every reached 赛季 level.
    ClaimSeasonAll,
    /// Batch 4: claim a 成就.
    ClaimAchievement(String),
    Close,
}

/// A tower request the session must run after the menu answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TowerAction {
    Enter,
    Sweep,
    /// 灵兽谷 / 御风台 at a difficulty index (same entry path as the tower).
    Trial(xlqy3_shared::pet_mount::Trial, u8),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Target {
    Main,
    Welfare,
    Daily,
    Weekly,
    Calendar,
    Tower,
    Trials,
    Spirit,
    Afk,
    Goals,
}

/// Validate one `C2sDialogueResponse` against the open node.
pub(crate) fn interpret(
    dialogue: &AmbassadorDialogue,
    node_id: &str,
    kind: DialogueResponseKind,
    choice_id: &str,
) -> Option<Intent> {
    if matches!(
        kind,
        DialogueResponseKind::Close | DialogueResponseKind::Cancel
    ) {
        return Some(Intent::Close);
    }
    if node_id != dialogue.node.id() {
        return None;
    }
    match (&dialogue.node, kind) {
        (Node::Info { parent }, DialogueResponseKind::Continue) => {
            Some(Intent::Show(match parent {
                Parent::Main => Target::Main,
                Parent::Welfare => Target::Welfare,
                Parent::Tower => Target::Tower,
                Parent::Trials => Target::Trials,
                Parent::Spirit => Target::Spirit,
                Parent::Afk => Target::Afk,
                Parent::Weekly => Target::Weekly,
                Parent::Goals => Target::Goals,
                Parent::Daily => Target::Daily,
            }))
        }
        (Node::Daily { choices }, DialogueResponseKind::Choose)
            if choices.iter().any(|choice| choice == choice_id) =>
        {
            if choice_id == CHOICE_BACK {
                return Some(Intent::Show(Target::Main));
            }
            choice_id
                .strip_prefix(CHOICE_ACTIVITY_PREFIX)
                .map(|key| Intent::AcceptActivity(key.to_owned()))
        }
        (Node::Trials { choices }, DialogueResponseKind::Choose)
            if choices.iter().any(|choice| choice == choice_id) =>
        {
            if choice_id == CHOICE_BACK {
                return Some(Intent::Show(Target::Main));
            }
            let (trial, difficulty) = choice_id
                .strip_prefix(CHOICE_TRIAL_PREFIX)?
                .split_once(':')?;
            Some(Intent::EnterTrial(
                xlqy3_shared::pet_mount::Trial::from_id(trial)?,
                difficulty.parse().ok()?,
            ))
        }
        (Node::Spirit { choices }, DialogueResponseKind::Choose)
            if choices.iter().any(|choice| choice == choice_id) =>
        {
            use crate::pet_mount::progression::Line;
            match choice_id {
                CHOICE_BACK => Some(Intent::Show(Target::Main)),
                CHOICE_APTITUDE => Some(Intent::Raise(Line::PetAptitude)),
                CHOICE_MOUNT_TIER => Some(Intent::Raise(Line::MountTier)),
                _ => choice_id
                    .strip_prefix(CHOICE_SPRING_PREFIX)
                    .map(|id| Intent::SpringExchange(id.to_owned())),
            }
        }
        (Node::Afk { choices }, DialogueResponseKind::Choose)
            if choices.iter().any(|choice| choice == choice_id) =>
        {
            match choice_id {
                CHOICE_ACCEPT_COMMISSIONS => Some(Intent::AcceptCommissions),
                CHOICE_OFFLINE_ON => Some(Intent::SetOffline(true)),
                CHOICE_OFFLINE_OFF => Some(Intent::SetOffline(false)),
                CHOICE_BACK => Some(Intent::Show(Target::Main)),
                _ => None,
            }
        }
        (Node::Tower { choices } | Node::Weekly { choices }, DialogueResponseKind::Choose)
            if choices.iter().any(|choice| choice == choice_id) =>
        {
            match choice_id {
                CHOICE_ENTER => Some(Intent::EnterTower),
                CHOICE_SWEEP => Some(Intent::SweepTower),
                CHOICE_BACK => Some(Intent::Show(Target::Main)),
                _ => choice_id
                    .strip_prefix(CHOICE_WEEKLY_CHEST_PREFIX)
                    .and_then(|tier| tier.parse().ok())
                    .map(Intent::ClaimWeekly),
            }
        }
        (Node::Goals { choices }, DialogueResponseKind::Choose)
            if choices.iter().any(|choice| choice == choice_id) =>
        {
            match choice_id {
                CHOICE_SEASON_ALL => Some(Intent::ClaimSeasonAll),
                CHOICE_BACK => Some(Intent::Show(Target::Main)),
                _ => choice_id
                    .strip_prefix(CHOICE_ACHIEVEMENT_PREFIX)
                    .map(|id| Intent::ClaimAchievement(id.to_owned())),
            }
        }
        (Node::Main { choices }, DialogueResponseKind::Choose)
            if choices.iter().any(|choice| choice == choice_id) =>
        {
            Some(match choice_id {
                CHOICE_DAILY => Intent::Show(Target::Daily),
                CHOICE_AFK => Intent::Show(Target::Afk),
                CHOICE_WEEKLY => Intent::Show(Target::Weekly),
                CHOICE_WELFARE => Intent::Show(Target::Welfare),
                CHOICE_TOWER => Intent::Show(Target::Tower),
                CHOICE_TRIALS => Intent::Show(Target::Trials),
                CHOICE_SPIRIT => Intent::Show(Target::Spirit),
                CHOICE_GOALS => Intent::Show(Target::Goals),
                CHOICE_CALENDAR => Intent::Show(Target::Calendar),
                _ => Intent::Close,
            })
        }
        (Node::Welfare { choices }, DialogueResponseKind::Choose)
            if choices.iter().any(|choice| choice == choice_id) =>
        {
            if choice_id == CHOICE_SIGN {
                Some(Intent::SignIn)
            } else if choice_id == CHOICE_BACK {
                Some(Intent::Show(Target::Main))
            } else {
                choice_id
                    .strip_prefix(CHOICE_CHEST_PREFIX)
                    .and_then(|tier| tier.parse().ok())
                    .map(Intent::ClaimChest)
            }
        }
        _ => None,
    }
}

/// Keep a Line within the source dialogue limit (499 CP936 bytes).
fn fit(text: &str) -> String {
    const LIMIT: usize = 480;
    let (encoded, _, _) = encoding_rs::GBK.encode(text);
    if encoded.len() <= LIMIT {
        return text.to_owned();
    }
    let mut out = String::new();
    let mut used = 0;
    for ch in text.chars() {
        let width = if ch.is_ascii() { 1 } else { 2 };
        if used + width > LIMIT - 4 {
            break;
        }
        used += width;
        out.push(ch);
    }
    // Never cut a <BR> tag in half.
    if let Some(open) = out.rfind('<') {
        if !out[open..].contains('>') {
            out.truncate(open);
        }
    }
    out.push_str("……");
    out
}

fn choice(id: &str, label: &str, ordinal: i32) -> DialogueChoice {
    DialogueChoice {
        id: id.to_owned(),
        label: label.to_owned(),
        columns: Vec::new(),
        source_ordinal: ordinal,
    }
}

fn node_message(
    dialogue: &AmbassadorDialogue,
    kind: DialogueNodeKind,
    text: String,
    choices: Vec<DialogueChoice>,
    player: &PlayerState,
) -> S2cMsg {
    let text = fit(&text);
    let presentation =
        crate::task_ir::source_dialogue_presentation(kind, NPC_NAME, PORTRAIT, &text, player);
    S2cMsg::DialogueNode {
        interaction_id: dialogue.interaction_id.clone(),
        node_id: dialogue.node.id().to_owned(),
        npc_id: dialogue.npc_id.clone(),
        kind,
        speaker: NPC_NAME.to_owned(),
        portrait: PORTRAIT.to_owned(),
        text,
        choices,
        input_max_bytes: 0,
        requires_response: true,
        allow_cancel: true,
        password_input: false,
        presentation,
    }
}

/// The closing node of a conversation.
pub(crate) fn end_message(interaction_id: &str, npc_id: &str) -> S2cMsg {
    S2cMsg::DialogueNode {
        interaction_id: interaction_id.to_owned(),
        node_id: "ambassador/end".to_owned(),
        npc_id: npc_id.to_owned(),
        kind: DialogueNodeKind::End,
        speaker: String::new(),
        portrait: String::new(),
        text: String::new(),
        choices: Vec::new(),
        input_max_bytes: 0,
        requires_response: false,
        allow_cancel: false,
        password_input: false,
        presentation: Default::default(),
    }
}

fn main_node(dialogue: &mut AmbassadorDialogue, facts: &MenuFacts<'_>) -> S2cMsg {
    let tower = if tower_entry_available() && facts.tower.is_some() {
        xlqy3_shared::tr!("进入通天塔")
    } else {
        xlqy3_shared::tr!("进入通天塔（暂未开放）")
    };
    let mut rows = vec![
        (CHOICE_DAILY, xlqy3_shared::tr!("今日日常")),
        (CHOICE_AFK, xlqy3_shared::tr!("每日委托与挂机")),
        (CHOICE_WEEKLY, xlqy3_shared::tr!("本周周常")),
        (CHOICE_WELFARE, xlqy3_shared::tr!("活跃度与福利")),
        (CHOICE_GOALS, xlqy3_shared::tr!("赛季与成就")),
        (CHOICE_TOWER, tower),
    ];
    if facts.pet_mount.is_some() {
        rows.push((CHOICE_TRIALS, xlqy3_shared::tr!("灵兽谷与御风台")));
        rows.push((
            CHOICE_SPIRIT,
            xlqy3_shared::tr!("灵兽使者（灵泉、资质、升阶）"),
        ));
    }
    rows.push((CHOICE_CALENDAR, xlqy3_shared::tr!("活动日历")));
    rows.push((CHOICE_LEAVE, "离开"));
    dialogue.node = Node::Main {
        choices: rows.iter().map(|(id, _)| (*id).to_owned()).collect(),
    };
    let status = facts.status;
    let text = xlqy3_shared::tr!(
        "我是活动大使，每天的日常、每周的活动和福利都可以找我。你今天的活跃度是{}/{}，本月已签到{}天。",
        status.points,
        status.points_cap,
        status.sign_mask.count_ones()
    );
    let choices = rows
        .iter()
        .enumerate()
        .map(|(index, (id, label))| choice(id, label, index as i32 + 1))
        .collect();
    node_message(dialogue, MENU_KIND, text, choices, facts.player)
}

fn welfare_node(dialogue: &mut AmbassadorDialogue, facts: &MenuFacts<'_>) -> S2cMsg {
    let status = facts.status;
    let mut rows: Vec<(String, String)> = Vec::new();
    for chest in &status.chests {
        if chest.claimable {
            rows.push((
                format!("{CHOICE_CHEST_PREFIX}{}", chest.tier),
                xlqy3_shared::tr!("领取{}点宝箱", chest.points_required),
            ));
        }
    }
    if !status.signed_today {
        rows.push((
            CHOICE_SIGN.to_owned(),
            xlqy3_shared::tr!("今日签到").to_owned(),
        ));
    }
    rows.push((CHOICE_BACK.to_owned(), xlqy3_shared::tr!("返回").to_owned()));
    dialogue.node = Node::Welfare {
        choices: rows.iter().map(|(id, _)| id.clone()).collect(),
    };
    let chests: Vec<String> = status
        .chests
        .iter()
        .map(|chest| {
            let state = if chest.claimed {
                xlqy3_shared::tr!("已领")
            } else if chest.claimable {
                xlqy3_shared::tr!("可领")
            } else {
                xlqy3_shared::tr!("未达到")
            };
            xlqy3_shared::tr!("{}点{}", chest.points_required, state)
        })
        .collect();
    let mut text = xlqy3_shared::tr!(
        "活跃度{}/{}。宝箱：{}。本周元宝{}/{}。",
        status.points,
        status.points_cap,
        chests.join("，"),
        status.week_item_gold,
        status.week_item_gold_cap
    );
    if !status.account_slot_held && status.account_claimers >= status.account_claimers_max {
        text.push_str(xlqy3_shared::tr!("本账号今天已有两个角色领过宝箱。"));
    }
    let choices = rows
        .iter()
        .enumerate()
        .map(|(index, (id, label))| choice(id, label, index as i32 + 1))
        .collect();
    node_message(dialogue, MENU_KIND, text, choices, facts.player)
}

fn info_node(
    dialogue: &mut AmbassadorDialogue,
    parent: Parent,
    text: String,
    player: &PlayerState,
) -> S2cMsg {
    dialogue.node = Node::Info { parent };
    node_message(dialogue, DialogueNodeKind::Line, text, Vec::new(), player)
}

/// Whether the system behind a declared 活动任务 is open on this server.
pub(crate) fn activity_available(
    facts: &MenuFacts<'_>,
    event: crate::afk::declaration::ActivityEvent,
) -> bool {
    use crate::afk::declaration::ActivityEvent;
    match event {
        ActivityEvent::TowerFloorClear => facts.tower.is_some(),
        ActivityEvent::BeastValleyRun | ActivityEvent::WindTerraceRun => facts.pet_mount.is_some(),
        ActivityEvent::WeekActivity => true,
    }
}

/// 今日日常: the day's overview with one 接取 row per activity still open;
/// an accepted one becomes a 活动任务 in the task log.
fn daily_node(dialogue: &mut AmbassadorDialogue, facts: &MenuFacts<'_>) -> S2cMsg {
    let today = crate::inventory::day_number(facts.date);
    let mut rows: Vec<(String, String)> =
        crate::afk::activity::offers(facts.player, facts.afk_display, today, |event| {
            activity_available(facts, event)
        })
        .into_iter()
        .map(|offer| {
            (
                format!("{CHOICE_ACTIVITY_PREFIX}{}", offer.key),
                offer.label,
            )
        })
        .collect();
    rows.push((CHOICE_BACK.to_owned(), xlqy3_shared::tr!("返回").to_owned()));
    dialogue.node = Node::Daily {
        choices: rows.iter().map(|(id, _)| id.clone()).collect(),
    };
    let choices = rows
        .iter()
        .enumerate()
        .map(|(index, (id, label))| choice(id, label, index as i32 + 1))
        .collect();
    node_message(
        dialogue,
        MENU_KIND,
        daily_text(facts),
        choices,
        facts.player,
    )
}

/// A 今日日常 accept's answer: a Line back to that page.
pub(crate) fn daily_result(
    dialogue: &mut AmbassadorDialogue,
    text: String,
    player: &PlayerState,
) -> S2cMsg {
    info_node(dialogue, Parent::Daily, text, player)
}

fn daily_text(facts: &MenuFacts<'_>) -> String {
    let cycle = super::cycle_done_today(facts.player, crate::inventory::day_number(facts.date));
    let mut lines = vec![
        xlqy3_shared::tr!(fmt "循环任务：今日已完成{cycle}/10次（杭州城钟步庭、江陵府钟步修）"),
        crate::afk::commissions::daily_line(facts.player, crate::inventory::day_number(facts.date)),
    ];
    if let Some(pet_mount) = &facts.pet_mount {
        let runs: Vec<String> = pet_mount
            .trials
            .iter()
            .map(|trial| {
                xlqy3_shared::tr!(
                    "{}还可领奖{}次",
                    trial.trial.label(),
                    trial.runs_max.saturating_sub(trial.runs_used)
                )
            })
            .collect();
        lines.push(xlqy3_shared::tr!("{}（活动大使处进入）", runs.join("，")));
    }
    let rows = &facts.status.calendar;
    let (weekday, minute) = schedule::clock(facts.date, facts.now);
    let running = schedule::running_now(rows, weekday, minute);
    if !running.is_empty() {
        let names: Vec<String> = running
            .iter()
            .map(|event| format!("{}（{}）", event.name, event.place))
            .collect();
        lines.push(xlqy3_shared::tr!("正在进行：{}", names.join("、")));
    }
    let upcoming = schedule::upcoming_today(rows, weekday, minute);
    if upcoming.is_empty() {
        lines.push(xlqy3_shared::tr!("今天的定时活动都已开始或结束。").to_owned());
    } else {
        let names: Vec<String> = upcoming
            .iter()
            .map(|event| {
                format!(
                    "{:02}:{:02}{}",
                    event.start_minute / 60,
                    event.start_minute % 60,
                    event.name
                )
            })
            .collect();
        lines.push(xlqy3_shared::tr!("稍后开始：{}", names.join("、")));
    }
    lines.join("<BR>")
}

fn weekly_text(facts: &MenuFacts<'_>) -> String {
    let status = facts.status;
    let chests: Vec<String> = status
        .weekly_chests
        .iter()
        .map(|chest| {
            let state = if chest.claimed {
                xlqy3_shared::tr!("已领")
            } else if chest.claimable {
                xlqy3_shared::tr!("可领")
            } else {
                xlqy3_shared::tr!("未达到")
            };
            xlqy3_shared::tr!("{}点{state}", chest.points_required)
        })
        .collect();
    let mut lines = vec![xlqy3_shared::tr!(
        "本周活跃{}（每日活跃度累计，每周一00:00重置）。周活跃宝箱：{}。",
        status.week_points,
        chests.join("，")
    )];
    lines.push(xlqy3_shared::tr!("本周周常：").to_owned());
    for (name, when) in schedule::WEEKLY {
        lines.push(format!("{name}：{when}"));
    }
    match &facts.tower {
        Some(tower) => lines.push(xlqy3_shared::tr!(
            "通天塔本周最高第{}层（共{}层）；{}",
            tower.week_best,
            tower.top_floor,
            tower.sweep_text()
        )),
        None => lines.push(xlqy3_shared::tr!("通天塔暂未开放").to_owned()),
    }
    lines.join("<BR>")
}

/// Rows of the tower actions offered under `facts`, then 返回.
fn tower_rows(facts: &MenuFacts<'_>) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    if let Some(tower) = &facts.tower {
        rows.push((
            CHOICE_ENTER.to_owned(),
            xlqy3_shared::tr!("进入通天塔（第{}层）", tower.next_floor),
        ));
        if tower.sweep_available() {
            let to = tower
                .sweep_limit
                .min(tower.week_best.saturating_add(tower.sweep_left_today));
            rows.push((
                CHOICE_SWEEP.to_owned(),
                xlqy3_shared::tr!(fmt "一键扫荡（至第{to}层）"),
            ));
        }
    }
    rows.push((CHOICE_BACK.to_owned(), xlqy3_shared::tr!("返回").to_owned()));
    rows
}

fn tower_choice_node(
    dialogue: &mut AmbassadorDialogue,
    facts: &MenuFacts<'_>,
    weekly: bool,
    text: String,
) -> S2cMsg {
    let mut rows = tower_rows(facts);
    if weekly {
        let claims: Vec<(String, String)> = facts
            .status
            .weekly_chests
            .iter()
            .filter(|chest| chest.claimable)
            .map(|chest| {
                (
                    format!("{CHOICE_WEEKLY_CHEST_PREFIX}{}", chest.tier),
                    xlqy3_shared::tr!("领取周活跃{}点宝箱", chest.points_required),
                )
            })
            .collect();
        rows.splice(0..0, claims);
    }
    let ids: Vec<String> = rows.iter().map(|(id, _)| id.clone()).collect();
    dialogue.node = if weekly {
        Node::Weekly { choices: ids }
    } else {
        Node::Tower { choices: ids }
    };
    let choices = rows
        .iter()
        .enumerate()
        .map(|(index, (id, label))| choice(id, label, index as i32 + 1))
        .collect();
    node_message(dialogue, MENU_KIND, text, choices, facts.player)
}

fn tower_text(facts: &MenuFacts<'_>) -> String {
    match &facts.tower {
        Some(tower) => xlqy3_shared::tr!(
            "通天塔共{}层，每周一00:00重置，按本周最高层发周奖励。<BR>本周最高第{}层，历史最高第{}层，下次从第{}层开始。<BR>{}。",
            tower.top_floor,
            tower.week_best,
            tower.all_time_best,
            tower.next_floor,
            tower.sweep_text()
        ),
        None => xlqy3_shared::tr!("通天塔暂未开放，敬请期待。").to_owned(),
    }
}

fn trials_node(dialogue: &mut AmbassadorDialogue, facts: &MenuFacts<'_>) -> S2cMsg {
    let mut rows: Vec<(String, String)> = Vec::new();
    let mut lines = Vec::new();
    if let Some(pet_mount) = &facts.pet_mount {
        for trial in &pet_mount.trials {
            // One template per trial and case (no two placeholders side by
            // side), so English sessions get the whole line translated.
            let (used, max) = (trial.runs_used, trial.runs_max);
            let beast = trial.trial == xlqy3_shared::pet_mount::Trial::BeastValley;
            lines.push(match (beast, trial.progress) {
                (true, Some(value)) => xlqy3_shared::tr!(
                    "灵兽谷（宠物副本，按宠物伤害占比评分）：今日奖励{}/{}次，你的宠物资质{}级",
                    used,
                    max,
                    value
                ),
                (true, None) => xlqy3_shared::tr!(
                    "灵兽谷（宠物副本，按宠物伤害占比评分）：今日奖励{}/{}次，你的宠物资质未装备",
                    used,
                    max
                ),
                (false, Some(value)) => xlqy3_shared::tr!(
                    "御风台（坐骑副本，须骑乘，按用时评分）：今日奖励{}/{}次，你的坐骑{}阶",
                    used,
                    max,
                    value
                ),
                (false, None) => xlqy3_shared::tr!(
                    "御风台（坐骑副本，须骑乘，按用时评分）：今日奖励{}/{}次，你的坐骑未装备",
                    used,
                    max
                ),
            });
            for (index, (name, min)) in trial.difficulties.iter().enumerate() {
                let label = match (beast, *min) {
                    (true, 0) => xlqy3_shared::tr!(fmt "灵兽谷·{name}"),
                    (true, min) => xlqy3_shared::tr!(fmt "灵兽谷·{name}（宠物资质{min}级）"),
                    (false, 0) => xlqy3_shared::tr!(fmt "御风台·{name}"),
                    (false, min) => xlqy3_shared::tr!(fmt "御风台·{name}（坐骑{min}阶）"),
                };
                rows.push((
                    format!("{CHOICE_TRIAL_PREFIX}{}:{index}", trial.trial.id()),
                    label,
                ));
            }
        }
        lines.push(xlqy3_shared::tr!("限时10分钟，评分S/A/B/C，可组队（队长开启）。").to_owned());
    } else {
        lines.push(xlqy3_shared::tr!("灵兽谷与御风台暂未开放。").to_owned());
    }
    rows.push((CHOICE_BACK.to_owned(), xlqy3_shared::tr!("返回").to_owned()));
    dialogue.node = Node::Trials {
        choices: rows.iter().map(|(id, _)| id.clone()).collect(),
    };
    let choices = rows
        .iter()
        .enumerate()
        .map(|(index, (id, label))| choice(id, label, index as i32 + 1))
        .collect();
    node_message(
        dialogue,
        MENU_KIND,
        lines.join("<BR>"),
        choices,
        facts.player,
    )
}

fn spirit_node(dialogue: &mut AmbassadorDialogue, facts: &MenuFacts<'_>) -> S2cMsg {
    let mut rows: Vec<(String, String)> = Vec::new();
    let mut lines =
        vec![xlqy3_shared::tr!("我替灵兽使者照看灵泉、宠物资质和坐骑升阶。").to_owned()];
    if let Some(pet_mount) = &facts.pet_mount {
        lines.push(pet_mount.pet.clone());
        lines.push(pet_mount.mount.clone());
        lines.push(pet_mount.spring_rule.clone());
        for exchange in &pet_mount.exchanges {
            rows.push((
                format!("{CHOICE_SPRING_PREFIX}{}", exchange.id),
                xlqy3_shared::tr!("兑换灵泉：{}→{}天", exchange.cost, exchange.days),
            ));
        }
        match &pet_mount.aptitude_next {
            Ok((level, material, count)) => rows.push((
                CHOICE_APTITUDE.to_owned(),
                xlqy3_shared::tr!(fmt "宠物资质提升到{level}级（{material}×{count}）"),
            )),
            Err(reason) => lines.push(reason.clone()),
        }
        match &pet_mount.tier_next {
            Ok((tier, material, count)) => rows.push((
                CHOICE_MOUNT_TIER.to_owned(),
                xlqy3_shared::tr!(fmt "坐骑升到{tier}阶（{material}×{count}）"),
            )),
            Err(reason) => lines.push(reason.clone()),
        }
    }
    rows.push((CHOICE_BACK.to_owned(), xlqy3_shared::tr!("返回").to_owned()));
    dialogue.node = Node::Spirit {
        choices: rows.iter().map(|(id, _)| id.clone()).collect(),
    };
    let choices = rows
        .iter()
        .enumerate()
        .map(|(index, (id, label))| choice(id, label, index as i32 + 1))
        .collect();
    node_message(
        dialogue,
        MENU_KIND,
        lines.join("<BR>"),
        choices,
        facts.player,
    )
}

fn calendar_text(facts: &MenuFacts<'_>) -> String {
    let (weekday, _) = schedule::clock(facts.date, facts.now);
    let rows: Vec<String> = schedule::on_day(&facts.status.calendar, weekday)
        .iter()
        .map(|event| format!("{} {}", event.hours(), event.name))
        .collect();
    xlqy3_shared::tr!(
        "今天（{}）的活动：<BR>{}<BR>每周日另有怪物攻城、黄鹤楼地宫。通天塔全天开放，每周一00:00重置。",
        facts.date.format(xlqy3_shared::tr!("%m月%d日")),
        rows.join("；")
    )
}

/// Open the menu: a fresh conversation at the main node.
pub(crate) fn open(
    interaction_id: String,
    npc_id: String,
    facts: &MenuFacts<'_>,
) -> (AmbassadorDialogue, S2cMsg) {
    let mut dialogue = AmbassadorDialogue {
        interaction_id,
        npc_id,
        node: Node::Main {
            choices: Vec::new(),
        },
        remote: false,
    };
    let message = main_node(&mut dialogue, facts);
    (dialogue, message)
}

/// Show `target` (after navigation or a finished claim).
pub(crate) fn show(
    dialogue: &mut AmbassadorDialogue,
    target: &Target,
    facts: &MenuFacts<'_>,
) -> S2cMsg {
    match target {
        Target::Main => main_node(dialogue, facts),
        Target::Welfare => welfare_node(dialogue, facts),
        Target::Daily => daily_node(dialogue, facts),
        Target::Weekly => {
            let text = weekly_text(facts);
            tower_choice_node(dialogue, facts, true, text)
        }
        Target::Calendar => info_node(dialogue, Parent::Main, calendar_text(facts), facts.player),
        Target::Tower => {
            let text = tower_text(facts);
            tower_choice_node(dialogue, facts, false, text)
        }
        Target::Trials => trials_node(dialogue, facts),
        Target::Spirit => spirit_node(dialogue, facts),
        Target::Afk => afk_node(dialogue, facts),
        Target::Goals => goals_node(dialogue, facts),
    }
}

/// 赛季与成就 (batch 4): the season track and reached-but-unclaimed 成就.
fn goals_node(dialogue: &mut AmbassadorDialogue, facts: &MenuFacts<'_>) -> S2cMsg {
    let status = facts.status;
    let mut rows: Vec<(String, String)> = Vec::new();
    let mut lines = Vec::new();
    if status.season_active {
        let start = crate::inventory::date_from_day_number(status.season_start_day);
        let end = crate::inventory::date_from_day_number(status.season_end_day);
        let range = match (start, end) {
            (Some(start), Some(end)) => {
                xlqy3_shared::tr!(
                    "{}至{}",
                    start.format(xlqy3_shared::tr!("%m月%d日")),
                    end.format(xlqy3_shared::tr!("%m月%d日"))
                )
            }
            _ => String::new(),
        };
        let next = status
            .season_levels
            .iter()
            .find(|level| level.level > status.season_level);
        let mut line = xlqy3_shared::tr!(
            "{}（{range}）：赛季积分{}，等级{}/{}",
            status.season_name,
            status.season_points,
            status.season_level,
            status.season_level_max
        );
        if let Some(next) = next {
            line.push_str(&xlqy3_shared::tr!("，下一级需要{}分", next.points_required));
        }
        lines.push(line);
        lines.push(
            xlqy3_shared::tr!("活跃度1点=1赛季积分；通天塔本周首通、灵兽谷/御风台、每日委托另有积分。第10级升级宝石、第25级70级神器碎片×5、第40级强化保护×3、第50级称号和70级神器碎片×10。赛季结束后未领取的奖励作废。")
                .to_owned(),
        );
        let claimable = status.season_levels.iter().filter(|l| l.claimable).count();
        if claimable > 0 {
            rows.push((
                CHOICE_SEASON_ALL.to_owned(),
                xlqy3_shared::tr!(fmt "领取赛季奖励（{claimable}级）"),
            ));
        }
    } else {
        lines.push(xlqy3_shared::tr!("当前没有进行中的赛季。").to_owned());
    }
    let done = status.achievements.iter().filter(|a| a.claimed).count();
    lines.push(xlqy3_shared::tr!(
        "成就：已完成{done}/{}。",
        status.achievements.len()
    ));
    for achievement in status
        .achievements
        .iter()
        .filter(|achievement| achievement.achieved && !achievement.claimed)
        .take(ACHIEVEMENT_ROWS)
    {
        rows.push((
            format!("{CHOICE_ACHIEVEMENT_PREFIX}{}", achievement.id),
            xlqy3_shared::tr!("领取成就：{}", achievement.name),
        ));
    }
    rows.push((CHOICE_BACK.to_owned(), xlqy3_shared::tr!("返回").to_owned()));
    dialogue.node = Node::Goals {
        choices: rows.iter().map(|(id, _)| id.clone()).collect(),
    };
    let choices = rows
        .iter()
        .enumerate()
        .map(|(index, (id, label))| choice(id, label, index as i32 + 1))
        .collect();
    node_message(
        dialogue,
        MENU_KIND,
        lines.join("<BR>"),
        choices,
        facts.player,
    )
}

/// 每日委托与挂机: today's commissions (accept), 离线挂机 on/off and the last
/// offline report.
fn afk_node(dialogue: &mut AmbassadorDialogue, facts: &MenuFacts<'_>) -> S2cMsg {
    let today = crate::inventory::day_number(facts.date);
    let player = facts.player;
    let mut rows: Vec<(&'static str, &'static str)> = Vec::new();
    if crate::afk::commissions::has_unaccepted(player, today) {
        rows.push((CHOICE_ACCEPT_COMMISSIONS, xlqy3_shared::tr!("接取今日委托")));
    }
    if player.afk.offline.enabled {
        rows.push((CHOICE_OFFLINE_OFF, xlqy3_shared::tr!("关闭离线挂机")));
    } else {
        rows.push((CHOICE_OFFLINE_ON, xlqy3_shared::tr!("开启离线挂机")));
    }
    rows.push((CHOICE_BACK, xlqy3_shared::tr!("返回")));
    dialogue.node = Node::Afk {
        choices: rows.iter().map(|(id, _)| (*id).to_owned()).collect(),
    };
    let mut lines = vec![crate::afk::commissions::daily_line(player, today)];
    lines.push(xlqy3_shared::tr!("每个委托完成后自动发放奖励，并加10点活跃度。").to_owned());
    lines.push(if player.afk.offline.enabled {
        xlqy3_shared::tr!("离线挂机：已开启（下线后按最近7天在线挂机效率的70%结算，每天免费8小时，托管时间可延长到16小时）")
            .to_owned()
    } else {
        xlqy3_shared::tr!("离线挂机：未开启").to_owned()
    });
    if let Some(report) = &player.afk.offline.last_report {
        lines.push(xlqy3_shared::tr!(
            "上次离线结算：{}分钟，元神{}，仙币{}",
            report.settled_secs / 60,
            report.numen,
            report.gold
        ));
    }
    let choices = rows
        .iter()
        .enumerate()
        .map(|(index, (id, label))| choice(id, label, index as i32 + 1))
        .collect();
    node_message(dialogue, MENU_KIND, lines.join("<BR>"), choices, player)
}

/// A 每日委托/离线挂机 action's answer: a Line back to that page.
pub(crate) fn afk_result(
    dialogue: &mut AmbassadorDialogue,
    text: String,
    player: &PlayerState,
) -> S2cMsg {
    info_node(dialogue, Parent::Afk, text, player)
}

/// A claim's answer: a Line that returns to `parent` (福利, 本周周常 or
/// 赛季与成就).
pub(crate) fn claim_result_to(
    dialogue: &mut AmbassadorDialogue,
    parent: Parent,
    text: String,
    player: &PlayerState,
) -> S2cMsg {
    info_node(dialogue, parent, text, player)
}

/// A tower request's answer (a refusal, or the 扫荡 result): a Line that
/// returns to the tower page.
pub(crate) fn tower_result(
    dialogue: &mut AmbassadorDialogue,
    text: String,
    player: &PlayerState,
) -> S2cMsg {
    info_node(dialogue, Parent::Tower, text, player)
}

/// A 灵兽谷/御风台 refusal: a Line that returns to the trials page.
pub(crate) fn trial_result(
    dialogue: &mut AmbassadorDialogue,
    text: String,
    player: &PlayerState,
) -> S2cMsg {
    info_node(dialogue, Parent::Trials, text, player)
}

/// A 灵兽使者 result or refusal: a Line that returns to its page.
pub(crate) fn spirit_result(
    dialogue: &mut AmbassadorDialogue,
    text: String,
    player: &PlayerState,
) -> S2cMsg {
    info_node(dialogue, Parent::Spirit, text, player)
}

/// Local wall time of the injected clock.
pub(crate) fn local_now(unix_ms: u64) -> (NaiveDate, NaiveTime) {
    let now = crate::inventory::source_local_datetime_at(unix_ms);
    let time =
        NaiveTime::from_hms_opt(now.hour(), now.minute(), now.second()).unwrap_or(NaiveTime::MIN);
    (now.date_naive(), time)
}
