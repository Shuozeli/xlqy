//! The registration form of the login screen. It only shows
//! `SessionState::register`; the session checks and sends it.

use bevy_egui::egui;
use xlqy_app::{RegisterField, RegisterNote, SessionEvent, SessionState};
use xlqy_testkit::UiNodeKind;

use super::frame::SessionFrame;
use super::login_fields::{text_field, Field};

/// Green for good news, red for a refusal.
pub(super) fn note_color(note: &RegisterNote) -> egui::Color32 {
    if note.good {
        egui::Color32::from_rgb(122, 236, 186)
    } else {
        egui::Color32::from_rgb(255, 148, 148)
    }
}

pub(super) fn draw(
    context: &egui::Context,
    ui: &mut egui::Ui,
    frame: &mut SessionFrame<'_>,
    state: &SessionState,
    busy: bool,
) {
    let form = &state.register;
    let needs_qq = state.registering_needs_qq();
    let disabled = busy || form.sending;
    let rows = [
        (
            RegisterField::Account,
            "session.login.reg.account",
            xlqy_core::tr!("账 号"),
            xlqy_core::tr!("3–30 位字母/数字/_"),
            30,
        ),
        (
            RegisterField::Qq,
            "session.login.reg.qq",
            xlqy_core::tr!("联系 QQ"),
            xlqy_core::tr!("必填：5–12 位纯数字"),
            12,
        ),
        (
            RegisterField::Password,
            "session.login.reg.password",
            xlqy_core::tr!("密 码"),
            xlqy_core::tr!("6–30 位登录密码"),
            30,
        ),
        (
            RegisterField::PasswordAgain,
            "session.login.reg.password2",
            xlqy_core::tr!("确认密码"),
            xlqy_core::tr!("再次输入密码"),
            30,
        ),
    ];
    let rows = rows
        .into_iter()
        .filter(|row| needs_qq || row.0 != RegisterField::Qq);
    for (row, (field, id, label, hint, limit)) in rows.enumerate() {
        let line = Field {
            id,
            label,
            hint,
            y: 202.0 + 40.0 * row as f32,
            label_x: 236.0,
            box_x: 302.0,
            secret: matches!(
                field,
                RegisterField::Password | RegisterField::PasswordAgain
            ),
            limit,
            enabled: !disabled,
            interaction: None,
        };
        if let Some(value) = text_field(ui, frame, line, form.field(field).to_owned()) {
            frame.events.push(SessionEvent::EditRegister(field, value));
        }
    }

    // Status message line
    let (status_text, status_color) = match &form.note {
        Some(note) => (note.text.clone(), note_color(note)),
        None => (
            if needs_qq {
                xlqy_core::tr!("注册账号需填写 QQ 号（仅用于找回与核验）")
            } else {
                xlqy_core::tr!("单机版账号只保存在这台电脑上")
            }
            .to_owned(),
            egui::Color32::from_rgb(176, 198, 210),
        ),
    };
    ui.painter().text(
        frame.rect((230.0, 360.0, 340.0, 22.0)).center(),
        egui::Align2::CENTER_CENTER,
        &status_text,
        crate::screen_ui::fonts::source(frame.plane.scale),
        status_color,
    );

    // Primary Submit Registration button
    let reg_btn_logical = (258.0, 396.0, 148.0, 28.0);
    let reg_btn_rect = frame.rect(reg_btn_logical);
    frame.interactive.push(reg_btn_rect);
    let reg_resp = ui.interact(
        reg_btn_rect,
        egui::Id::new("session.login.reg.submit"),
        egui::Sense::click(),
    );
    ui.painter().rect_filled(
        reg_btn_rect,
        6.0 * frame.plane.scale,
        if disabled {
            egui::Color32::from_rgba_unmultiplied(150, 130, 80, 120)
        } else {
            egui::Color32::from_rgb(224, 178, 86)
        },
    );
    ui.painter().text(
        reg_btn_rect.center(),
        egui::Align2::CENTER_CENTER,
        if form.sending {
            xlqy_core::tr!("注册中…")
        } else {
            xlqy_core::tr!("立即注册")
        },
        crate::screen_ui::fonts::source(frame.plane.scale),
        egui::Color32::from_rgb(20, 16, 8),
    );
    frame.record(
        "session.login.reg.submit",
        "session.login.panel",
        UiNodeKind::Button,
        reg_btn_logical,
        Vec::new(),
        (!disabled).then_some("submit_in_game_register"),
    );

    // Back to Login button
    let back_logical = (420.0, 396.0, 122.0, 28.0);
    let back_rect = frame.rect(back_logical);
    frame.interactive.push(back_rect);
    let back_resp = ui.interact(
        back_rect,
        egui::Id::new("session.login.reg.back"),
        egui::Sense::click(),
    );
    ui.painter().rect_filled(
        back_rect,
        6.0 * frame.plane.scale,
        egui::Color32::from_rgba_unmultiplied(24, 38, 52, 220),
    );
    ui.painter().rect_stroke(
        back_rect,
        6.0 * frame.plane.scale,
        egui::Stroke::new(
            1.0 * frame.plane.scale,
            egui::Color32::from_rgba_unmultiplied(180, 198, 210, 130),
        ),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        back_rect.center(),
        egui::Align2::CENTER_CENTER,
        xlqy_core::tr!("返回登录"),
        crate::screen_ui::fonts::source(frame.plane.scale),
        egui::Color32::from_rgb(230, 238, 244),
    );

    if !disabled && (reg_resp.clicked() || context.input(|i| i.key_pressed(egui::Key::Enter))) {
        frame.events.push(SessionEvent::SubmitRegister);
    } else if !disabled && back_resp.clicked() {
        frame.events.push(SessionEvent::ShowRegister(false));
    }
}
