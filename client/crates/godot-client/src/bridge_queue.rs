//! What the screen and the game leave for each other.

use crate::CMDS;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    LazyLock, Mutex,
};

use crate::mobile_bridge;

pub(crate) static CMD_QUEUE: LazyLock<Mutex<Vec<mobile_bridge::commands::MobileCmd>>> =
    LazyLock::new(|| Mutex::new(Vec::new()));

pub(crate) static ACTIVE_SHEET: LazyLock<Mutex<String>> =
    LazyLock::new(|| Mutex::new("none".to_owned()));

pub static SNAPSHOT_REV: AtomicU64 = AtomicU64::new(0);

pub(crate) static LAST_DELTA_JSON: LazyLock<Mutex<String>> =
    LazyLock::new(|| Mutex::new("{}".to_owned()));

pub(crate) static FULL_SNAPSHOT_JSON: LazyLock<Mutex<String>> =
    LazyLock::new(|| Mutex::new("{}".to_owned()));

pub static HUD_LAYOUT_JSON: LazyLock<Mutex<String>> = LazyLock::new(|| Mutex::new("{}".to_owned()));
pub(crate) static BACK_REQUESTED: AtomicBool = AtomicBool::new(false);
pub(crate) static CLOSE_REQUESTED: AtomicBool = AtomicBool::new(false);

pub fn enqueue_mobile_cmd(verb: String, arg: String, a: i32, b: i32) {
    if verb == "joystick" {
        let active = arg != "0" && (a.abs() > 10 || b.abs() > 10);
        let mapped = if active { "stick" } else { "stick_stop" };
        CMD_QUEUE
            .lock()
            .unwrap()
            .push(mobile_bridge::commands::MobileCmd {
                verb: mapped.to_owned(),
                arg: String::new(),
                a,
                b,
            });
        return;
    }
    if verb == "active_sheet" {
        *ACTIVE_SHEET.lock().unwrap() = arg;
        return;
    }
    CMD_QUEUE
        .lock()
        .unwrap()
        .push(mobile_bridge::commands::MobileCmd { verb, arg, a, b });
}

pub fn enqueue_console_cmd(cmd: String) {
    CMDS.lock().unwrap().push(cmd);
}

pub fn full_snapshot_json() -> String {
    FULL_SNAPSHOT_JSON.lock().unwrap().clone()
}

pub fn trigger_back_request() -> bool {
    BACK_REQUESTED.store(true, Ordering::Release);
    true
}
