//! Mobile UI command dispatcher.
//!
//! Translates touch intents queued from `window.__xlqyMobile.act(verb, arg, a, b)`
//! into typed `SessionEvent`, `UiEvent`, `Actions`, and `Walker` operations.

mod activity;
mod assistant;
mod attack_cycle;
mod bag;
mod character;
mod chat;
mod guild;
mod mail;
mod movement;
mod pending;
mod prompts;
mod session;
mod settings;
mod shop;
mod skills;
mod slots;
mod social;
mod stall;
mod steps;
mod tasks;
mod trade;
mod workshop;

pub use assistant::assistant_dirty;

use xlqy_movement::stick::StickAim;

use crate::{assistant_commands::HeldEdits, ui, Actions, MapGrid, Walker};

#[derive(Clone, Debug)]
pub struct MobileCmd {
    pub verb: String,
    pub arg: String,
    pub a: i32,
    pub b: i32,
}

#[derive(Default)]
pub struct MobileRuntimeState {
    pub stick_aim: Option<StickAim>,
    pub stick_was_active: bool,
    pub queued_quick_skill: Option<u32>,
    /// Mobile attack-button F1–F6 skill-cycle toggle and round-robin cursor.
    pub attack_skill_cycle: bool,
    pub attack_skill_cycle_cursor: Option<u8>,
    pub pending_autoplay_after_save: bool,
    pub pending_run_after_save: Option<bool>,
    pub pending_stats_action: Option<xlqy_core::assistant::statistics::Action>,
    pub pending_stats_unsent: bool,
    pub pending_stats_retries: u8,
    pub pending_stats_base_seq: u64,
    pub last_auto_stats_refresh_ms: u64,
    pub last_cursor_stash_rev: u64,
    pub last_cursor_stash_ms: u64,
    pub assistant_held: HeldEdits,
    /// 自动寻路 and 自动任务.
    pub guide: crate::guide::Guide,
    pub v3_pages: crate::v3_pages::V3Pages,
    pub(crate) chat_page: crate::chat_page::ChatPage,
    /// The guild member an open 职位/称号/开除/传位 box is about.
    pub prompt_member: Option<String>,
}

/// What a command reads and changes.
struct Context<'a> {
    state: &'a mut MobileRuntimeState,
    now_seconds: f64,
    session_events: &'a mut Vec<xlqy_app::SessionEvent>,
    world: &'a ui::WorldSnapshot,
    model: &'a mut ui::UiModel,
    walker: &'a mut Walker,
    grid: &'a MapGrid,
    actions: &'a mut Actions,
    ui_events: &'a mut Vec<ui::UiEvent>,
    dialogue_state: &'a mut crate::screen_ui::dialogue::DialogueState,
    /// 应用设置 was among the commands of this frame.
    apply_queued: &'a mut bool,
}

/// One group: `None` when the command was its own, the command back if not.
type Group = fn(MobileCmd, &mut Context) -> Option<MobileCmd>;

const IN_GAME: [Group; 17] = [
    movement::run,
    skills::run,
    bag::run,
    character::run,
    tasks::run,
    workshop::run,
    shop::run,
    chat::run,
    social::run,
    guild::run,
    trade::run,
    stall::run,
    assistant::run,
    mail::run,
    activity::run,
    settings::run,
    prompts::run,
];

#[allow(clippy::too_many_arguments)]
pub fn execute_commands(
    cmds: Vec<MobileCmd>,
    state: &mut MobileRuntimeState,
    in_game: bool,
    now_seconds: f64,
    session_events: &mut Vec<xlqy_app::SessionEvent>,
    world: &ui::WorldSnapshot,
    model: &mut ui::UiModel,
    walker: &mut Walker,
    grid: &MapGrid,
    actions: &mut Actions,
    ui_events: &mut Vec<ui::UiEvent>,
    dialogue_state: &mut crate::screen_ui::dialogue::DialogueState,
) {
    let mut context = Context {
        state,
        now_seconds,
        session_events,
        world,
        model,
        walker,
        grid,
        actions,
        ui_events,
        dialogue_state,
        apply_queued: &mut false,
    };
    let cmds = if in_game {
        pending::run(&mut context);
        steps::run(cmds, &mut context)
    } else {
        cmds
    };
    for cmd in cmds {
        let left = session::run(cmd, &mut context);
        if in_game {
            IN_GAME
                .iter()
                .try_fold(left, |cmd, run| Some(run(cmd?, &mut context)));
        }
    }
}

#[cfg(test)]
#[path = "../bag_shop_commands_tests.rs"]
mod bag_shop_commands_tests;

#[cfg(test)]
#[path = "attack_cycle_tests.rs"]
mod attack_cycle_tests;

#[cfg(test)]
#[path = "../mobile_commands_tests.rs"]
mod tests;
