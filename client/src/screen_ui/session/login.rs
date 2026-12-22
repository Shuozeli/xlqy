use std::sync::{Arc, Mutex, OnceLock};

use bevy_egui::egui;
use xlqy_testkit::{UiNodeKind, UiPaintTrace, UiRenderTree};

use crate::screen_ui::root::SourcePlane;

use super::{assets, frame::SessionFrame};

#[derive(Clone, Copy, PartialEq, Eq)]
enum AuthTab {
    Login,
    Register,
}

struct InGameRegisterState {
    tab: AuthTab,
    account: String,
    qq: String,
    password: String,
    password2: String,
    submitting: bool,
    status: Option<(bool, String)>,
    pending_fill: Option<(String, String)>,
}

impl Default for InGameRegisterState {
    fn default() -> Self {
        Self {
            tab: AuthTab::Login,
            account: String::new(),
            qq: String::new(),
            password: String::new(),
            password2: String::new(),
            submitting: false,
            status: None,
            pending_fill: None,
        }
    }
}

fn reg_state() -> &'static Arc<Mutex<InGameRegisterState>> {
    static STATE: OnceLock<Arc<Mutex<InGameRegisterState>>> = OnceLock::new();
    STATE.get_or_init(|| Arc::new(Mutex::new(InGameRegisterState::default())))
}

fn auth_http_base() -> String {
    #[cfg(target_arch = "wasm32")]
    {
        let base = crate::runtime_config::from_page().server_http_base;
        if !base.is_empty() {
            return base;
        }
        if let Some(win) = web_sys::window() {
            if let Ok(pathname) = win.location().pathname() {
                if pathname.starts_with("/xlqy-v3-play") {
                    return "/xlqy-v3-ws".to_owned();
                }
            }
        }
        String::new()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::env::var("XLQY_SERVER_HTTP_BASE")
            .unwrap_or_else(|_| "http://127.0.0.1:7003".to_owned())
            .trim_end_matches('/')
            .to_owned()
    }
}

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

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for &b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            use std::fmt::Write;
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| input.to_owned())
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn parse_form_response(body: &str) -> (bool, String) {
    let mut ok = false;
    let mut message = String::new();
    for pair in body.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            match k {
                "ok" => ok = v == "1",
                "message" => message = percent_decode(v),
                _ => {}
            }
        }
    }
    (ok, message)
}

fn is_valid_qq(qq: &str) -> bool {
    let s = qq.trim();
    (5..=12).contains(&s.len()) && !s.starts_with('0') && s.bytes().all(|b| b.is_ascii_digit())
}

fn submit_in_game_register(context: &egui::Context) {
    let state_arc = Arc::clone(reg_state());
    let (account, qq, password) = {
        let mut st = state_arc.lock().unwrap_or_else(|e| e.into_inner());
        if st.submitting {
            return;
        }
        let account = st.account.trim().to_owned();
        let qq = st.qq.trim().to_owned();
        let password = st.password.clone();
        let password2 = st.password2.clone();
        if account.len() < 3 || account.len() > 30 {
            st.status = Some((false, xlqy_core::tr!("账号长度需为 3–30 位").to_owned()));
            return;
        }
        if !is_valid_qq(&qq) {
            st.status = Some((
                false,
                xlqy_core::tr!("请填写正确的 QQ 号（5–12 位纯数字，不能以 0 开头）").to_owned(),
            ));
            return;
        }
        if password.chars().count() < 6 {
            st.status = Some((false, xlqy_core::tr!("密码长度需至少 6 位").to_owned()));
            return;
        }
        if password != password2 {
            st.status = Some((false, xlqy_core::tr!("两次输入的密码不一致").to_owned()));
            return;
        }
        st.submitting = true;
        st.status = Some((true, xlqy_core::tr!("正在提交注册…").to_owned()));
        (account, qq, password)
    };

    let url = format!("{}/api/auth/register", auth_http_base());
    let body = format!(
        "account={}&password={}&qq={}",
        percent_encode(&account),
        percent_encode(&password),
        percent_encode(&qq)
    );
    let ctx = context.clone();

    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;
        use wasm_bindgen_futures::JsFuture;
        wasm_bindgen_futures::spawn_local(async move {
            let outcome: Result<(u16, String), String> = async {
                let win = web_sys::window().ok_or_else(|| "no window".to_owned())?;
                let init = web_sys::RequestInit::new();
                init.set_method("POST");
                let headers = js_sys::Object::new();
                let _ = js_sys::Reflect::set(
                    &headers,
                    &"Content-Type".into(),
                    &"application/x-www-form-urlencoded;charset=UTF-8".into(),
                );
                init.set_headers(&headers.into());
                init.set_body(&wasm_bindgen::JsValue::from_str(&body));
                let resp_val = JsFuture::from(win.fetch_with_str_and_init(&url, &init))
                    .await
                    .map_err(|e| format!("{e:?}"))?;
                let resp: web_sys::Response =
                    resp_val.dyn_into().map_err(|e| format!("{e:?}"))?;
                let status = resp.status();
                let text_prom = resp.text().map_err(|e| format!("{e:?}"))?;
                let text_val = JsFuture::from(text_prom)
                    .await
                    .map_err(|e| format!("{e:?}"))?;
                let text = text_val.as_string().unwrap_or_default();
                Ok((status, text))
            }
            .await;
            apply_register_response(&state_arc, account, password, outcome);
            ctx.request_repaint();
        });
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        std::thread::spawn(move || {
            let outcome: Result<(u16, String), String> = ureq::post(&url)
                .header(
                    "Content-Type",
                    "application/x-www-form-urlencoded;charset=UTF-8",
                )
                .config()
                .http_status_as_error(false)
                .build()
                .send(body.as_bytes())
                .map_err(|e| e.to_string())
                .and_then(|mut resp| {
                    let status = resp.status().as_u16();
                    let text = resp
                        .body_mut()
                        .read_to_string()
                        .map_err(|e| e.to_string())?;
                    Ok((status, text))
                });
            apply_register_response(&state_arc, account, password, outcome);
            ctx.request_repaint();
        });
    }
}

fn apply_register_response(
    state_arc: &Arc<Mutex<InGameRegisterState>>,
    account: String,
    password: String,
    outcome: Result<(u16, String), String>,
) {
    let mut st = state_arc.lock().unwrap_or_else(|e| e.into_inner());
    st.submitting = false;
    match outcome {
        Ok((status, text)) => {
            let (ok, msg) = parse_form_response(&text);
            if ok {
                st.tab = AuthTab::Login;
                st.pending_fill = Some((account, password));
                st.password.clear();
                st.password2.clear();
                st.status = Some((
                    true,
                    if msg.is_empty() {
                        xlqy_core::tr!("注册成功！已自动填入账号密码，请点击「登录游戏」")
                            .to_owned()
                    } else {
                        msg
                    },
                ));
            } else {
                st.status = Some((
                    false,
                    if msg.is_empty() {
                        format!("注册失败 (HTTP {status})")
                    } else {
                        msg
                    },
                ));
            }
        }
        Err(err) => {
            st.status = Some((false, format!("连接账号服务器失败：{err}")));
        }
    }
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
    // Apply auto-fill after a successful in-game registration.
    if let Some((acc, pwd)) = reg_state()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .pending_fill
        .take()
    {
        events.push(xlqy_app::SessionEvent::EditAccount(acc));
        events.push(xlqy_app::SessionEvent::EditPassword(pwd));
    }

    let current_tab = reg_state().lock().unwrap_or_else(|e| e.into_inner()).tab;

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
            let card_logical = match current_tab {
                AuthTab::Login => (214.0, 126.0, 372.0, 344.0),
                AuthTab::Register => (214.0, 108.0, 372.0, 388.0),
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
                crate::screen_ui::fonts::source(plane.scale * 1.32),
                egui::Color32::from_rgb(248, 220, 142),
            );

            // Tab bar: 账号登录 | 注册账号（必填 QQ）
            paint_auth_tabs(ui, &mut frame, top_y + 48.0, current_tab, busy);

            // GameLogin.cpp:135 GmCloseIME: direct key input only.
            crate::screen_ui::ime::close_for_pass(context);

            match current_tab {
                AuthTab::Login => {
                    account_input(ui, &mut frame, state, busy);
                    password_input(ui, &mut frame, state, busy);
                    remember(ui, &mut frame, state, busy);
                    if crate::runtime::reconnect::login_kept() {
                        remember_login(ui, &mut frame, state, busy);
                    }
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
                    paint_portal_link(context, ui, &mut frame, 428.0, busy);
                    if !busy {
                        super::play_mode::draw(ui, &mut frame, state);
                        if !submit_resp.clicked()
                            && context.input(|input| input.key_pressed(egui::Key::Enter))
                        {
                            frame.events.push(xlqy_app::SessionEvent::SubmitLogin);
                        }
                    }
                }
                AuthTab::Register => {
                    draw_register_form(context, ui, &mut frame, busy);
                    paint_portal_link(context, ui, &mut frame, 464.0, busy);
                }
            }
        });
}

fn paint_auth_tabs(
    ui: &mut egui::Ui,
    frame: &mut SessionFrame<'_>,
    y: f32,
    current: AuthTab,
    busy: bool,
) {
    let tabs = [
        (
            AuthTab::Login,
            "session.login.tab.login",
            (248.0, y, 148.0, 26.0),
            xlqy_core::tr!("账号登录"),
        ),
        (
            AuthTab::Register,
            "session.login.tab.register",
            (404.0, y, 148.0, 26.0),
            xlqy_core::tr!("注册账号"),
        ),
    ];
    for (tab, id, logical, label) in tabs {
        let active = current == tab;
        let rect = frame.rect(logical);
        frame.interactive.push(rect);
        let resp = ui.interact(rect, egui::Id::new(id), egui::Sense::click());
        if !busy && resp.clicked() {
            let mut st = reg_state().lock().unwrap_or_else(|e| e.into_inner());
            st.tab = tab;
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
            (!busy).then_some(if tab == AuthTab::Login {
                "tab_login"
            } else {
                "tab_register"
            }),
        );
    }
}

fn draw_register_form(
    context: &egui::Context,
    ui: &mut egui::Ui,
    frame: &mut SessionFrame<'_>,
    busy: bool,
) {
    let (mut acc, mut qq, mut pwd, mut pwd2, submitting, status) = {
        let st = reg_state().lock().unwrap_or_else(|e| e.into_inner());
        (
            st.account.clone(),
            st.qq.clone(),
            st.password.clone(),
            st.password2.clone(),
            st.submitting,
            st.status.clone(),
        )
    };
    let disabled = busy || submitting;

    let rows = [
        (202.0, xlqy_core::tr!("账 号"), xlqy_core::tr!("3–30 位字母/数字/_"), false, 30usize, "session.login.reg.account"),
        (242.0, xlqy_core::tr!("联系 QQ"), xlqy_core::tr!("必填：5–12 位纯数字"), false, 12usize, "session.login.reg.qq"),
        (282.0, xlqy_core::tr!("密 码"), xlqy_core::tr!("6–30 位登录密码"), true, 30usize, "session.login.reg.password"),
        (322.0, xlqy_core::tr!("确认密码"), xlqy_core::tr!("再次输入密码"), true, 30usize, "session.login.reg.password2"),
    ];
    let values = [&mut acc, &mut qq, &mut pwd, &mut pwd2];
    for (idx, (y, label, hint, is_pwd, limit, node_id)) in rows.into_iter().enumerate() {
        ui.painter().text(
            frame.rect((236.0, y, 64.0, 26.0)).left_center(),
            egui::Align2::LEFT_CENTER,
            label,
            crate::screen_ui::fonts::source(frame.plane.scale),
            egui::Color32::from_rgb(232, 214, 166),
        );
        paint_input_box(ui, frame, (302.0, y, 250.0, 26.0));
        let edit_rect = frame.rect((308.0, y + 3.0, 238.0, 20.0));
        frame.interactive.push(edit_rect);
        let mut edit = egui::TextEdit::singleline(values[idx])
            .interactive(!disabled)
            .frame(egui::Frame::NONE)
            .char_limit(limit)
            .hint_text(hint)
            .text_color(if disabled {
                egui::Color32::from_gray(190)
            } else {
                egui::Color32::WHITE
            });
        if is_pwd {
            edit = edit.password(true);
        }
        ui.put(edit_rect, edit);
        frame.record(
            node_id,
            "session.login.panel",
            UiNodeKind::Container,
            (308.0, y + 3.0, 238.0, 20.0),
            Vec::new(),
            None,
        );
    }

    {
        let mut st = reg_state().lock().unwrap_or_else(|e| e.into_inner());
        st.account = acc;
        st.qq = qq;
        st.password = pwd;
        st.password2 = pwd2;
    }

    // Status message line
    let (status_text, status_color) = match status {
        Some((true, msg)) => (msg, egui::Color32::from_rgb(122, 236, 186)),
        Some((false, msg)) => (msg, egui::Color32::from_rgb(255, 148, 148)),
        None => (
            xlqy_core::tr!("注册账号需填写 QQ 号（仅用于找回与核验）").to_owned(),
            egui::Color32::from_rgb(176, 198, 210),
        ),
    };
    ui.painter().text(
        frame.rect((230.0, 360.0, 340.0, 22.0)).center(),
        egui::Align2::CENTER_CENTER,
        &status_text,
        crate::screen_ui::fonts::source(frame.plane.scale * 0.94),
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
        if submitting {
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
        submit_in_game_register(context);
    } else if !disabled && back_resp.clicked() {
        reg_state().lock().unwrap_or_else(|e| e.into_inner()).tab = AuthTab::Login;
    }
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
        frame.rect((246.0, 222.0, 52.0, 26.0)).left_center(),
        egui::Align2::LEFT_CENTER,
        xlqy_core::tr!("账 号"),
        crate::screen_ui::fonts::source(frame.plane.scale),
        egui::Color32::from_rgb(232, 214, 166),
    );
    paint_input_box(ui, frame, (300.0, 222.0, 250.0, 26.0));
    let rect = (306.0, 225.0, 238.0, 20.0);
    let screen_rect = frame.rect(rect);
    frame.interactive.push(screen_rect);
    let mut value = state.account.clone();
    let response = ui.put(
        screen_rect,
        egui::TextEdit::singleline(&mut value)
            .interactive(!busy)
            .frame(egui::Frame::NONE)
            .char_limit(30)
            .hint_text(xlqy_core::tr!("请输入已注册账号"))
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
        frame.rect((246.0, 264.0, 52.0, 26.0)).left_center(),
        egui::Align2::LEFT_CENTER,
        xlqy_core::tr!("密 码"),
        crate::screen_ui::fonts::source(frame.plane.scale),
        egui::Color32::from_rgb(232, 214, 166),
    );
    paint_input_box(ui, frame, (300.0, 264.0, 250.0, 26.0));
    let rect = (306.0, 267.0, 238.0, 20.0);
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

fn remember_login(
    ui: &mut egui::Ui,
    frame: &mut SessionFrame<'_>,
    state: &xlqy_app::SessionState,
    busy: bool,
) {
    let rect = (300.0, 308.0, 118.0, 18.0);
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
    let check = frame.rect((302.0, 311.0, 11.0, 11.0));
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
        frame.rect((317.0, 308.0, 98.0, 18.0)).left_center(),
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

fn paint_status(ui: &mut egui::Ui, frame: &mut SessionFrame<'_>, state: &xlqy_app::SessionState) {
    let reg_notice = reg_state()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .status
        .clone();
    let (value, color) = if !state.status.is_empty() {
        (state.status.clone(), egui::Color32::from_rgb(255, 206, 128))
    } else if let Some((ok, msg)) = reg_notice {
        (
            msg,
            if ok {
                egui::Color32::from_rgb(122, 236, 186)
            } else {
                egui::Color32::from_rgb(255, 148, 148)
            },
        )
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
        crate::screen_ui::fonts::source(frame.plane.scale * 0.94),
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
            font_size_centi: 1128,
            color: "ui.text".into(),
        }],
        None,
    );
}

fn paint_portal_link(
    context: &egui::Context,
    ui: &mut egui::Ui,
    frame: &mut SessionFrame<'_>,
    y: f32,
    busy: bool,
) {
    let rect = (234.0, y, 332.0, 22.0);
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
    let label = xlqy_core::tr!("官网独立账号中心（支持网页注册/查询角色）↗");
    ui.painter().text(
        screen_rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        crate::screen_ui::fonts::source(frame.plane.scale * 0.9),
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
            font_size_centi: 1080,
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
