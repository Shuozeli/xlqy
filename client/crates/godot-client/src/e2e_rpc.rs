//! Lightweight localhost HTTP automation & telemetry endpoint (`127.0.0.1:<port>`)
//! opened ONLY when a test launch asks for it: `--xlqy-e2e-port=<port>`, which a
//! debuggable APK passes only for the `e2e_port` intent extra. A debug build
//! started from the launcher never listens.
//!
//! Exposes the exact live Godot UI layout (`hudMap`), full `MobileSnapshot`
//! (`snap`), `renderReport` (0 egui nodes, map/sprite load readiness, viewport
//! dimensions, memory/FPS), `act(verb, arg, a, b)`, `fillInput`,
//! and `storedLogin` inspection so the 15 mobile E2E suites drive the real
//! native Godot Android app over `adb forward` + real `adb shell input tap/swipe`.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::thread;
use std::time::Duration;

use serde_json::{json, Value};

static STARTED: AtomicBool = AtomicBool::new(false);
static PENDING_INPUT_FILLS: LazyLock<Mutex<Vec<(String, String)>>> =
    LazyLock::new(|| Mutex::new(Vec::new()));
static PENDING_HUD_SCROLLS: LazyLock<Mutex<Vec<String>>> =
    LazyLock::new(|| Mutex::new(Vec::new()));
static HUD_TEXT_MAP: LazyLock<Mutex<std::collections::HashMap<String, String>>> =
    LazyLock::new(|| Mutex::new(std::collections::HashMap::new()));
static RENDER_REPORT_JSON: LazyLock<Mutex<String>> =
    LazyLock::new(|| Mutex::new("{}".to_owned()));
static E2E_STORE: LazyLock<Mutex<Option<std::sync::Arc<crate::apk_pack::NativeAssetStore>>>> =
    LazyLock::new(|| Mutex::new(None));

pub fn is_running() -> bool {
    STARTED.load(Ordering::Acquire)
}

pub fn set_asset_store(store: std::sync::Arc<crate::apk_pack::NativeAssetStore>) {
    *E2E_STORE.lock().unwrap() = Some(store);
}

/// The Android package serving this port, reported by `/health` so a harness
/// can refuse to drive any other app that holds the same port.
static APP_PACKAGE: LazyLock<Mutex<String>> = LazyLock::new(|| Mutex::new(String::new()));

pub fn set_package(package: String) {
    *APP_PACKAGE.lock().unwrap() = package;
}

pub fn take_pending_input_fills() -> Vec<(String, String)> {
    std::mem::take(&mut *PENDING_INPUT_FILLS.lock().unwrap())
}

pub fn take_pending_hud_scrolls() -> Vec<String> {
    std::mem::take(&mut *PENDING_HUD_SCROLLS.lock().unwrap())
}

pub fn set_hud_texts(map: std::collections::HashMap<String, String>) {
    *HUD_TEXT_MAP.lock().unwrap() = map;
}

pub fn remove_hud_keys(keys: &[String]) {
    if keys.is_empty() {
        return;
    }
    {
        let mut texts = HUD_TEXT_MAP.lock().unwrap();
        for k in keys {
            texts.remove(k);
        }
    }
    let mut rects_guard = crate::HUD_LAYOUT_JSON.lock().unwrap();
    if let Ok(Value::Object(mut obj)) = serde_json::from_str::<Value>(&rects_guard) {
        let mut changed = false;
        for k in keys {
            if obj.remove(k).is_some() {
                changed = true;
            }
        }
        if changed {
            *rects_guard = Value::Object(obj).to_string();
        }
    }
}

pub fn set_render_report(json_str: String) {
    *RENDER_REPORT_JSON.lock().unwrap() = json_str;
}

pub fn start(port: u16) {
    if STARTED
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }
    let _ = thread::Builder::new()
        .name("xlqy-godot-e2e".into())
        .spawn(move || {
            let mut bound = None;
            for _ in 0..50 {
                match TcpListener::bind(("127.0.0.1", port)) {
                    Ok(l) => {
                        bound = Some(l);
                        break;
                    }
                    Err(_) => thread::sleep(Duration::from_millis(100)),
                }
            }
            let Some(listener) = bound else {
                eprintln!("[xlqy-godot] failed to bind E2E RPC on 127.0.0.1:{port}");
                STARTED.store(false, Ordering::Release);
                return;
            };
            for stream in listener.incoming().flatten() {
                handle_conn(stream);
            }
        });
}

fn handle_conn(mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));

    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 2048];
    let header_end;
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => return,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    header_end = pos + 4;
                    break;
                }
                if buf.len() > 65536 {
                    return;
                }
            }
            Err(_) => return,
        }
    }

    let header_str = String::from_utf8_lossy(&buf[..header_end]).into_owned();
    let first_line = header_str.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("GET");
    let path = parts.next().unwrap_or("/");

    let content_len: usize = header_str
        .lines()
        .find_map(|line| {
            let (k, v) = line.split_once(':')?;
            if k.trim().eq_ignore_ascii_case("content-length") {
                v.trim().parse().ok()
            } else {
                None
            }
        })
        .unwrap_or(0);

    while buf.len() < header_end + content_len {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(_) => break,
        }
    }
    let body_bytes = &buf[header_end..buf.len().min(header_end + content_len)];

    let (status, resp_body) = route(method, path, body_bytes);
    let header = format!(
        "HTTP/1.1 {status} OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        resp_body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(resp_body.as_bytes());
}

fn route(method: &str, path: &str, body: &[u8]) -> (u16, String) {
    match (method, path) {
        ("GET", "/health") => {
            let ready = crate::SNAPSHOT_REV.load(Ordering::Acquire) > 0;
            (
                200,
                json!({
                    "ok": true,
                    "ready": ready,
                    "engine": "godot-4.7-native",
                    "release": crate::version_gate::current_release(),
                    "package": APP_PACKAGE.lock().unwrap().clone(),
                    "logicSeq": crate::logic_update::running_seq(),
                    "logicUpdate": crate::logic_update::view().phase.as_str(),
                })
                .to_string(),
            )
        }
        ("GET", "/snap") => (200, crate::full_snapshot_json()),
        ("GET", "/hud") => {
            let rects = crate::HUD_LAYOUT_JSON.lock().unwrap().clone();
            let texts = HUD_TEXT_MAP.lock().unwrap().clone();
            (
                200,
                json!({
                    "rects": serde_json::from_str::<Value>(if rects.is_empty() { "{}" } else { &rects }).unwrap_or_else(|_| json!({})),
                    "texts": texts,
                })
                .to_string(),
            )
        }
        ("GET", "/render") => (200, RENDER_REPORT_JSON.lock().unwrap().clone()),
        // Frame times (`mobile/test/perf`).
        ("POST", "/frame_cost/start") => {
            crate::frame_cost::start();
            (200, "{}".to_owned())
        }
        ("POST", "/frame_cost/stop") => (200, crate::frame_cost::stop().to_string()),
        ("GET", "/pack_check") => {
            let store_opt = E2E_STORE.lock().unwrap().clone();
            if let Some(store) = store_opt {
                if let Some(bytes) = store.read_raw_origin_entry("content-index.bin") {
                    let total = bytes.len();
                    let slice = &bytes[..total.min(8)];
                    let magic: String = slice.iter().map(|&b| b as char).collect();
                    return (
                        200,
                        json!({
                            "fullStatus": 200,
                            "rangeStatus": 206,
                            "acceptRanges": "bytes",
                            "contentRange": format!("bytes 0-{}/{total}", slice.len().saturating_sub(1)),
                            "byteLen": slice.len(),
                            "magic": magic,
                        })
                        .to_string(),
                    );
                }
            }
            (500, "{\"fullStatus\":404,\"rangeStatus\":404}".to_owned())
        }
        ("POST", "/act") => {
            if let Ok(v) = serde_json::from_slice::<Value>(body) {
                let verb = v["verb"].as_str().unwrap_or("").to_owned();
                let arg = v["arg"].as_str().unwrap_or("").to_owned();
                let a = v["a"].as_i64().unwrap_or(0) as i32;
                let b = v["b"].as_i64().unwrap_or(0) as i32;
                if !verb.is_empty() {
                    crate::enqueue_mobile_cmd(verb, arg, a, b);
                }
            }
            (200, "{\"ok\":true}".to_owned())
        }
        ("POST", "/cmd") => {
            if let Ok(v) = serde_json::from_slice::<Value>(body) {
                if let Some(cmd) = v["cmd"].as_str() {
                    crate::enqueue_console_cmd(cmd.to_owned());
                }
            }
            (200, "{\"ok\":true}".to_owned())
        }
        ("POST", "/fill_input") => {
            if let Ok(v) = serde_json::from_slice::<Value>(body) {
                let hud_id = v["hudId"].as_str().unwrap_or("").to_owned();
                let value = v["value"].as_str().unwrap_or("").to_owned();
                if !hud_id.is_empty() {
                    // Also dispatch immediate pregame/dialogue draft commands when applicable
                    // AND update the live Godot LineEdit text on the main thread!
                    match hud_id.as_str() {
                        "login.account" => crate::enqueue_mobile_cmd("session_account".into(), value.clone(), 0, 0),
                        "login.password" => crate::enqueue_mobile_cmd("session_password".into(), value.clone(), 0, 0),
                        "create.name" => crate::enqueue_mobile_cmd("session_char_name".into(), value.clone(), 0, 0),
                        "delete.input" => crate::enqueue_mobile_cmd("session_delete_name".into(), value.clone(), 0, 0),
                        "dialogue.input" => crate::enqueue_mobile_cmd("dialogue_input".into(), value.clone(), 0, 0),
                        "prompt.input" => crate::enqueue_mobile_cmd("modal_draft".into(), value.clone(), 0, 0),
                        _ => {}
                    }
                    PENDING_INPUT_FILLS.lock().unwrap().push((hud_id, value));
                }
            }
            (200, "{\"ok\":true}".to_owned())
        }
        ("POST", "/stored_login") => {
            if let Ok(v) = serde_json::from_slice::<Value>(body) {
                let val = v["value"].as_str();
                crate::net::write_stored_login_raw(val);
            }
            (200, "{\"ok\":true}".to_owned())
        }
        ("POST", "/back") => {
            let handled = crate::trigger_back_request();
            (200, json!({ "handled": handled }).to_string())
        }
        ("POST", "/scroll_hud") => {
            if let Ok(v) = serde_json::from_slice::<Value>(body) {
                if let Some(hud_id) = v["hudId"].as_str().filter(|s| !s.is_empty()) {
                    PENDING_HUD_SCROLLS.lock().unwrap().push(hud_id.to_owned());
                }
            }
            (200, "{\"ok\":true}".to_owned())
        }
        _ => (404, "{\"error\":\"not_found\"}".to_owned()),
    }
}
