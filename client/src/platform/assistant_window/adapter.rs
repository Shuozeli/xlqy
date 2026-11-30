use super::begin_apply;
use xlqy_core::{
    assistant::window::{WindowCommand, WindowEvent},
    UiEvent, UiModel,
};

pub(crate) fn dispatch(command: WindowCommand, model: &mut UiModel) {
    if command == WindowCommand::ImportFile {
        super::config_file::import();
        return;
    }
    if command == WindowCommand::ExportFile {
        super::config_file::export();
        return;
    }
    if command == WindowCommand::Reload {
        crate::assistant::ui::apply(crate::assistant::ui::AssistantUiAction::Reload);
        return;
    }
    if command != WindowCommand::Apply {
        let action = super::run::action(command, &crate::ASSISTANT_SERVER_VIEW.lock().unwrap());
        if let Some(action) = action {
            crate::assistant::ui::apply(action);
        }
        return;
    }
    let mut view = crate::ASSISTANT_SERVER_VIEW.lock().unwrap();
    let request =
        crate::ASSISTANT_CLIENT_REQUEST_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    match begin_apply(&mut view.config_editor, request) {
        Ok(()) => {
            // ApplyToIniFile writes CheckBox15 into the stored 生命显示 key
            // and into GpOption->m_DrawLifeNum in the same step.
            view.config_editor.draft.show_life =
                xlqy_core::assistant::project_assistant(&model.assistant).show_life;
            xlqy_core::reduce(
                model,
                UiEvent::AssistantWindow(WindowEvent::Applying(request)),
            );
            let payload = config_payload(&view, request);
            if crate::net::try_send_bytes(&payload).is_err() {
                view.config_editor
                    .apply_control_result(request, 2, "连接已断开");
                super::finish(request, false);
            }
        }
        Err(error) => {
            view.config_editor.feedback = error.into();
        }
    }
}

/// The typed save for the editor's current draft (Apply and file import).
pub(super) fn config_payload(
    view: &crate::assistant::AssistantServerStatus,
    request: u64,
) -> Vec<u8> {
    let run_id = if view.phase == crate::assistant::AssistantPhase::Idle {
        0
    } else {
        view.run_id
    };
    view.config_editor
        .encode_save(request, run_id, view.runtime_revision)
}
