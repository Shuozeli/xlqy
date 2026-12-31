//! 单机版: the server on this phone.

use std::time::Duration;

use super::GameCore;
use crate::{
    logic_update, net, offline,
    runtime::{self},
    version_gate,
};

impl GameCore {
    /// Keep the session and the socket in step with the 单机版 server.
    /// Returns whether a login may go ahead (always in the 联网版).
    pub(super) fn step_offline(&mut self) -> bool {
        if !offline::available() {
            return true;
        }
        self.session.play_mode = Some(self.play_mode);
        if self.play_mode != xlqy_app::PlayMode::Offline {
            return true;
        }
        if offline::take_retry_request() {
            offline::stop(Duration::from_secs(20));
        }
        let view = offline::view();
        if view.phase == offline::Phase::Off {
            self.start_offline();
        }
        match offline::ready_port() {
            Some(port) => {
                if self.offline_port_applied != Some(port) {
                    self.offline_port_applied = Some(port);
                    net::use_local_server(Some(port));
                    version_gate::settle_offline();
                    if self.session.screen == xlqy_app::SessionScreen::Login {
                        self.session.status.clear();
                    }
                    self.ui_rev = self.ui_rev.wrapping_add(1);
                }
                true
            }
            None => {
                if self.offline_port_applied.take().is_some() {
                    net::use_local_server(None);
                    net::use_offline_preferences(true);
                }
                false
            }
        }
    }

    pub(crate) fn start_offline(&mut self) {
        let (Some(files_dir), Some(store)) = (self.files_dir.clone(), self.offline_store.clone())
        else {
            return;
        };
        offline::start(files_dir, store, logic_update::running_seq());
    }

    /// The login screen's 联网版/单机版 switch (`SessionEffect::SwitchPlayMode`).
    pub(super) fn switch_play_mode(&mut self, target: xlqy_app::PlayMode) {
        if !offline::available() || target == self.play_mode {
            return;
        }
        offline::save_play_mode(self.files_dir.as_deref(), target);
        self.play_mode = target;
        self.session.play_mode = Some(target);
        runtime::reconnect::cancel_scheduled();
        runtime::send_gate::close();
        self.offline_port_applied = None;
        match target {
            xlqy_app::PlayMode::Offline => {
                net::disconnect();
                net::use_offline_preferences(true);
                version_gate::settle_offline();
                self.start_offline();
            }
            xlqy_app::PlayMode::Online => {
                net::use_local_server(None);
                // The client's socket is closed: its disconnect save is part
                // of the stop, which may take a moment.
                let _ = std::thread::Builder::new()
                    .name("xlqy-solo-stop".into())
                    .spawn(|| offline::stop(Duration::from_secs(20)));
                version_gate::configure(
                    net::ws_url_string(),
                    version_gate::current_release(),
                    None,
                );
                version_gate::start_probe();
                self.session.status.clear();
            }
        }
        // Each mode remembers its own account.
        let account = net::remembered_account();
        self.session.remember_account = account.is_some();
        self.session.account = account.unwrap_or_default();
        self.session.password.clear();
        self.remembered_checked = false;
        self.ui_rev = self.ui_rev.wrapping_add(1);
    }
}
