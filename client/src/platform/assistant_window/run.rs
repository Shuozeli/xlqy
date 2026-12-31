use crate::assistant::{ui::AssistantUiAction, AssistantPhase, AssistantServerStatus};
use xlqy_app::AssistantAsked;
use xlqy_core::assistant::window::WindowCommand;

/// Checkbox and global shortcut share the same authoritative eligibility gates.
/// This never applies an unsaved draft.
pub(super) fn action(
    command: WindowCommand,
    status: &AssistantServerStatus,
) -> Option<AssistantUiAction> {
    match command {
        WindowCommand::ToggleRun => toggle_target(status).and_then(|run| run_edge(run, status)),
        WindowCommand::Run(run) => run_edge(run, status),
        WindowCommand::Sync
        | WindowCommand::Apply
        | WindowCommand::Reload
        | WindowCommand::ImportFile
        | WindowCommand::ExportFile => None,
    }
}

fn run_edge(run: bool, status: &AssistantServerStatus) -> Option<AssistantUiAction> {
    match (run, status.asked) {
        // A click while a start is under way takes it back; one while a stop
        // is under way changes nothing.
        (false, AssistantAsked::Start) => return Some(AssistantUiAction::Stop),
        (_, AssistantAsked::Nothing) => {}
        _ => return None,
    }
    match run {
        false if status.can_stop() => Some(AssistantUiAction::Stop),
        true if status.can_start() => Some(AssistantUiAction::Start),
        _ => None,
    }
}

/// GameMain.cpp:407-411 sets `RunCheck->Checked = !IsRunning()`. VCL OnClick
/// fires only when that changes the checkbox, so Ctrl+K is a no-op when the
/// checkbox already equals the target (`m_Running` stays true during an
/// exchange and false after one, independently of the checkbox).
fn toggle_target(status: &AssistantServerStatus) -> Option<bool> {
    if status.asked != AssistantAsked::Nothing {
        return Some(status.asked == AssistantAsked::Stop);
    }
    if status.phase == AssistantPhase::Unknown {
        return None;
    }
    let target = status.phase == AssistantPhase::Idle;
    (target != status.run_checkbox_checked).then_some(target)
}

#[cfg(test)]
#[path = "run_tests.rs"]
mod tests;
