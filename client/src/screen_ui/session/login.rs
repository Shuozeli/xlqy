use bevy_egui::egui;
use xlqy_testkit::{UiNodeKind, UiPaintTrace, UiRenderTree};

use crate::screen_ui::root::SourcePlane;

use super::{assets, frame::SessionFrame};

pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    state: &xlqy_app::SessionState,
    interactive: &mut Vec<egui::Rect>,
    events: &mut Vec<xlqy_app::SessionEvent>,
    trace: &mut UiRenderTree,
) {
    let busy = state.is_login_connecting();
    egui::Area::new("xlqy.session.login".into())
        .order(egui::Order::Foreground)
        .fixed_pos(plane.origin)
        .show(context, |ui| {
            ui.set_min_size(plane.rect.size());
            ui.set_max_size(plane.rect.size());
            let mut frame = SessionFrame::new(plane, interactive, events, trace);
            frame.record(
                "session.login",
                "ui.screen-tree",
                UiNodeKind::Window,
                (0.0, 0.0, 800.0, 600.0),
                Vec::new(),
                Some("screen_input_capture"),
            );
            frame.image(
                ui,
                "session.login.background",
                "session.login",
                "login-background",
                assets::background("login"),
                (0.0, 0.0, 800.0, 600.0),
            );
            frame.image(
                ui,
                "session.login.panel",
                "session.login",
                "login-panel",
                assets::uri("session/images/login-panel_f000.png"),
                (237.0, 187.0, 317.0, 226.0),
            );
            account_input(ui, &mut frame, state, busy);
            password_input(ui, &mut frame, state, busy);
            // GameLogin.cpp:135 GmCloseIME: account and password take direct
            // key input only, so no composition is ever started here.
            crate::screen_ui::ime::close_for_pass(context);
            remember(ui, &mut frame, state, busy);
            if crate::runtime::reconnect::login_kept() {
                remember_login(ui, &mut frame, state, busy);
            }
            let submit_resp = frame.button(
                ui,
                "session.login.submit",
                "session.login.panel",
                (286.0, 372.0, 74.0, 20.0),
                xlqy_core::tr!("登录"),
                !busy,
                false,
                xlqy_app::SessionEvent::SubmitLogin,
            );
            frame.button(
                ui,
                "session.login.register",
                "session.login.panel",
                (361.0, 372.0, 74.0, 20.0),
                xlqy_core::tr!("注册"),
                !busy,
                false,
                xlqy_app::SessionEvent::SubmitRegistration,
            );
            if busy {
                frame.button(
                    ui,
                    "session.login.cancel",
                    "session.login.panel",
                    (436.0, 372.0, 74.0, 20.0),
                    xlqy_core::tr!("取消"),
                    true,
                    false,
                    xlqy_app::SessionEvent::BackToLogin,
                );
            } else {
                frame.button(
                    ui,
                    "session.login.clear",
                    "session.login.panel",
                    (436.0, 372.0, 74.0, 20.0),
                    xlqy_core::tr!("清空"),
                    true,
                    false,
                    xlqy_app::SessionEvent::ClearCredentials,
                );
            }
            paint_status(ui, &mut frame, state);
            if !busy {
                super::play_mode::draw(ui, &mut frame, state);
                if !submit_resp.clicked()
                    && context.input(|input| input.key_pressed(egui::Key::Enter))
                {
                    frame.events.push(xlqy_app::SessionEvent::SubmitLogin);
                }
            }
        });
}

fn account_input(
    ui: &mut egui::Ui,
    frame: &mut SessionFrame<'_>,
    state: &xlqy_app::SessionState,
    busy: bool,
) {
    let rect = (343.0, 244.0, 155.0, 20.0);
    let screen_rect = frame.rect(rect);
    frame.interactive.push(screen_rect);
    let mut value = state.account.clone();
    let response = ui.put(
        screen_rect,
        egui::TextEdit::singleline(&mut value)
            .interactive(!busy)
            .frame(egui::Frame::NONE)
            .char_limit(30)
            .text_color(if busy {
                egui::Color32::from_gray(190)
            } else {
                egui::Color32::WHITE
            }),
    );
    if !busy && response.changed() {
        frame
            .events
            .push(xlqy_app::SessionEvent::EditAccount(value));
    }
    frame.record(
        "session.login.account",
        "session.login.panel",
        UiNodeKind::Container,
        rect,
        Vec::new(),
        (!busy).then_some("edit_account"),
    );
}

fn password_input(
    ui: &mut egui::Ui,
    frame: &mut SessionFrame<'_>,
    state: &xlqy_app::SessionState,
    busy: bool,
) {
    let rect = (343.0, 281.0, 144.0, 20.0);
    let screen_rect = frame.rect(rect);
    frame.interactive.push(screen_rect);
    let mut value = if busy && state.auto_login && state.password.is_empty() {
        "********".to_owned()
    } else {
        state.password.clone()
    };
    let response = ui.put(
        screen_rect,
        egui::TextEdit::singleline(&mut value)
            .interactive(!busy)
            .frame(egui::Frame::NONE)
            .password(true)
            .char_limit(30)
            .text_color(if busy {
                egui::Color32::from_gray(190)
            } else {
                egui::Color32::WHITE
            }),
    );
    if !busy && response.changed() {
        frame
            .events
            .push(xlqy_app::SessionEvent::EditPassword(value));
    }
    frame.record(
        "session.login.password",
        "session.login.panel",
        UiNodeKind::Container,
        rect,
        Vec::new(),
        (!busy).then_some("edit_password"),
    );
}

fn remember(
    ui: &mut egui::Ui,
    frame: &mut SessionFrame<'_>,
    state: &xlqy_app::SessionState,
    busy: bool,
) {
    let rect = (420.0, 300.0, 72.0, 17.0);
    let screen_rect = frame.rect(rect);
    frame.interactive.push(screen_rect);
    let response = ui.interact(
        screen_rect,
        egui::Id::new("session.login.remember"),
        egui::Sense::click(),
    );
    if !busy && response.clicked() {
        frame.events.push(xlqy_app::SessionEvent::ToggleRemember);
    }
    if state.remember_account {
        ui.painter().text(
            frame.rect((423.0, 300.0, 12.0, 14.0)).center(),
            egui::Align2::CENTER_CENTER,
            "✓",
            crate::screen_ui::fonts::source(frame.plane.scale),
            if busy {
                egui::Color32::from_gray(170)
            } else {
                egui::Color32::GOLD
            },
        );
    }
    frame.record(
        "session.login.remember",
        "session.login.panel",
        UiNodeKind::Button,
        rect,
        vec![UiPaintTrace::Text {
            value: state.remember_account.to_string(),
            role: "session.remember".into(),
            font_size_centi: 1200,
            color: if busy { "ui.disabled" } else { "ui.text" }.into(),
        }],
        (!busy).then_some("toggle_remember"),
    );
}

/// 记住登录状态 (2026-11-23, checked by default): the next game start logs
/// in by itself. The source panel art has no such box, so it is drawn.
fn remember_login(
    ui: &mut egui::Ui,
    frame: &mut SessionFrame<'_>,
    state: &xlqy_app::SessionState,
    busy: bool,
) {
    let rect = (300.0, 302.0, 112.0, 16.0);
    let screen_rect = frame.rect(rect);
    frame.interactive.push(screen_rect);
    let response = ui.interact(
        screen_rect,
        egui::Id::new("session.login.remember-login"),
        egui::Sense::click(),
    );
    if !busy && response.clicked() {
        frame.events.push(xlqy_app::SessionEvent::ToggleRememberLogin);
    }
    let text_color = if busy {
        egui::Color32::from_gray(170)
    } else {
        egui::Color32::from_rgb(240, 214, 151)
    };
    let check = frame.rect((301.0, 304.0, 11.0, 11.0));
    ui.painter().rect_stroke(
        check,
        1.0,
        egui::Stroke::new(1.0, text_color),
        egui::StrokeKind::Inside,
    );
    if state.remember_login {
        ui.painter().text(
            check.center(),
            egui::Align2::CENTER_CENTER,
            "✓",
            crate::screen_ui::fonts::source(frame.plane.scale),
            if busy {
                egui::Color32::from_gray(170)
            } else {
                egui::Color32::GOLD
            },
        );
    }
    let label = xlqy_core::tr!("记住登录状态");
    ui.painter().text(
        frame.rect((316.0, 302.0, 96.0, 16.0)).left_center(),
        egui::Align2::LEFT_CENTER,
        label,
        crate::screen_ui::fonts::source(frame.plane.scale),
        text_color,
    );
    frame.record(
        "session.login.remember-login",
        "session.login.panel",
        UiNodeKind::Button,
        rect,
        vec![UiPaintTrace::Text {
            value: format!("{label}:{}", state.remember_login),
            role: "session.remember-login".into(),
            font_size_centi: 1200,
            color: if busy { "ui.disabled" } else { "ui.text" }.into(),
        }],
        (!busy).then_some("toggle_remember_login"),
    );
}

fn paint_status(ui: &egui::Ui, frame: &mut SessionFrame<'_>, state: &xlqy_app::SessionState) {
    let value = if state.status.is_empty() {
        xlqy_core::tr!("测试版：首次登录会自动注册账号")
    } else {
        &state.status
    };
    let rect = (267.0, 334.0, 267.0, 22.0);
    ui.painter().text(
        frame.rect(rect).center(),
        egui::Align2::CENTER_CENTER,
        value,
        crate::screen_ui::fonts::source(frame.plane.scale),
        egui::Color32::from_rgb(240, 214, 151),
    );
    frame.record(
        "session.login.status",
        "session.login.panel",
        UiNodeKind::Text,
        rect,
        vec![UiPaintTrace::Text {
            value: value.into(),
            role: "session.status".into(),
            font_size_centi: 1200,
            color: "ui.text".into(),
        }],
        None,
    );
}

pub fn draw_wait(
    context: &egui::Context,
    plane: SourcePlane,
    state: &xlqy_app::SessionState,
    interactive: &mut Vec<egui::Rect>,
    events: &mut Vec<xlqy_app::SessionEvent>,
    trace: &mut UiRenderTree,
) {
    egui::Area::new("xlqy.session.wait".into())
        .order(egui::Order::Tooltip)
        .fixed_pos(plane.origin)
        .show(context, |ui| {
            ui.set_min_size(plane.rect.size());
            let mut frame = SessionFrame::new(plane, interactive, events, trace);
            frame.image(
                ui,
                "session.wait.background",
                "session.wait",
                "session-background",
                assets::background(if state.screen == xlqy_app::SessionScreen::Connecting {
                    "login"
                } else {
                    "select"
                }),
                (0.0, 0.0, 800.0, 600.0),
            );
            let rect = frame.rect((220.0, 280.0, 360.0, 40.0));
            ui.painter().rect_filled(
                rect,
                2.0,
                egui::Color32::from_rgba_unmultiplied(0, 12, 12, 220),
            );
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                &state.status,
                crate::screen_ui::fonts::source(plane.scale),
                egui::Color32::WHITE,
            );
            frame.button(
                ui,
                "session.wait.cancel",
                "session.wait",
                (363.0, 330.0, 74.0, 20.0),
                xlqy_core::tr!("取消"),
                true,
                false,
                xlqy_app::SessionEvent::BackToLogin,
            );
        });
}
