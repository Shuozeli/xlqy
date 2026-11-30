//! Desktop 读取设置: the GBK config-file import is a whole-file save.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use xlqy_wire::{assistant_editor::AssistantConfigEditor, AssistantConfigState};

/// Original Button14: `m_IniFile.Load(file)` replaces the INI the running
/// assistant reads, then `GetFromIniFile` refreshes the form. The loaded
/// settings take effect at once, without Button4 (应用设置). Here the live
/// configuration is server-owned, so the import becomes a real save of the
/// whole file, based on the newest server revision.
///
/// Fails closed without touching the draft when the file cannot be saved.
pub fn import_file(
    editor: &mut AssistantConfigEditor,
    config: AssistantConfigState,
    request_id: u64,
) -> Result<(), &'static str> {
    if !editor.initialized {
        return Err("尚未同步服务端配置");
    }
    if editor.saving {
        return Err("正在等待服务端确认");
    }
    let previous = (
        editor.draft.clone(),
        editor.base_revision,
        editor.dirty,
        editor.conflict,
    );
    editor.draft = config;
    editor.base_revision = editor.server_revision;
    editor.dirty = editor.draft != editor.saved;
    editor.conflict = false;
    if let Err(error) = editor.begin_save(request_id) {
        (
            editor.draft,
            editor.base_revision,
            editor.dirty,
            editor.conflict,
        ) = previous;
        return Err(error);
    }
    editor.filter_popup = None;
    editor.skill_picker = None;
    editor.feedback = xlqy_core::tr!(
        "已读取 {}，设置与助手统计立即生效，正在等待服务端确认",
        super::config_file::SOURCE_FILE_NAME
    );
    Ok(())
}

#[cfg(test)]
mod tests;
