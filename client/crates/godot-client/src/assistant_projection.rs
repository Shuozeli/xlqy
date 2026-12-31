//! What the 仙侣助手 sheet shows about running: whether 开始挂机 works now, why
//! not, why the last run stopped, and the hourly averages. Every rule is the
//! desktop window's (`screen_ui/assistant/window/controls.rs`); this only
//! names the answers for the phone.

use std::hash::{Hash, Hasher};

use serde_json::{json, Value};
use xlqy_app::{AssistantAsked, AssistantNotes, WaitNote};

use crate::assistant::{AssistantPhase, AssistantServerStatus};
use xlqy_core::assistant::{items::ItemContainer, statistics};

/// The start/stop button and the lines beside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RunControl {
    /// The button does something now.
    pub enabled: bool,
    /// Why it does not, or what the server answered to the last request.
    pub reason: String,
    /// Why the last run ended.
    pub stopped: &'static str,
}

pub(crate) fn run_control(status: &AssistantServerStatus) -> RunControl {
    RunControl {
        enabled: match status.asked {
            AssistantAsked::Nothing => status.can_stop() || status.can_start(),
            // A start can be taken back; a stop is on its way already.
            asked => asked == AssistantAsked::Start,
        },
        reason: match status.asked {
            AssistantAsked::Nothing => blocked_reason(status).unwrap_or_default(),
            _ => String::new(),
        },
        stopped: if status.run_checkbox_checked {
            ""
        } else {
            status.stop_reason.label().unwrap_or_default()
        },
    }
}

/// The waiting notices of the sheet; `LoadingRing.gd` draws them.
pub(crate) fn waits(notes: &AssistantNotes) -> Value {
    let doing = |note: Option<WaitNote>| note.map_or("", |note| note.doing);
    json!({
        "run": doing(notes.run),
        "save": doing(notes.saving),
        "stats": doing(notes.statistics),
        "veil": doing(notes.veil()),
        "line": notes.line().map_or("", |note| note.text),
    })
}

fn blocked_reason(status: &AssistantServerStatus) -> Option<String> {
    if status.can_stop() {
        return None;
    }
    let editor = &status.config_editor;
    if let Some(error) = editor.validation_error() {
        return Some(error.to_owned());
    }
    if !status.synchronized {
        return Some(xlqy_core::tr!("尚未同步服务端配置").to_owned());
    }
    if !matches!(status.phase, AssistantPhase::Idle | AssistantPhase::Exchanging) {
        return Some(status.phase.label().to_owned());
    }
    if !editor.saved_bindings_ready() {
        // The draft is fine, the settings the server holds are not.
        return Some("改动还没有应用，先点「应用设置」".to_owned());
    }
    status
        .control_error()
        .map(xlqy_core::action_feedback::rejection_message)
}

/// Everything [`run_control`] shows; a change publishes the section again.
pub(crate) fn hash_run<H: Hasher>(status: &AssistantServerStatus, h: &mut H) {
    let editor = &status.config_editor;
    (status.synchronized, editor.initialized, editor.config_version).hash(h);
    editor.saved_bindings_ready().hash(h);
    editor.validation_error().hash(h);
    (status.phase.wire(), status.run_checkbox_checked, status.asked).hash(h);
    status.notes.hash(h);
    status.stop_reason.label().hash(h);
    status.last_control_kind.hash(h);
    status.last_control_reason.hash(h);
}

/// 平均每小时获得经验 / 元神, the two lines of the desktop's 统计 page the
/// sheet does not have in its own layout. Empty until a second has run.
pub(crate) fn hourly_lines(stats: &statistics::Snapshot) -> Vec<String> {
    statistics::project(stats, true, false, "")
        .lines
        .into_iter()
        .filter(|line| matches!(line.id.as_str(), "experience_hourly" | "numen_hourly"))
        .map(|line| line.text)
        .collect()
}

/// 使用 and 卖掉 work on the bag alone (desktop `assistant/items/actions.rs`).
pub(crate) fn can_activate(container: ItemContainer) -> bool {
    container == ItemContainer::Bag
}

/// The nine columns of the desktop list with their titles, in its order.
pub(crate) fn item_columns(columns: &[String; 9]) -> Value {
    xlqy_core::assistant::items::ITEM_COLUMNS
        .iter()
        .zip(columns)
        .map(|(title, text)| json!([xlqy_core::i18n::tr_ui(title), text]))
        .collect()
}

#[cfg(test)]
#[path = "assistant_projection_tests.rs"]
mod tests;
