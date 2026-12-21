use bevy_egui::egui;
use xlqy_testkit::{UiNodeKind, UiPaintTrace, UiRenderTree};

use crate::screen_ui::root::SourcePlane;

use super::{assets, frame::SessionFrame};

fn portal_register_url() -> String {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(win) = web_sys::window() {
            if let Ok(pathname) = win.location().pathname() {
                if pathname.starts_with("/xlqy-v3-play") {
                    return "/xlqy-v3-ws/account".to_owned();
                }
            }
        }
    }
    "https://xlqy.koevol.com/account/".to_owned()
}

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

            // Redesigned modern-xianxia login-only card (in-game registration disabled).
            let card_logical = (218.0, 146.0, 364.0, 308.0);
            let card_rect = frame.rect(card_logical);
            let painter = ui.painter();
            painter.rect_filled(
                card_rect.expand(4.0 * plane.scale),
                12.0 * plane.scale,
                egui::Color32::from_rgba_unmultiplied(4, 10, 16, 150),
            );
            painter.rect_filled(
                card_rect,
                10.0 * plane.scale,
                egui::Color32::from_rgba_unmultiplied(11, 21, 31, 236),
            );
            painter.rect_stroke(
                card_rect,
                10.0 * plane.scale,
                egui::Stroke::new(
                    1.5 * plane.scale,
                    egui::Color32::from_rgba_unmultiplied(226, 188, 106, 205),
                ),
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                card_rect.shrink(4.0 * plane.scale),
                7.0 * plane.scale,
                egui::Stroke::new(
                    1.0 * plane.scale,
                    egui::Color32::from_rgba_unmultiplied(90, 210, 178, 80),
                ),
                egui::StrokeKind::Inside,
            );
            frame.record(
                "session.login.panel",
                "session.login",
                UiNodeKind::Panel,
                card_logical,
                Vec::new(),
                None,
            );

            // Header title & login-only subtitle.
            painter.text(
                frame.rect((218.0, 162.0, 364.0, 28.0)).center(),
                egui::Align2::CENTER_CENTER,
                xlqy_core::tr!("仙侣奇缘 3.0 · 账号登录"),
                crate::screen_ui::fonts::source(plane.scale * 1.35),
                egui::Color32::from_rgb(248, 220, 142),
            );
            painter.text(
                frame.rect((218.0, 192.0, 364.0, 18.0)).center(),
                egui::Align2::CENTER_CENTER,
                xlqy_core::tr!("仅支持官网已注册账号登录（游戏内暂不开放注册）"),
                crate::screen_ui::fonts::source(plane.scale * 0.92),
                egui::Color32::from_rgb(154, 186, 198),
            );
            painter.line_segment(
                [
                    frame.rect((244.0, 216.0, 1.0, 1.0)).left_top(),
                    frame.rect((556.0, 216.0, 1.0, 1.0)).left_top(),
                ],
                egui::Stroke::new(
                    1.0 * plane.scale,
                    egui::Color32::from_rgba_unmultiplied(226, 188, 106, 85),
                ),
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

            // Two balanced action buttons: Login (primary) + Clear/Cancel. No Register button.
            let submit_resp = frame.button(
                ui,
                "session.login.submit",
                "session.login.panel",
                (260.0, 368.0, 144.0, 26.0),
                xlqy_core::tr!("登录游戏"),
                !busy,
                false,
                xlqy_app::SessionEvent::SubmitLogin,
            );
            if busy {
                frame.button(
                    ui,
                    "session.login.cancel",
                    "session.login.panel",
                    (418.0, 368.0, 122.0, 26.0),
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
                    (418.0, 368.0, 122.0, 26.0),
                    xlqy_core::tr!("清空"),
                    true,
                    false,
                    xlqy_app::SessionEvent::ClearCredentials,
                );
            }

            paint_status(ui, &mut frame, state);
            paint_portal_link(context, ui, &mut frame, busy);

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

fn paint_input_box(ui: &mut egui::Ui, frame: &SessionFrame<'_>, rect: (f32, f32, f32, f32)) {
    let box_rect = frame.rect(rect);
    ui.painter().rect_filled(
        box_rect,
        5.0 * frame.plane.scale,
        egui::Color32::from_rgba_unmultiplied(6, 12, 18, 225),
    );
    ui.painter().rect_stroke(
        box_rect,
        5.0 * frame.plane.scale,
        egui::Stroke::new(
            1.0 * frame.plane.scale,
            egui::Color32::from_rgba_unmultiplied(166, 186, 198, 120),
        ),
        egui::StrokeKind::Inside,
    );
}

fn account_input(
    ui: &mut egui::Ui,
    frame: &mut SessionFrame<'_>,
    state: &xlqy_app::SessionState,
    busy: bool,
) {
    ui.painter().text(
        frame.rect((248.0, 232.0, 52.0, 26.0)).left_center(),
        egui::Align2::LEFT_CENTER,
        xlqy_core::tr!("账 号"),
        crate::screen_ui::fonts::source(frame.plane.scale),
        egui::Color32::from_rgb(232, 214, 166),
    );
    let box_logical = (302.0, 232.0, 248.0, 26.0);
    paint_input_box(ui, frame, box_logical);
    let rect = (308.0, 235.0, 236.0, 20.0);
    let screen_rect = frame.rect(rect);
    frame.interactive.push(screen_rect);
    let mut value = state.account.clone();
    let response = ui.put(
        screen_rect,
        egui::TextEdit::singleline(&mut value)
            .interactive(!busy)
            .frame(egui::Frame::NONE)
            .char_limit(30)
            .hint_text(xlqy_core::tr!("请输入官网注册账号"))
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
    ui.painter().text(
        frame.rect((248.0, 270.0, 52.0, 26.0)).left_center(),
        egui::Align2::LEFT_CENTER,
        xlqy_core::tr!("密 码"),
        crate::screen_ui::fonts::source(frame.plane.scale),
        egui::Color32::from_rgb(232, 214, 166),
    );
    let box_logical = (302.0, 270.0, 248.0, 26.0);
    paint_input_box(ui, frame, box_logical);
    let rect = (308.0, 273.0, 236.0, 20.0);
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
            .hint_text(xlqy_core::tr!("请输入登录密码"))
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
    let rect = (446.0, 308.0, 96.0, 18.0);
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
    let text_color = if busy {
        egui::Color32::from_gray(170)
    } else {
        egui::Color32::from_rgb(240, 214, 151)
    };
    let check = frame.rect((448.0, 311.0, 11.0, 11.0));
    ui.painter().rect_stroke(
        check,
        1.0,
        egui::Stroke::new(1.0, text_color),
        egui::StrokeKind::Inside,
    );
    if state.remember_account {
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
    ui.painter().text(
        frame.rect((463.0, 308.0, 78.0, 18.0)).left_center(),
        egui::Align2::LEFT_CENTER,
        xlqy_core::tr!("记住账号"),
        crate::screen_ui::fonts::source(frame.plane.scale),
        text_color,
    );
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
/// in by itself.
fn remember_login(
    ui: &mut egui::Ui,
    frame: &mut SessionFrame<'_>,
    state: &xlqy_app::SessionState,
    busy: bool,
) {
    let rect = (302.0, 308.0, 118.0, 18.0);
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
    let check = frame.rect((304.0, 311.0, 11.0, 11.0));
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
        frame.rect((319.0, 308.0, 98.0, 18.0)).left_center(),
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
        xlqy_core::tr!("请输入官网账号密码登录")
    } else {
        &state.status
    };
    let rect = (234.0, 336.0, 332.0, 22.0);
    let color = if state.status.is_empty() {
        egui::Color32::from_rgb(176, 198, 210)
    } else {
        egui::Color32::from_rgb(255, 206, 128)
    };
    ui.painter().text(
        frame.rect(rect).center(),
        egui::Align2::CENTER_CENTER,
        value,
        crate::screen_ui::fonts::source(frame.plane.scale),
        color,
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

fn paint_portal_link(
    context: &egui::Context,
    ui: &mut egui::Ui,
    frame: &mut SessionFrame<'_>,
    busy: bool,
) {
    let rect = (242.0, 412.0, 316.0, 24.0);
    let screen_rect = frame.rect(rect);
    frame.interactive.push(screen_rect);
    let response = ui.interact(
        screen_rect,
        egui::Id::new("session.login.portal-link"),
        egui::Sense::click(),
    );
    if !busy && response.clicked() {
        context.open_url(egui::OpenUrl::new_tab(portal_register_url()));
    }
    let hovered = response.hovered();
    let label = xlqy_core::tr!("还没有账号？前往官网注册（需填写 QQ 号）↗");
    ui.painter().text(
        screen_rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        crate::screen_ui::fonts::source(frame.plane.scale * 0.94),
        if hovered {
            egui::Color32::from_rgb(138, 242, 210)
        } else {
            egui::Color32::from_rgb(90, 210, 178)
        },
    );
    frame.record(
        "session.login.portal-link",
        "session.login.panel",
        UiNodeKind::Button,
        rect,
        vec![UiPaintTrace::Text {
            value: label.into(),
            role: "session.portal-link".into(),
            font_size_centi: 1128,
            color: "ui.link".into(),
        }],
        (!busy).then_some("open_portal_register"),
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
