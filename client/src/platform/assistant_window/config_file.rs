fn feedback(message: impl Into<String>) {
    crate::ASSISTANT_SERVER_VIEW
        .lock()
        .unwrap()
        .config_editor
        .feedback = message.into();
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn import() {
    feedback("读取设置仅在 Web 游戏中可用");
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn export() {
    feedback("保存设置仅在 Web 游戏中可用");
}

#[cfg(target_arch = "wasm32")]
pub(super) fn import() {
    if let Err(error) = open_import_picker() {
        feedback(format!("读取设置失败：{error}"));
    }
}

#[cfg(target_arch = "wasm32")]
fn open_import_picker() -> Result<(), String> {
    use wasm_bindgen::{closure::Closure, JsCast};
    use web_sys::{Event, FileReader, HtmlInputElement};

    let document = web_sys::window()
        .and_then(|window| window.document())
        .ok_or("浏览器文档不可用")?;
    let input: HtmlInputElement = document
        .create_element("input")
        .map_err(js_error)?
        .dyn_into()
        .map_err(|_| "无法创建文件选择器")?;
    input.set_type("file");
    input.set_accept(crate::assistant::config_file::SOURCE_FILE_ACCEPT);
    input
        .set_attribute("data-xlqy-assistant-config", "import")
        .map_err(js_error)?;
    document
        .body()
        .ok_or("浏览器页面未就绪")?
        .append_child(&input)
        .map_err(js_error)?;

    let picker = input.clone();
    let on_change = Closure::once_into_js(move |_: Event| {
        let result = picker
            .files()
            .and_then(|files| files.get(0))
            .ok_or_else(|| "未选择设置文件".to_string())
            .and_then(|file| {
                let reader = FileReader::new().map_err(js_error)?;
                let completed_reader = reader.clone();
                let on_load = Closure::once_into_js(move |_: Event| {
                    let result = completed_reader
                        .result()
                        .map_err(js_error)
                        .and_then(decode_text)
                        .and_then(|source| crate::assistant::config_file::decode(&source));
                    match result {
                        Ok(imported) => {
                            use std::sync::atomic::Ordering::Relaxed;
                            let config_request =
                                crate::ASSISTANT_CLIENT_REQUEST_ID.fetch_add(1, Relaxed);
                            let statistics_request =
                                crate::ASSISTANT_CLIENT_REQUEST_ID.fetch_add(1, Relaxed);
                            let applied = super::import::apply_import(
                                &mut crate::ASSISTANT_SERVER_VIEW.lock().unwrap(),
                                imported,
                                config_request,
                                statistics_request,
                                crate::net::try_send_bytes,
                            );
                            match applied {
                                Ok(show_life) => super::queue::imported(show_life),
                                Err(error) => feedback(format!("读取设置失败：{error}")),
                            }
                        }
                        Err(error) => feedback(format!("读取设置失败：{error}")),
                    }
                });
                reader.set_onload(Some(on_load.unchecked_ref()));
                reader.read_as_array_buffer(&file).map_err(js_error)
            });
        if let Err(error) = result {
            feedback(format!("读取设置失败：{error}"));
        }
        picker.remove();
    });
    input.set_onchange(Some(on_change.unchecked_ref()));
    let cancelled_picker = input.clone();
    let on_cancel = Closure::once_into_js(move |_: Event| {
        cancelled_picker.remove();
    });
    input.set_oncancel(Some(on_cancel.unchecked_ref()));
    input.click();
    Ok(())
}

#[cfg(target_arch = "wasm32")]
fn decode_text(value: wasm_bindgen::JsValue) -> Result<String, String> {
    use web_sys::{TextDecoder, TextDecoderOptions};

    let bytes = js_sys::Uint8Array::new(&value);
    let strict = TextDecoderOptions::new();
    strict.set_fatal(true);
    let utf8 = TextDecoder::new_with_label_and_options("utf-8", &strict).map_err(js_error)?;
    if let Ok(source) = utf8.decode_with_js_u8_array(&bytes) {
        return Ok(source);
    }
    TextDecoder::new_with_label("gb18030")
        .map_err(js_error)?
        .decode_with_js_u8_array(&bytes)
        .map_err(|_| "设置文件既不是 UTF-8 也不是 GB18030 文本".into())
}

#[cfg(target_arch = "wasm32")]
pub(super) fn export() {
    if let Err(error) = download() {
        feedback(format!("保存设置失败：{error}"));
    }
}

#[cfg(target_arch = "wasm32")]
fn download() -> Result<(), String> {
    use wasm_bindgen::{closure::Closure, JsCast};
    use web_sys::{Blob, HtmlAnchorElement, Url};

    let status = crate::ASSISTANT_SERVER_VIEW.lock().unwrap().clone();
    if !status.config_editor.initialized {
        return Err("尚未同步服务端配置".into());
    }
    // Original KmIniFile::Save writes ANSI (GBK) bytes, not UTF-8 text.
    let bytes = crate::assistant::config_file::encode_file(
        &status.config_editor.saved,
        &status.statistics,
    )?;
    let parts = js_sys::Array::new();
    parts.push(&js_sys::Uint8Array::from(bytes.as_slice()));
    let blob = Blob::new_with_u8_array_sequence(&parts).map_err(js_error)?;
    let url = Url::create_object_url_with_blob(&blob).map_err(js_error)?;
    let document = web_sys::window()
        .and_then(|window| window.document())
        .ok_or("浏览器文档不可用")?;
    let anchor: HtmlAnchorElement = document
        .create_element("a")
        .map_err(js_error)?
        .dyn_into()
        .map_err(|_| "无法创建下载链接")?;
    anchor.set_href(&url);
    anchor.set_download(crate::assistant::config_file::SOURCE_FILE_NAME);
    anchor
        .set_attribute("data-xlqy-assistant-config", "export")
        .map_err(js_error)?;
    document
        .body()
        .ok_or("浏览器页面未就绪")?
        .append_child(&anchor)
        .map_err(js_error)?;
    anchor.click();
    anchor.remove();
    let cleanup_url = url.clone();
    let cleanup = Closure::once_into_js(move || {
        let _ = Url::revoke_object_url(&cleanup_url);
    });
    web_sys::window()
        .ok_or("浏览器窗口不可用")?
        .set_timeout_with_callback_and_timeout_and_arguments_0(cleanup.unchecked_ref(), 1000)
        .map_err(js_error)?;
    feedback("已保存 config.cfg（导出最后一次应用的设置）");
    Ok(())
}

#[cfg(target_arch = "wasm32")]
fn js_error(value: wasm_bindgen::JsValue) -> String {
    value
        .as_string()
        .unwrap_or_else(|| "浏览器接口调用失败".into())
}
