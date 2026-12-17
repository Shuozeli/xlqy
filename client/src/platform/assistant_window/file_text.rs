//! 保存设置 / 读取设置 without the file picker: the bytes of `config.cfg` for
//! the last applied settings, and loading such a file. The browser and the
//! phone each bring their own picker.

/// Original Button15. `KmIniFile::Save` writes ANSI (GBK) bytes, not UTF-8.
pub(crate) fn saved_bytes() -> Result<Vec<u8>, String> {
    let status = crate::ASSISTANT_SERVER_VIEW.lock().unwrap();
    if !status.config_editor.initialized {
        return Err(xlqy_core::tr!("尚未同步服务端配置").into());
    }
    crate::assistant::config_file::encode_file(&status.config_editor.saved, &status.statistics)
}

/// Original Button14: the file's settings take effect at once.
pub(crate) fn load(source: &str) -> Result<(), String> {
    use std::sync::atomic::Ordering::Relaxed;
    let imported = crate::assistant::config_file::decode(source)?;
    let config_request = crate::ASSISTANT_CLIENT_REQUEST_ID.fetch_add(1, Relaxed);
    let statistics_request = crate::ASSISTANT_CLIENT_REQUEST_ID.fetch_add(1, Relaxed);
    let show_life = super::import::apply_import(
        &mut crate::ASSISTANT_SERVER_VIEW.lock().unwrap(),
        imported,
        config_request,
        statistics_request,
        crate::net::try_send_bytes,
    )?;
    super::queue::imported(show_life);
    Ok(())
}
