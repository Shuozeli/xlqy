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
    if command == WindowCommand::Sync || command == WindowCommand::Reload {
        request_server_sync(command == WindowCommand::Reload);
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
                    .apply_control_result(request, 2, xlqy_core::tr!("连接已断开"));
                super::finish(request, false);
            }
        }
        Err(error) => {
            view.config_editor.feedback = error.into();
        }
    }
}

/// Request a fresh authoritative `S2cAssistantSnapshot` from the server.
/// Used both on every Assistant window open (`WindowCommand::Sync`) and on
/// explicit reload (`WindowCommand::Reload`), keeping the server as single
/// source of truth and discarding any stale local draft.
pub(crate) fn request_server_sync(explicit_reload: bool) {
    let mut view = crate::ASSISTANT_SERVER_VIEW.lock().unwrap();
    let request_id =
        crate::ASSISTANT_CLIENT_REQUEST_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    view.config_editor.begin_sync();
    let payload = xlqy_wire::encode_assistant_snapshot_request(request_id);
    if crate::net::try_send_bytes(&payload).is_err() {
        if explicit_reload {
            view.config_editor.revert();
        } else {
            view.config_editor.cancel_sync("");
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
