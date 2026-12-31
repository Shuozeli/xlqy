//! Login, characters and the lost connection.

use std::{sync::atomic::Ordering, time::Duration};

use xlqy_core::system_settings::prefs;

use super::GameCore;
use crate::{
    account_service, assistant_window,
    bridge_queue::CLOSE_REQUESTED,
    movement_sync::Walker,
    net, ranking_inbox,
    runtime::{self, inbox::*},
    ui,
};

impl GameCore {
    pub(super) fn step_session(&mut self, now_dur: Duration) {
        let mut events = runtime::reconnect::poll(now_dur);
        match (self.session.pending_logout, self.logout_deadline) {
            (None, _) => self.logout_deadline = None,
            (Some(_), None) => self.logout_deadline = Some(now_dur + Duration::from_secs(8)),
            (Some(_), Some(dl)) if now_dur >= dl => {
                self.logout_deadline = None;
                events.push(xlqy_app::SessionEvent::LogoutTimedOut);
            }
            (Some(_), Some(_)) => {}
        }

        for event in events {
            if matches!(
                event,
                xlqy_app::SessionEvent::ConnectionLost
                    | xlqy_app::SessionEvent::ConnectionInterrupted
                    | xlqy_app::SessionEvent::BackToLogin
                    | xlqy_app::SessionEvent::LogoutTimedOut
            ) {
                assistant_window::clear_session(&mut ASSISTANT_SERVER_VIEW.lock().unwrap());
                runtime::send_gate::close();
            }
            if matches!(
                event,
                xlqy_app::SessionEvent::ConnectionLost
                    | xlqy_app::SessionEvent::ConnectionInterrupted
                    | xlqy_app::SessionEvent::BackToLogin
                    | xlqy_app::SessionEvent::LogoutTimedOut
                    | xlqy_app::SessionEvent::LoginSucceeded(_)
            ) {
                ranking_inbox::reset();
                runtime::inbox::reset_screen_inboxes();
                assistant_window::reset();
            }
            runtime::reconnect::observe_event(&event);
            for effect in xlqy_app::update_session(&mut self.session, event) {
                if let Some(frame) = xlqy_wire::session_link::lobby_frame(&effect) {
                    net::send_bytes(&frame);
                    continue;
                }
                match effect {
                    xlqy_app::SessionEffect::Connect {
                        account,
                        password,
                        remember_account,
                        resume_token,
                    } => {
                        ranking_inbox::reset();
                        runtime::inbox::reset_screen_inboxes();
                        assistant_window::reset();
                        assistant_window::clear_session(&mut ASSISTANT_SERVER_VIEW.lock().unwrap());
                        net::set_remembered_account(remember_account.then_some(account.as_str()));
                        runtime::reconnect::cancel_scheduled();
                        runtime::send_gate::close();
                        if !self.session.reconnecting() {
                            *FBS_WORLD.lock().unwrap() = None;
                            FBS_WORLD_REVISION.fetch_add(1, Ordering::AcqRel);
                            self.walker = Walker::default();
                            self.mobile_runtime = Default::default();
                            self.last_mount_sent_ms = None;
                            self.pending_mount_target = None;
                            // A new login starts with clean windows but keeps 系统设置.
                            let prefs = prefs::current(&self.model);
                            self.model = ui::UiModel::default();
                            prefs::apply(&mut self.model, prefs);
                        }
                        net::connect(account, password, resume_token);
                    }
                    xlqy_app::SessionEffect::Register {
                        account,
                        qq,
                        password,
                    } => {
                        account_service::register(&account, &qq, &password);
                    }
                    xlqy_app::SessionEffect::Disconnect => {
                        runtime::reconnect::cancel_scheduled();
                        net::disconnect();
                    }
                    xlqy_app::SessionEffect::CloseApp => {
                        net::disconnect();
                        CLOSE_REQUESTED.store(true, Ordering::Release);
                    }
                    xlqy_app::SessionEffect::SwitchPlayMode(target) => {
                        self.switch_play_mode(target);
                    }
                    other => runtime::reconnect::apply(other, now_dur),
                }
            }
            self.ui_rev = self.ui_rev.wrapping_add(1);
        }
        runtime::inbox::follow_session(&self.session, now_dur.as_millis() as u64, net::send_bytes);
    }
}
