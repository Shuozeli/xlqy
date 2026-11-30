use bevy_egui::egui;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use crate::ui;

use super::log_chrome::{draw_line_background, draw_scrollbar};
use super::super::HudFrame;

const CHAT_TOP: f32 = 390.0;
const CHAT_BOTTOM: f32 = 479.0;
const CHAT_LINE_COUNT: usize = 7;
const SYSTEM_TOP: f32 = 491.0;
const SYSTEM_BOTTOM: f32 = 522.0;
const SYSTEM_LINE_COUNT: usize = 3;
pub(super) const LINE_HEIGHT: f32 = 14.0;

pub(super) fn draw(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    world: &ui::WorldSnapshot,
    model: &ui::UiModel,
) {
    let in_chat_window = |line: &&ui::ChatLine| {
        ui::routes_to(line, ui::ChatRoute::ChatWindow)
            && model.chat_channel_enabled[usize::from(line.channel)]
    };
    let wrapped_rows: Vec<(&ui::ChatLine, String, bool)> = world
        .chat_log
        .iter()
        .filter(in_chat_window)
        .flat_map(|line| {
            let label = ui::chat_window_label(line, &world.char.name);
            wrap_chat_line(&label, 480.0)
                .into_iter()
                .enumerate()
                .map(move |(sub_idx, segment)| (line, segment, sub_idx == 0))
        })
        .collect();
    let chat_count = wrapped_rows.len();
    let chat_lines = wrapped_rows
        .into_iter()
        .rev()
        .skip(model.chat_scroll)
        .take(CHAT_LINE_COUNT)
        .collect::<Vec<_>>();
    let visible_count = chat_lines.len();
    for (index, (line, label, has_sender)) in chat_lines.into_iter().rev().enumerate() {
        let channel = ui::CHAT_WINDOW_TAGS
            .get(usize::from(line.channel))
            .copied()
            .unwrap_or("?");
        let y = CHAT_BOTTOM - 1.0 - (visible_count - 1 - index) as f32 * LINE_HEIGHT;
        draw_line_background(ui, frame, model, &label, y, "hud.chat-log");

        let color = chat_color(model.chat_colors[usize::from(line.channel)]);
        if has_sender {
            let sender_width =
                source_text_width(&format!("【{channel}】{}：", line.from)).clamp(24.0, 480.0);
            let sender_source = (11.0, y, sender_width, LINE_HEIGHT);
            let sender_rect = frame.rect(
                sender_source.0,
                sender_source.1,
                sender_source.2,
                sender_source.3,
            );
            let sender_id = format!("hud.chat.log.{index}.sender");
            let sender_response = frame.interact(ui, &sender_id, sender_rect);
            let valid_sender = !line.from.is_empty() && line.from != world.char.name;
            let control_down = ui.input(|input| input.modifiers.ctrl);
            if sender_response.clicked() && control_down && valid_sender {
                frame
                    .events
                    .push(ui::UiEvent::ChatTargetChanged(line.from.clone()));
                frame
                    .events
                    .push(ui::UiEvent::ChatFocus(ui::ChatFocus::Draft));
            }
            if sender_response.secondary_clicked() && control_down && valid_sender {
                if let Some(pointer) = sender_response.interact_pointer_pos() {
                    let x =
                        ((pointer.x - frame.plane.origin.x) / frame.plane.scale).round() as i16;
                    let y =
                        ((pointer.y - frame.plane.origin.y) / frame.plane.scale).round() as i16;
                    frame.events.push(ui::UiEvent::ChatPlayerMenuOpened {
                        name: line.from.clone(),
                        x,
                        y,
                    });
                }
            }
            frame.record(
                sender_id,
                "hud.chat-log",
                UiNodeKind::Button,
                sender_source,
                Vec::new(),
                Some("typed_ui_event"),
            );
        }
        text(
            ui,
            frame,
            &format!("hud.chat.log.{index}"),
            "hud.chat-log",
            &label,
            11.0,
            y,
            480.0,
            LINE_HEIGHT,
            color,
        );
    }

    draw_gm_log(ui, frame, world, model);
    draw_scrollbar(
        ui,
        frame,
        "hud.chat-log",
        CHAT_TOP,
        CHAT_BOTTOM,
        chat_count,
        CHAT_LINE_COUNT,
        model.chat_scroll,
        ui::UiEvent::ChatScroll,
    );
    draw_system_log(ui, frame, world, model);
}

fn draw_gm_log(
    ui: &egui::Ui,
    frame: &mut HudFrame<'_>,
    world: &ui::WorldSnapshot,
    model: &ui::UiModel,
) {
    let Some(line) = world
        .chat_log
        .iter()
        .rev()
        .find(|line| ui::routes_to(line, ui::ChatRoute::GmBanner))
    else {
        return;
    };
    let label = ui::gm_banner_label(line);
    let y = CHAT_TOP - 12.0;
    draw_line_background(ui, frame, model, &label, y, "hud.gm-log");
    text(
        ui,
        frame,
        "hud.gm-log",
        "hud.chat-log",
        &label,
        11.0,
        y,
        480.0,
        LINE_HEIGHT,
        egui::Color32::from_rgb(233, 113, 33),
    );
}

/// Each tip option gates exactly one source line (CHAT-10):
/// 好友上下线提示 gates 「好友『%s』上线了/下线了」 (GameMain.cpp:1435-1447),
/// matched by its whole template; 物品提示 gates the RecvSpcGetItem line
/// 「你得到了%s，数量：%d」 (GameMain.cpp:2347-2352), which the server tags
/// as `item_receipt` (WORLD-11), never the 你得到了N仙币/经验/元神 stat lines.
/// 金钱提示 (m_GoldTip) is stored but never read, so it gates nothing.
fn system_log_option_allows(options: &[bool; 26], line: &ui::ChatLine) -> bool {
    let text = &line.text;
    let friend_presence =
        text.starts_with("好友『") && (text.ends_with("』上线了") || text.ends_with("』下线了"));
    let hidden = (friend_presence && !options[ui::SystemOption::FriendPresenceTip.index()])
        || (line.item_receipt && !options[ui::SystemOption::ItemAcquisitionTip.index()]);
    !hidden
}

fn draw_system_log(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    world: &ui::WorldSnapshot,
    model: &ui::UiModel,
) {
    if !model.chat_channel_enabled[usize::from(ui::chat_channel::SYSTEM)]
        || !model.system_options[ui::SystemOption::SystemLog.index()]
    {
        return;
    }
    let available_lines = SYSTEM_LINE_COUNT - usize::from(model.chat_notice.is_some());
    let in_system_log = |line: &&ui::ChatLine| {
        ui::routes_to(line, ui::ChatRoute::SystemLog)
            && system_log_option_allows(&model.system_options, line)
    };
    let system_count = world.chat_log.iter().filter(in_system_log).count();
    let system_lines = world
        .chat_log
        .iter()
        .filter(in_system_log)
        .rev()
        .skip(model.system_log_scroll)
        .take(available_lines)
        .collect::<Vec<_>>();
    let visible_count = system_lines.len() + usize::from(model.chat_notice.is_some());
    for (index, line) in system_lines.into_iter().rev().enumerate() {
        let label = ui::system_log_label(line);
        let y = SYSTEM_BOTTOM - 1.0 - (visible_count - 1 - index) as f32 * LINE_HEIGHT;
        draw_line_background(ui, frame, model, &label, y, "hud.system-log");
        text(
            ui,
            frame,
            &format!("hud.system-log.{index}"),
            "hud.system-log",
            &label,
            11.0,
            y,
            480.0,
            LINE_HEIGHT,
            chat_color(4),
        );
    }
    if let Some(notice) = model.chat_notice.as_deref() {
        let label = xlqy_core::tr!(fmt "【系】{notice}");
        let y = SYSTEM_BOTTOM - 1.0;
        draw_line_background(ui, frame, model, &label, y, "hud.system-log");
        text(
            ui,
            frame,
            "hud.system-log.local-notice",
            "hud.system-log",
            &label,
            11.0,
            y,
            480.0,
            LINE_HEIGHT,
            chat_color(4),
        );
    }
    draw_scrollbar(
        ui,
        frame,
        "hud.system-log",
        SYSTEM_TOP,
        SYSTEM_BOTTOM,
        system_count,
        available_lines.max(1),
        model.system_log_scroll,
        ui::UiEvent::SystemLogScroll,
    );
}

fn wrap_chat_line(value: &str, max_width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut width = 0.0;
    for ch in value.chars() {
        let ch_w = if ch.is_ascii() { 6.0 } else { 12.0 };
        if !current.is_empty() && width + ch_w > max_width {
            lines.push(std::mem::take(&mut current));
            width = 0.0;
        }
        current.push(ch);
        width += ch_w;
    }
    if !current.is_empty() || lines.is_empty() {
        lines.push(current);
    }
    lines
}

pub(super) fn source_text_width(value: &str) -> f32 {
    value
        .chars()
        .map(|character| if character.is_ascii() { 6.0 } else { 12.0 })
        .sum()
}

const CHAT_COLORS: [(u8, u8, u8); 28] = [
    (158, 11, 14),
    (171, 160, 0),
    (0, 166, 81),
    (0, 174, 239),
    (255, 0, 0),
    (255, 255, 0),
    (0, 255, 0),
    (0, 255, 255),
    (50, 150, 255),
    (236, 0, 146),
    (246, 150, 121),
    (196, 223, 155),
    (125, 167, 217),
    (255, 0, 255),
    (242, 108, 79),
    (163, 211, 156),
    (122, 204, 200),
    (242, 101, 34),
    (199, 178, 154),
    (255, 255, 255),
    (0, 191, 243),
    (247, 148, 29),
    (198, 156, 109),
    (205, 205, 205),
    (135, 129, 189),
    (189, 140, 191),
    (244, 154, 193),
    (242, 109, 125),
];

pub(super) fn chat_color(index: u8) -> egui::Color32 {
    let (r, g, b) = CHAT_COLORS
        .get(usize::from(index))
        .copied()
        .unwrap_or((255, 255, 255));
    egui::Color32::from_rgb(r, g, b)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn text(
    ui: &egui::Ui,
    frame: &mut HudFrame<'_>,
    id: &str,
    parent: &str,
    value: &str,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    color: egui::Color32,
) {
    let rect = frame.rect(x, y, width, height);
    ui.painter().with_clip_rect(rect).text(
        rect.left_center(),
        egui::Align2::LEFT_CENTER,
        value,
        crate::screen_ui::fonts::source(frame.plane.scale),
        color,
    );
    frame.record(
        id,
        parent,
        UiNodeKind::Text,
        (x, y, width, height),
        vec![UiPaintTrace::Text {
            value: value.into(),
            role: id.into(),
            font_size_centi: 1200,
            color: "ui.text".into(),
        }],
        None,
    );
}

#[cfg(test)]
#[path = "log_tests.rs"]
mod tests;
