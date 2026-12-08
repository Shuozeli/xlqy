//! GDScript access to the running logic version and its updater.

use godot::classes::ProjectSettings;
use godot::prelude::*;

use crate::{version_gate, XlqyBridge};

/// Set by `scripts/Boot.gd`: the installed version it loaded, 0 = the APK's.
const BOOT_SEQ_SETTING: &str = "xlqy/logic_seq";

/// Start the updater for this process (from `XlqyBridge::ready`).
pub fn start_from_godot(files_dir: Option<&std::path::Path>, apk_cfg: &str) {
    let boot_seq = ProjectSettings::singleton()
        .get_setting(BOOT_SEQ_SETTING)
        .try_to::<i64>()
        .unwrap_or(0)
        .max(0) as u64;
    super::start(files_dir, apk_cfg, boot_seq);
}

#[godot_api(secondary)]
impl XlqyBridge {
    #[func]
    pub fn current_release(&self) -> GString {
        GString::from(&version_gate::current_release())
    }

    /// The pregame screen's view of the updater:
    /// `{phase, percent, target_seq, running_seq, error}`.
    #[func]
    pub fn logic_update_view(&self) -> VarDictionary {
        let view = super::view();
        let mut out = VarDictionary::new();
        out.set("phase", view.phase.as_str());
        out.set("percent", i64::from(view.percent));
        out.set("target_seq", view.target_seq as i64);
        out.set("running_seq", super::running_seq() as i64);
        out.set("error", view.error.as_str());
        out
    }

    /// The login screen is up: the running logic version booted fine.
    #[func]
    pub fn logic_boot_ok(&self) {
        super::mark_boot_ok();
    }
}
