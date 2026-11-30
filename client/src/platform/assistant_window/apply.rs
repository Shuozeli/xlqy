use crate::assistant::AssistantConfigEditor;

pub(crate) fn clear_session(status: &mut crate::assistant::AssistantServerStatus) {
    // Drafts, pending requests and run status belong to the old account.
    // A new authoritative snapshot must initialize the next session.
    *status = Default::default();
}

pub(crate) fn begin_apply(
    editor: &mut AssistantConfigEditor,
    request_id: u64,
) -> Result<(), &'static str> {
    if editor.saving {
        return Err("正在等待服务端确认");
    }
    if let Some(error) = editor.validation_error() {
        return Err(error);
    }
    // Button4Click always calls SaveConfig, including unchanged/empty settings.
    editor.begin_save(request_id)
}
