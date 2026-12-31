//! The login screen: the login and registration card.

use bevy_egui::egui;
use xlqy_testkit::{UiNodeKind, UiPaintTrace, UiRenderTree};

use crate::screen_ui::root::SourcePlane;

use super::frame::SessionFrame;
use super::login_fields::{account_page_link, check_box, text_field, CheckBox, Field};
use super::{assets, register_form};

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

            // Redesigned modern-xianxia login & QQ-required registration card.
            let card_logical = match state.register.open {
                false => (214.0, 126.0, 372.0, 344.0),
                true => (214.0, 108.0, 372.0, 388.0),
            };
            let card_rect = frame.rect(card_logical);
            let painter = ui.painter();
            painter.rect_filled(
                card_rect.expand(4.0 * plane.scale),
                12.0 * plane.scale,
                egui::Color32::from_rgba_unmultiplied(4, 10, 16, 155),
            );
            painter.rect_filled(
                card_rect,
                10.0 * plane.scale,
                egui::Color32::from_rgba_unmultiplied(11, 21, 31, 238),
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

            let top_y = card_logical.1;
            painter.text(
                frame.rect((214.0, top_y + 16.0, 372.0, 26.0)).center(),
                egui::Align2::CENTER_CENTER,
                xlqy_core::tr!("仙侣奇缘 3.0 · 账号中心"),
                crate::screen_ui::fonts::source(plane.scale * 1.5),
                egui::Color32::from_rgb(248, 220, 142),
            );

            // Tab bar: 账号登录 | 注册账号（必填 QQ）
            paint_auth_tabs(ui, &mut frame, top_y + 48.0, state.register.open, busy);

            // GameLogin.cpp:135 GmCloseIME: direct key input only.
            crate::screen_ui::ime::close_for_pass(context);

            match state.register.open {
                false => {
                    credentials(ui, &mut frame, state, busy);
                    let submit_resp = frame.button(
                        ui,
                        "session.login.submit",
                        "session.login.panel",
                        (258.0, 384.0, 148.0, 26.0),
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
                            (420.0, 384.0, 122.0, 26.0),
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
                            (420.0, 384.0, 122.0, 26.0),
                            xlqy_core::tr!("清空"),
                            true,
                            false,
                            xlqy_app::SessionEvent::ClearCredentials,
                        );
                    }
                    paint_status(ui, &mut frame, state);
                    account_page_link(ui, &mut frame, state, 428.0, busy);
                    if !busy {
                        super::play_mode::draw(ui, &mut frame, state);
                        if !submit_resp.clicked()
                            && context.input(|input| input.key_pressed(egui::Key::Enter))
                        {
                            frame.events.push(xlqy_app::SessionEvent::SubmitLogin);
                        }
                    }
                }
                true => {
                    register_form::draw(context, ui, &mut frame, state, busy);
                    account_page_link(ui, &mut frame, state, 464.0, busy);
                }
            }
        });
}

fn paint_auth_tabs(
    ui: &mut egui::Ui,
    frame: &mut SessionFrame<'_>,
    y: f32,
    register: bool,
    busy: bool,
) {
    let tabs = [
        (
            false,
            "session.login.tab.login",
            (248.0, y, 148.0, 26.0),
            xlqy_core::tr!("账号登录"),
        ),
        (
            true,
            "session.login.tab.register",
            (404.0, y, 148.0, 26.0),
            xlqy_core::tr!("注册账号"),
        ),
    ];
    for (tab, id, logical, label) in tabs {
        let active = register == tab;
        let rect = frame.rect(logical);
        frame.interactive.push(rect);
        let resp = ui.interact(rect, egui::Id::new(id), egui::Sense::click());
        if !busy && resp.clicked() {
            frame.events.push(xlqy_app::SessionEvent::ShowRegister(tab));
        }
        let fill = if active {
            egui::Color32::from_rgba_unmultiplied(226, 188, 106, 48)
        } else {
            egui::Color32::from_rgba_unmultiplied(6, 12, 18, 170)
        };
        let stroke = if active {
            egui::Color32::from_rgba_unmultiplied(240, 208, 132, 190)
        } else {
            egui::Color32::from_rgba_unmultiplied(152, 170, 184, 70)
        };
        ui.painter()
            .rect_filled(rect, 6.0 * frame.plane.scale, fill);
        ui.painter().rect_stroke(
            rect,
            6.0 * frame.plane.scale,
            egui::Stroke::new(1.0 * frame.plane.scale, stroke),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            crate::screen_ui::fonts::source(frame.plane.scale),
            if active {
                egui::Color32::from_rgb(255, 226, 148)
            } else {
                egui::Color32::from_rgb(156, 176, 190)
            },
        );
        frame.record(
            id,
            "session.login.panel",
            UiNodeKind::Button,
            logical,
            Vec::new(),
            (!busy).then_some(if tab { "tab_register" } else { "tab_login" }),
        );
    }
}

/// The account, the password and what the game keeps of them.
fn credentials(
    ui: &mut egui::Ui,
    frame: &mut SessionFrame<'_>,
    state: &xlqy_app::SessionState,
    busy: bool,
) {
    let account = Field {
        id: "session.login.account",
        label: xlqy_core::tr!("账 号"),
        hint: xlqy_core::tr!("请输入已注册账号"),
        y: 222.0,
        label_x: 246.0,
        box_x: 300.0,
        secret: false,
        limit: 30,
        enabled: !busy,
        interaction: Some("edit_account"),
    };
    if let Some(value) = text_field(ui, frame, account, state.account.clone()) {
        frame
            .events
            .push(xlqy_app::SessionEvent::EditAccount(value));
    }
    let password = Field {
        id: "session.login.password",
        label: xlqy_core::tr!("密 码"),
        hint: xlqy_core::tr!("请输入登录密码"),
        y: 264.0,
        label_x: 246.0,
        box_x: 300.0,
        secret: true,
        limit: 30,
        enabled: !busy,
        interaction: Some("edit_password"),
    };
    // A remembered login has no password to show.
    let shown = if busy && state.auto_login && state.password.is_empty() {
        "********".to_owned()
    } else {
        state.password.clone()
    };
    if let Some(value) = text_field(ui, frame, password, shown) {
        frame
            .events
            .push(xlqy_app::SessionEvent::EditPassword(value));
    }
    let remember_account = CheckBox {
        id: "session.login.remember",
        label: xlqy_core::tr!("记住账号"),
        rect: (446.0, 308.0, 96.0, 18.0),
        checked: state.remember_account,
        enabled: !busy,
        event: xlqy_app::SessionEvent::ToggleRemember,
        value: state.remember_account.to_string(),
        role: "session.remember",
        interaction: "toggle_remember",
    };
    check_box(ui, frame, remember_account);
    if crate::runtime::reconnect::login_kept() {
        let label = xlqy_core::tr!("记住登录状态");
        let remember_login = CheckBox {
            id: "session.login.remember-login",
            label,
            rect: (300.0, 308.0, 118.0, 18.0),
            checked: state.remember_login,
            enabled: !busy,
            event: xlqy_app::SessionEvent::ToggleRememberLogin,
            value: format!("{label}:{}", state.remember_login),
            role: "session.remember-login",
            interaction: "toggle_remember_login",
        };
        check_box(ui, frame, remember_login);
    }
}

fn paint_status(ui: &mut egui::Ui, frame: &mut SessionFrame<'_>, state: &xlqy_app::SessionState) {
    let (value, color) = if !state.status.is_empty() {
        (state.status.clone(), egui::Color32::from_rgb(255, 206, 128))
    } else if let Some(note) = &state.register.note {
        (note.text.clone(), register_form::note_color(note))
    } else {
        (
            xlqy_core::tr!("请输入账号密码登录，或点击上方「注册账号」").to_owned(),
            egui::Color32::from_rgb(176, 198, 210),
        )
    };
    let rect = (228.0, 344.0, 344.0, 22.0);
    ui.painter().text(
        frame.rect(rect).center(),
        egui::Align2::CENTER_CENTER,
        &value,
        crate::screen_ui::fonts::source(frame.plane.scale),
        color,
    );
    frame.record(
        "session.login.status",
        "session.login.panel",
        UiNodeKind::Text,
        rect,
        vec![UiPaintTrace::Text {
            value,
            role: "session.status".into(),
            font_size_centi: 1200,
            color: "ui.text".into(),
        }],
        None,
    );
}
