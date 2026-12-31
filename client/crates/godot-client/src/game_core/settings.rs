//! The settings and the chat kept on this device.

use xlqy_core::system_settings::prefs;

use super::GameCore;
use crate::{bridge_queue::ACTIVE_SHEET, chat_file, error_report, net, ui};

impl GameCore {
    /// Read this device's 系统设置 once the files directory is known.
    pub(crate) fn load_settings(&mut self) {
        if let Some(raw) = net::load_options() {
            prefs::apply(&mut self.model, prefs::decode(&raw));
        }
        self.saved_prefs = Some(prefs::current(&self.model));
        error_report::set_enabled(self.reports_errors());
        let dir = self.files_dir.as_deref().map(std::path::Path::new);
        self.chat_file = chat_file::ChatFile::open(dir, &mut self.model, self.clock);
    }

    /// New lines get their time and go into the days kept on this phone.
    /// Private lines count as read only while the chat page is open.
    pub(super) fn observe_chat(&mut self, now_ms: u64) {
        let world = self.sync_cached_world();
        let window = &mut self.model.chat_window;
        window.folded = *ACTIVE_SHEET.lock().unwrap() != "chat";
        window.observe(&world.chat_log, &world.char.name, self.clock);
        self.chat_file.save(&mut self.model, now_ms);
    }

    /// Write 系统设置 after a change.
    pub(super) fn save_changed_settings(&mut self) {
        let current = prefs::current(&self.model);
        if self
            .saved_prefs
            .as_ref()
            .is_some_and(|saved| *saved != current)
        {
            net::save_options(&prefs::encode(&current));
            self.saved_prefs = Some(current);
            error_report::set_enabled(self.reports_errors());
        }
    }

    pub(crate) fn reports_errors(&self) -> bool {
        self.model.system_options[ui::SystemOption::ErrorReports.index()]
    }
}
