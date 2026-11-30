#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use crate::assistant::{
    config_file::ImportedFile, config_import::import_file, AssistantServerStatus,
};

/// Original Button14: one `m_IniFile.Load` replaces the settings and the
/// statistics sections together, and both take effect immediately. Nothing is
/// sent unless both the configuration and the statistics can be applied.
///
/// Returns the file's 生命显示 value for the form checkbox. Like the source,
/// the display itself still changes only on Apply (ApplyToIniFile).
pub(crate) fn apply_import(
    status: &mut AssistantServerStatus,
    imported: ImportedFile,
    config_request: u64,
    statistics_request: u64,
    mut send: impl FnMut(&[u8]) -> Result<(), &'static str>,
) -> Result<bool, String> {
    let statistics = crate::assistant::statistics::import_command(
        status,
        statistics_request,
        imported.statistics,
    )?;
    let show_life = imported.config.show_life;
    import_file(&mut status.config_editor, imported.config, config_request)?;
    let payload = super::adapter::config_payload(status, config_request);
    if send(&payload).is_err() {
        status
            .config_editor
            .apply_control_result(config_request, 2, "连接已断开");
        return Err("连接已断开".into());
    }
    crate::assistant::statistics::send_prepared_import(
        status,
        statistics_request,
        &statistics,
        send,
    )
    .map_err(|error| format!("设置已生效，但助手统计导入失败：{error}"))?;
    Ok(show_life)
}
