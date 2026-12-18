use super::layout;
use crate::{
    screen_ui::{frame::ScreenFrame, source_text},
    ui,
};
use bevy_egui::egui;
use xlqy_testkit::{UiImageMode, UiNodeKind, UiPaintTrace};

const PANEL: &str = "assets/ui/dialogue/images/panel-input_f000.png";
const BUTTONS: [&str; 2] = [
    "assets/ui/dialogue/images/button-input_f000.png",
    "assets/ui/dialogue/images/button-input_f001.png",
];
const TEXT: egui::Color32 = egui::Color32::from_rgb(255, 255, 255);

pub fn draw(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, modal: &ui::ModalView) {
    let (prompt, draft) = match modal {
        ui::ModalView::Confirm { msg, .. } => (msg.as_str(), None),
        ui::ModalView::Input { prompt, draft, .. } => (prompt.as_str(), Some(draft.as_str())),
        _ => return,
    };
    let modal_rect = frame.rect(
        layout::MODAL.0,
        layout::MODAL.1,
        layout::MODAL.2,
        layout::MODAL.3,
    );
    let panel_uri = crate::static_asset_url(PANEL);
    egui::Image::from_uri(&panel_uri)
        .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
        .fit_to_exact_size(modal_rect.size())
        .paint_at(ui, modal_rect);
    frame
        .interactive_rects
        .push(frame.plane.rect);
    frame.record(
        "modal",
        "ui.screen-tree",
        UiNodeKind::Window,
        layout::MODAL,
        vec![UiPaintTrace::Image {
            asset_id: PANEL.into(),
            mode: UiImageMode::Exact,
        }],
        Some("screen_input_capture"),
    );
    frame.observe_image(
        "modal",
        panel_uri.clone(),
        texture_state(ui.ctx(), &panel_uri),
    );
    frame.observe_image_size("modal", [201, 109]);
    frame.resolve_geometry("modal", Some(layout::MODAL), Some(layout::MODAL));
    let prompt = prompt.to_owned();
    let size = source_text::paint(
        ui,
        frame.plane,
        frame
            .rect(layout::MODAL_PROMPT.0, layout::MODAL_PROMPT.1, 1.0, 1.0)
            .min,
        &[(&prompt, TEXT)],
    );
    frame.record(
        "modal.prompt",
        "modal",
        UiNodeKind::Text,
        layout::MODAL_PROMPT,
        vec![UiPaintTrace::Text {
            value: prompt.clone(),
            role: "modal.prompt".into(),
            font_size_centi: 1200,
            color: "#ffffff".into(),
        }],
        None,
    );
    frame.observe_text("modal.prompt", &prompt, 12.0, size);
    frame.resolve_geometry("modal.prompt", Some(layout::MODAL_PROMPT), None);
    let mut submitted = false;
    let mut input_value = draft.unwrap_or_default().to_owned();
    if let Some(draft) = draft {
        input_value = draft.to_owned();
        let rect = frame.rect(
            layout::MODAL_INPUT.0,
            layout::MODAL_INPUT.1,
            layout::MODAL_INPUT.2,
            layout::MODAL_INPUT.3,
        );
        frame.interactive_rects.push(rect);
        let response = ui.put(
            rect,
            egui::TextEdit::singleline(&mut input_value)
                .font(crate::screen_ui::fonts::source(frame.plane.scale))
                .text_color(TEXT)
                .frame(egui::Frame::NONE)
                .desired_width(rect.width()),
        );
        // KmInputBox::ShowModal sets m_EditBox.m_Focused for as long as the
        // box is up (InputBox.cpp:87-94): typing reaches the box at once, not
        // the quick-bar digit hotkeys, and a click elsewhere cannot unfocus it.
        if !response.has_focus() {
            response.request_focus();
        }
        if response.changed() {
            frame
                .events
                .push(ui::UiEvent::ModalDraftChanged(input_value.clone()));
        }
        // KmInputBox::OnKeyDown VK_RETURN runs the OK handler. The single-line
        // editor drops focus on Enter, so the key itself is the signal.
        submitted = ui.input(|input| input.key_pressed(egui::Key::Enter));
        frame.record(
            "modal.input",
            "modal",
            UiNodeKind::Container,
            layout::MODAL_INPUT,
            Vec::new(),
            Some("typed_ui_event"),
        );
        frame.resolve_geometry(
            "modal.input",
            Some(layout::MODAL_INPUT),
            Some(layout::MODAL_INPUT),
        );
        // XLQY 3.0 live Chinese magnitude readout (`亿/万/千` + 0% tax) whenever pricing a stall or entering money.
        if prompt.contains(xlqy_core::tr!("价格"))
            || prompt.contains(xlqy_core::tr!("单价"))
            || prompt.contains(xlqy_core::tr!("金额"))
            || prompt.contains(xlqy_core::tr!("仙币"))
            || prompt.contains(xlqy_core::tr!("钱"))
        {
            let pill_src = (
                layout::MODAL.0 - 26.0,
                layout::MODAL.1 + layout::MODAL.3 + 6.0,
                layout::MODAL.2 + 52.0,
                28.0,
            );
            let pill_rect = frame.rect(pill_src.0, pill_src.1, pill_src.2, pill_src.3);
            let s = frame.plane.scale;
            let readout = xlqy_core::v3_ui::stall_price_input_readout(&input_value);
            let amt = input_value.trim().parse::<u64>().unwrap_or(0);
            let color = crate::screen_ui::v3_panels::money_color(amt);
            crate::screen_ui::activity_hub::fx::paint_glass_surface(
                ui.painter(),
                pill_rect,
                10.0 * s,
                crate::screen_ui::activity_hub::theme::SHEET_BG,
                crate::screen_ui::activity_hub::theme::GLASS_EDGE,
                crate::screen_ui::activity_hub::theme::GLASS_SPECULAR,
                1.0,
            );
            crate::screen_ui::glass::text(
                ui,
                frame,
                pill_src,
                (&readout, 10.2, color),
                egui::Align2::CENTER_CENTER,
            );
            frame.record(
                "modal.price_readout",
                "modal",
                UiNodeKind::Text,
                pill_src,
                vec![crate::screen_ui::glass::text_trace(
                    &readout,
                    "modal.price_readout",
                    10.2,
                    color,
                )],
                None,
            );
        }
        if submitted {
            frame
                .events
                .push(ui::UiEvent::ModalInput(input_value.clone()));
        }
    }
    if button(ui, frame, "modal.confirm", layout::MODAL_CONFIRM, xlqy_core::tr!("确定")) && !submitted {
        if draft.is_some() {
            frame.events.push(ui::UiEvent::ModalInput(input_value));
        } else {
            frame.events.push(ui::UiEvent::ModalConfirm);
        }
    }
    if button(ui, frame, "modal.cancel", layout::MODAL_CANCEL, xlqy_core::tr!("取消")) {
        frame.events.push(ui::UiEvent::ModalCancel);
    }
}

fn button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    rect: (f32, f32, f32, f32),
    label: &str,
) -> bool {
    let physical = frame.rect(rect.0, rect.1, rect.2, rect.3);
    let response = frame.interact(ui, id, physical);
    let pressed = response.is_pointer_button_down_on();
    for path in BUTTONS {
        let uri = crate::static_asset_url(path);
        let _ = texture_state(ui.ctx(), &uri);
    }
    let button_asset = BUTTONS[usize::from(pressed)];
    let uri = crate::static_asset_url(button_asset);
    egui::Image::from_uri(&uri)
        .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
        .fit_to_exact_size(physical.size())
        .paint_at(ui, physical);
    let x = rect.0 + (rect.2 - source_text::width(label)) * 0.5;
    let text_size = source_text::paint(
        ui,
        frame.plane,
        frame.rect(x, rect.1 + 4.0, 1.0, 1.0).min,
        &[(label, TEXT)],
    );
    frame.record(
        id,
        "modal",
        UiNodeKind::Button,
        rect,
        vec![
            UiPaintTrace::Image {
                asset_id: button_asset.into(),
                mode: UiImageMode::Exact,
            },
            UiPaintTrace::Text {
                value: label.into(),
                role: id.into(),
                font_size_centi: 1200,
                color: "#ffffff".into(),
            },
        ],
        Some("typed_ui_event"),
    );
    frame.observe_image(id, uri.clone(), texture_state(ui.ctx(), &uri));
    frame.observe_image_size(id, [72, 19]);
    frame.observe_interaction(id, response.hovered(), pressed);
    frame.observe_text(id, label, 12.0, text_size);
    frame.resolve_geometry(id, Some(rect), Some(rect));
    response.clicked()
}

fn texture_state(context: &egui::Context, uri: &str) -> &'static str {
    match context.try_load_texture(
        uri,
        crate::screen_ui::root::sampling::ui_texture_options(),
        egui::load::SizeHint::default(),
    ) {
        Ok(egui::load::TexturePoll::Ready { .. }) => "Loaded",
        Ok(egui::load::TexturePoll::Pending { .. }) => "Loading",
        Err(_) => "Failed",
    }
}
