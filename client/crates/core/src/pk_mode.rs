//! Client half of the source PK modes 和平 / 切磋 / 仇杀
//! (docs/design/pvp-duel-vendetta.md §1.1, §4.3, §4.4).
//!
//! Every rule here is a client-side courtesy check of the original
//! GameClient: the server (`RecvSpcPk`, `IsCanPk`) stays authoritative.
//! Desktop and web share these helpers so both clients refuse and count
//! down with the same wording.

/// `KmGame::SetPkMode`: `m_PkTimer.Passed(180000)`.
pub const SWITCH_INTERVAL_MS: u64 = 180_000;
/// 3.0.8 仇杀 entry threshold: 3rd ascension level 80 (三飞80级, incl. 四飞).
pub const FEUD_MIN_LEVEL: i64 = 80;
/// `Exit.cpp` `m_LogoutTimer = 6`.
pub const LOGOUT_COUNTDOWN_SECS: u8 = 6;
/// One `BeginLogout` pass per second (the source one-second event timer).
pub const LOGOUT_STEP_MS: u64 = 1_000;

pub const PEACE: u8 = 0;
pub const DUEL: u8 = 1;
pub const FEUD: u8 = 2;

/// Menu label of a PK mode (`PkMenu.cpp:28-30`).
pub fn mode_label(mode: u8) -> &'static str {
    match mode {
        DUEL => crate::tr!("切磋"),
        FEUD => crate::tr!("仇杀"),
        _ => crate::tr!("和平"),
    }
}

/// `KmObj::DrawName` player suffix: `[切磋]` for mode 1, `[仇杀]` for mode 2.
pub fn name_with_mode(name: &str, pk: i64) -> String {
    match pk {
        1 => crate::tr!(fmt "{name}[切磋]"),
        2 => crate::tr!(fmt "{name}[仇杀]"),
        _ => name.to_owned(),
    }
}

/// Name colour tier of a 3.0.8 PK value (`honor_v2 >= 1` is red).
pub fn honor_tier(honor: i64) -> &'static str {
    match honor {
        i64::MIN..=0 => crate::tr!("白名"),
        1..=29 => crate::tr!("浅红名"),
        30..=89 => crate::tr!("红名"),
        _ => crate::tr!("深红名"),
    }
}

/// Format remaining 24h 仇杀 lock time for HUD/dialogues.
pub fn format_lock_remaining(ms: u64) -> String {
    let total_mins = ms.div_ceil(60_000);
    let hours = total_mins / 60;
    let mins = total_mins % 60;
    if hours > 0 {
        crate::tr!("{}小时{}分钟", hours, mins)
    } else {
        crate::tr!("{}分钟", mins.max(1))
    }
}

/// Secondary confirmation prompt shown before enabling 仇杀 mode (3.0.8).
pub fn feud_confirm_text() -> &'static str {
    crate::tr!(
        "确定开启仇杀模式吗？\n\n开启后将立即生效：\n1. 在线锁定24小时（下线不计时），期间禁止切回和平/切磋；\n2. 立刻离开队伍，锁定期间禁止组队、使用一切物品及修理装备；\n3. 主动击杀白名+30 PK值立即红名（主城亦可被白名追杀、爆未绑定物品、禁交易/摆摊/存仓/丢弃/收益/兑换）；\n4. 红名仅可通过每日任务消除（每完成1个日常消1点，约10天满日常消1次击杀）。"
    )
}

/// Outcome of the client checks before `C2sSetPkMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwitchCheck {
    /// The mode did not change: send nothing.
    Unchanged,
    /// Refused locally with this source message.
    Refused(&'static str),
    /// Send the request.
    Send,
}

/// `KmGame::SetPkMode` (GameClient GameMain.cpp:2417-2438). `timer_ms` is the
/// source `m_PkTimer`: `Passed` both tests and restarts it, before the level
/// check, so a refused 仇杀 still restarts the interval.
pub fn check_switch(
    current: u8,
    requested: u8,
    level: i64,
    now_ms: u64,
    timer_ms: &mut Option<u64>,
) -> SwitchCheck {
    if current == requested || requested > FEUD {
        return SwitchCheck::Unchanged;
    }
    let passed = timer_ms.is_none_or(|last| now_ms.saturating_sub(last) >= SWITCH_INTERVAL_MS);
    if !passed {
        return SwitchCheck::Refused(crate::tr!("切换一次PK模式最少间隔3分钟"));
    }
    *timer_ms = Some(now_ms);
    if requested == FEUD && level < FEUD_MIN_LEVEL {
        return SwitchCheck::Refused(crate::tr!("三飞80级以上才可开启仇杀模式"));
    }
    SwitchCheck::Send
}

/// Legacy helper kept for compatibility; prefer [`meets_feud_level`].
pub fn feud_level(level: i64, ascended: bool) -> i64 {
    if ascended {
        level
    } else {
        level.min(FEUD_MIN_LEVEL - 1)
    }
}

/// 3.0.8 仇杀 level floor matching the server's `social::meets_feud_level`:
/// 3rd ascension level 80 (`三飞80级`) or higher ascension (`四飞`+).
pub fn meets_feud_level(level: i64, class: crate::world::AscensionClass) -> bool {
    use crate::world::AscensionClass;
    matches!(class, AscensionClass::Fourth | AscensionClass::Fifth)
        || (matches!(class, AscensionClass::Third) && level >= FEUD_MIN_LEVEL)
}

/// At least one ascension (一飞 or later).
pub fn is_ascended(class: crate::world::AscensionClass) -> bool {
    use crate::world::AscensionClass;
    !matches!(class, AscensionClass::Unspecified | AscensionClass::Mortal)
}

/// `KmGame::BeginLogout`: a PK mode outside a town map delays leaving.
pub fn logout_needs_countdown(pk_mode: u8, map_pk_mode: u8) -> bool {
    pk_mode != PEACE && map_pk_mode != 0
}

/// 3.0.8 red-name value (`honor_v2 >= 1` marks a character red).
pub const CLIENT_RED_NAME_VALUE: i64 = 1;

/// Client `KmNpc::IsCanPk` (blade2/src/KmNpc.cpp:1792-1845): whether a
/// clicked player (or a player's pet / summon, judged by its owner) is
/// attacked (`KmNpc::DoWithObject` → `AttackObject`) instead of followed.
/// The server's `IsCanPk` stays authoritative.
pub fn can_pk(world: &crate::WorldSnapshot, target: &crate::Entity) -> bool {
    // 查找宠物召唤的主人: the hero is not in the remote list, so the hero's
    // own pet never finds an owner.
    let target = match target.kind.as_str() {
        "player" => target,
        "pet" | "summon" => match world
            .entities
            .iter()
            .find(|entity| entity.kind == "player" && entity.name == target.owner_name)
        {
            Some(owner) => owner,
            None => return false,
        },
        _ => return false,
    };
    // 队友不能PK
    if world
        .team
        .members
        .iter()
        .any(|member| member.name == target.name)
    {
        return false;
    }
    let me = &world.char;
    let my_pk = i64::from(me.pk_mode);
    // 切磋模式PK (before the map check: towns allow mutual 切磋)
    if my_pk == i64::from(DUEL) && target.pk == i64::from(DUEL) {
        return true;
    }
    let same_guild = !me.guild_name.is_empty() && me.guild_name == target.guild_name;
    match world.map_pk_mode {
        // 3.0.8 safe cities: any white player may attack a red player (unless same guild/partner).
        0 => {
            target.honor >= CLIENT_RED_NAME_VALUE && !same_guild && me.partner != target.name
        }
        // 练级地图活动地图: attacking red/feud targets is open to all; initiating feud on white requires 3飞80.
        1 | 2 => {
            if same_guild || me.partner == target.name {
                return false;
            }
            if target.honor >= CLIENT_RED_NAME_VALUE || target.pk == i64::from(FEUD) {
                true
            } else {
                (my_pk == i64::from(FEUD) || me.honor >= CLIENT_RED_NAME_VALUE)
                    && meets_feud_level(me.level, me.asc_class)
            }
        }
        // 帮派比武地图
        3 => !same_guild,
        // 个人比武地图
        4 => true,
        _ => false,
    }
}

/// Which exit the countdown ends in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogoutKind {
    Quit,
    ReturnToLogin,
}

/// One step of the countdown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LogoutStep {
    /// Not yet time for the next pass.
    Wait,
    /// `N秒后退出游戏……`.
    Line(String),
    /// Leave now.
    Leave(LogoutKind),
}

/// Source `m_LogoutTimer` and its one-second `BeginLogout` passes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LogoutCountdown {
    pub kind: LogoutKind,
    remaining: u8,
    next_ms: u64,
}

impl LogoutCountdown {
    /// `m_LogoutTimer = 6`; the first pass runs at once.
    pub fn start(kind: LogoutKind, now_ms: u64) -> Self {
        Self {
            kind,
            remaining: LOGOUT_COUNTDOWN_SECS,
            next_ms: now_ms,
        }
    }

    /// The second the last line announced (`N秒后退出游戏……`), for status
    /// displays: the first pass at `start` shows 6.
    pub fn shown_seconds(&self) -> u8 {
        self.remaining.saturating_add(1).min(LOGOUT_COUNTDOWN_SECS)
    }

    /// One `BeginLogout` pass when due: leave when the timer reached zero
    /// or the PK mode / map no longer requires waiting.
    pub fn poll(&mut self, now_ms: u64, pk_mode: u8, map_pk_mode: u8) -> LogoutStep {
        if now_ms < self.next_ms {
            return LogoutStep::Wait;
        }
        if self.remaining == 0 || !logout_needs_countdown(pk_mode, map_pk_mode) {
            return LogoutStep::Leave(self.kind);
        }
        let line = crate::tr!("{}秒后退出游戏……", self.remaining);
        self.remaining -= 1;
        self.next_ms = now_ms.saturating_add(LOGOUT_STEP_MS);
        LogoutStep::Line(line)
    }
}

/// `KmGame::CancelLogout` notice.
pub fn logout_cancelled_text() -> &'static str {
    crate::tr!("你取消了退出游戏")
}

// ── Desktop HUD reducer half (`UiModel::pk`, `UiEvent::Pk`) ──

/// HUD PK events of the desktop UI model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PkUiEvent {
    /// PK menu row 0..2 (`PkMenu.cpp:52-55` → `KmGame::SetPkMode`).
    Select(u8),
    /// One frame of the source `m_LogoutTimer` (`BeginLogout` once a second).
    LogoutTick,
    /// Source `CancelLogout`: a ground click stops a pending exit countdown.
    CancelLogout,
    /// Source `KmGame::ShowExit`, the in-game Esc (see `show_exit`).
    ShowExit { standing: bool },
}

/// PK state of the desktop UI model. The shell mirrors `mode`, `char_level`
/// and `map_pk_mode` from the authoritative world every frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PkUiState {
    /// Optimistic source PK mode, reconciled by the authoritative PK update.
    pub mode: u8,
    pub char_level: i64,
    /// The character has ascended at least once.
    pub ascended: bool,
    /// Character's ascension class (3.0.8 requires Third lv80+ or Fourth for 仇杀).
    pub asc_class: crate::world::AscensionClass,
    /// Remaining online milliseconds of the 3.0.8 24h 仇杀 lock (`0` when unlocked).
    pub feud_lock_remaining_ms: u64,
    /// Authoritative 3.0.8 red-name flag (`honor_v2 >= 1`).
    pub is_red: bool,
    /// Source `KsMap::m_PkMode` of the current map.
    pub map_pk_mode: u8,
    /// Source `KmGame::m_PkTimer` (last passed check, `UiModel::clock_ms`).
    pub switch_timer_ms: Option<u64>,
    /// Source `m_LogoutTimer`: an exit delayed by a PK mode outside town.
    pub logout_countdown: Option<LogoutCountdown>,
}

impl PkUiState {
    pub fn sync(&mut self, world: &crate::world::WorldSnapshot) {
        self.mode = world.char.pk_mode;
        self.char_level = world.char.level;
        self.ascended = is_ascended(world.char.asc_class);
        self.asc_class = world.char.asc_class;
        self.feud_lock_remaining_ms = world.char.feud_lock_remaining_ms;
        self.is_red = world.char.is_red;
        self.map_pk_mode = world.map_pk_mode;
    }
}

fn logout_action(kind: LogoutKind) -> crate::ServerAction {
    match kind {
        LogoutKind::Quit => crate::ServerAction::Quit,
        LogoutKind::ReturnToLogin => crate::ServerAction::ReturnToLogin,
    }
}

/// Source `KmGame::CancelLogout`.
fn cancel_logout(model: &mut crate::UiModel) {
    if model.pk.logout_countdown.take().is_some() {
        model.chat_notice = Some(logout_cancelled_text().into());
    }
}

/// Source `UseQuickSkill` / `UseQuickItem` also cancel a pending exit.
pub(crate) fn cancel_on(model: &mut crate::UiModel, event: &crate::UiEvent) {
    if matches!(
        event,
        crate::UiEvent::QuickSkill(0..=9) | crate::UiEvent::QuickItem(_)
    ) {
        cancel_logout(model);
    }
}

/// Source `KmGame::BeginLogout` for 退出: leave at once unless a PK
/// mode is on outside a town map, which starts the six-second countdown.
pub(crate) fn begin_logout(
    model: &mut crate::UiModel,
    kind: LogoutKind,
    out: &mut Vec<crate::ServerAction>,
) {
    let state = model.pk;
    if !logout_needs_countdown(state.mode, state.map_pk_mode) {
        model.pk.logout_countdown = None;
        out.push(logout_action(kind));
        return;
    }
    let mut countdown = LogoutCountdown::start(kind, model.clock_ms);
    if let LogoutStep::Line(text) = countdown.poll(model.clock_ms, state.mode, state.map_pk_mode) {
        model.chat_notice = Some(text);
    }
    model.pk.logout_countdown = Some(countdown);
}

/// Reducer arm of `UiEvent::Pk`.
pub(crate) fn reduce(
    model: &mut crate::UiModel,
    event: PkUiEvent,
    out: &mut Vec<crate::ServerAction>,
) {
    match event {
        PkUiEvent::Select(mode) => {
            model.hud_popup = None;
            let state = &mut model.pk;
            if state.feud_lock_remaining_ms > 0 && mode != FEUD {
                let rem = format_lock_remaining(state.feud_lock_remaining_ms);
                model.chat_notice = Some(crate::tr!("仇杀模式锁定中（剩余在线时间{}），锁定期间无法切换PK模式", rem));
                return;
            }
            let effective_level = if meets_feud_level(state.char_level, state.asc_class) { FEUD_MIN_LEVEL } else { 0 };
            match check_switch(state.mode, mode, effective_level, model.clock_ms, &mut state.switch_timer_ms) {
                SwitchCheck::Unchanged => {}
                SwitchCheck::Refused(text) => model.chat_notice = Some(text.into()),
                SwitchCheck::Send if mode == FEUD => model.modal = Some(crate::Modal::Confirm {
                    owner: crate::ModalOwner::Shared,
                    msg: feud_confirm_text().into(),
                    on_ok: crate::ServerAction::SetPkMode(FEUD),
                }),
                SwitchCheck::Send => out.push(crate::ServerAction::SetPkMode(mode)),
            }
        }
        PkUiEvent::LogoutTick => {
            let state = model.pk;
            let Some(mut countdown) = state.logout_countdown else { return };
            match countdown.poll(model.clock_ms, state.mode, state.map_pk_mode) {
                LogoutStep::Wait => {}
                LogoutStep::Line(text) => model.chat_notice = Some(text),
                LogoutStep::Leave(kind) => { model.pk.logout_countdown = None; out.push(logout_action(kind)); return; }
            }
            model.pk.logout_countdown = Some(countdown);
        }
        PkUiEvent::CancelLogout => cancel_logout(model),
        PkUiEvent::ShowExit { standing } => crate::show_exit::show_exit(model, standing, out),
    }
}

#[cfg(test)]
#[path = "pk_mode_tests.rs"]
mod tests;
