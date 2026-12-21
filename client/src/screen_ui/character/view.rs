use bevy_egui::egui;
use xlqy_testkit::{UiImageMode, UiNodeKind, UiPaintTrace};

use crate::{
    screen_ui::{frame::ScreenFrame, source_text},
    ui,
};

use super::{assets, layout, model::CharacterRenderPlan};

const FONT_SIZE: f32 = 12.0;
const TEXT: egui::Color32 = egui::Color32::from_rgb(229, 221, 188);
const PENDING: egui::Color32 = egui::Color32::from_rgb(100, 250, 100);
const SUBTRACTED: egui::Color32 = egui::Color32::from_rgb(250, 100, 100);

pub fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    data: &ui::CharacterView,
    v3_hud: Option<&mut crate::screen_ui::v3_panels::V3HudState>,
) {
    let plan = super::model::project(data);
    frame.record(
        "window.Character",
        "ui.screen-tree",
        UiNodeKind::Window,
        layout::WINDOW,
        Vec::new(),
        Some("screen_input_capture"),
    );
    frame.resolve_geometry("window.Character", None, Some(layout::WINDOW));
    frame.interactive_rects.push(frame.rect(
        layout::WINDOW.0,
        layout::WINDOW.1,
        layout::WINDOW.2,
        layout::WINDOW.3,
    ));

    image(
        ui,
        frame,
        "character.panel",
        "window.Character",
        "character-panel",
        layout::PANEL,
        layout::PANEL,
        [309, 376],
        None,
    );
    portrait(ui, frame, &plan);
    button(
        ui,
        frame,
        "character.portrait.previous",
        "portrait-left",
        layout::PORTRAIT_PREVIOUS,
        (95.0, 52.0, 12.0, 11.0),
        [12, 11],
        ui::UiEvent::SetPortrait((plan.portrait + 1).rem_euclid(51)),
    );
    button(
        ui,
        frame,
        "character.portrait.next",
        "portrait-right",
        layout::PORTRAIT_NEXT,
        (107.0, 52.0, 12.0, 11.0),
        [12, 11],
        ui::UiEvent::SetPortrait((plan.portrait - 1).rem_euclid(51)),
    );
    button(
        ui,
        frame,
        "window.Character.close",
        "close-button",
        layout::CLOSE,
        layout::CLOSE,
        [15, 15],
        ui::UiEvent::CloseWindow(ui::WindowId::Character),
    );

    for (index, (key, rect)) in layout::IDENTITY_VALUES.into_iter().enumerate() {
        text(
            ui,
            frame,
            &format!("character.value.{key}"),
            rect,
            &plan.identity[index],
            TEXT,
            "character.identity",
        );
    }
    for (index, (key, rect)) in layout::PRIMARY_VALUES.into_iter().enumerate() {
        let (base, suffix) = &plan.primary[index];
        suffix_text(
            ui,
            frame,
            &format!("character.value.{key}"),
            rect,
            base,
            suffix,
            PENDING,
            "character.pending",
        );
    }
    for (index, (key, rect)) in layout::RESOURCE_VALUES.into_iter().enumerate() {
        if index == 0 && data.staged > 0 {
            suffix_text(
                ui,
                frame,
                &format!("character.value.{key}"),
                rect,
                &(data.potential + data.staged).to_string(),
                &format!("-{}", data.staged),
                SUBTRACTED,
                "character.subtracted",
            );
        } else {
            text(
                ui,
                frame,
                &format!("character.value.{key}"),
                rect,
                &plan.resources[index],
                TEXT,
                "character.resource",
            );
        }
    }
    for (index, (key, rect)) in layout::COMBAT_VALUES.into_iter().enumerate() {
        text(
            ui,
            frame,
            &format!("character.value.{key}"),
            rect,
            &plan.combat[index],
            TEXT,
            "character.combat",
        );
    }

    for (index, (key, rect)) in layout::ADD_BUTTONS.into_iter().enumerate() {
        add_button(
            ui,
            frame,
            key,
            rect,
            data.stats[index].key,
            plan.available_potential,
        );
    }
    button(
        ui,
        frame,
        "character.confirm",
        "small-button",
        layout::CONFIRM,
        (21.0, 255.0, 51.0, 16.0),
        [51, 16],
        ui::UiEvent::ConfirmAlloc,
    );
    button(
        ui,
        frame,
        "character.cancel",
        "small-button",
        layout::CANCEL,
        (73.0, 255.0, 51.0, 16.0),
        [51, 16],
        ui::UiEvent::CancelAlloc,
    );
    button_label(ui, frame, layout::CONFIRM, xlqy_core::i18n::tr_ui("确定"));
    button_label(ui, frame, layout::CANCEL, xlqy_core::tr!("取消"));

    // Native 「称号」 entry pill in the Character panel header (left of ×).
    if let Some(v3) = v3_hud {
        let title_src = (232.0, 23.0, 48.0, 17.0);
        if crate::screen_ui::v3_panels::glass_pill_button(
            ui,
            frame,
            "window.Character",
            "character.titles",
            title_src,
            xlqy_core::tr!("称号"),
            v3.titles_open,
            true,
        ) {
            v3.titles_open = !v3.titles_open;
            if v3.titles_open {
                v3.needs_status_refresh = true;
            }
        }
    }
}

fn portrait(ui: &egui::Ui, frame: &mut ScreenFrame<'_>, plan: &CharacterRenderPlan) {
    let uri = assets::portrait_uri(plan.portrait_gender, plan.portrait);
    let rect = frame.rect(
        layout::PORTRAIT.0,
        layout::PORTRAIT.1,
        layout::PORTRAIT.2,
        layout::PORTRAIT.3,
    );
    let state = assets::paint(ui, uri.clone(), rect);
    frame.record(
        "character.portrait",
        "window.Character",
        UiNodeKind::Image,
        layout::PORTRAIT,
        vec![UiPaintTrace::Image {
            asset_id: format!(
                "character.portrait.{}.{:03}",
                plan.portrait_gender, plan.portrait
            ),
            mode: UiImageMode::Exact,
        }],
        None,
    );
    frame.observe_image("character.portrait", uri, state);
    frame.observe_image_size("character.portrait", [100, 125]);
    frame.resolve_geometry("character.portrait", Some(layout::PORTRAIT), None);
}

#[allow(clippy::too_many_arguments)]
fn image(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    parent: &str,
    asset_id: &str,
    semantic_rect: (f32, f32, f32, f32),
    paint_rect: (f32, f32, f32, f32),
    native_size: [u32; 2],
    hit_rect: Option<(f32, f32, f32, f32)>,
) {
    let uri = assets::image_uri(asset_id, 0);
    let rect = frame.rect(paint_rect.0, paint_rect.1, paint_rect.2, paint_rect.3);
    let state = assets::paint(ui, uri.clone(), rect);
    frame.record(
        id,
        parent,
        UiNodeKind::Image,
        semantic_rect,
        vec![UiPaintTrace::Image {
            asset_id: asset_id.into(),
            mode: UiImageMode::Exact,
        }],
        hit_rect.map(|_| "typed_ui_event"),
    );
    frame.observe_image(id, uri, state);
    frame.observe_image_size(id, native_size);
    frame.resolve_geometry(id, Some(paint_rect), hit_rect);
}

#[allow(clippy::too_many_arguments)]
fn button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    asset_id: &str,
    hit_rect: (f32, f32, f32, f32),
    paint_rect: (f32, f32, f32, f32),
    native_size: [u32; 2],
    event: ui::UiEvent,
) {
    let interaction_rect = frame.rect(hit_rect.0, hit_rect.1, hit_rect.2, hit_rect.3);
    let response = frame.interact(ui, id, interaction_rect);
    let uri = assets::image_uri(asset_id, usize::from(response.is_pointer_button_down_on()));
    let state = assets::paint(
        ui,
        uri.clone(),
        frame.rect(paint_rect.0, paint_rect.1, paint_rect.2, paint_rect.3),
    );
    if response.clicked() {
        frame.events.push(event);
    }
    frame.record(
        id,
        "window.Character",
        UiNodeKind::Button,
        hit_rect,
        vec![UiPaintTrace::Image {
            asset_id: asset_id.into(),
            mode: UiImageMode::Exact,
        }],
        Some("typed_ui_event"),
    );
    frame.observe_image(id, uri, state);
    frame.observe_image_size(id, native_size);
    frame.resolve_geometry(id, Some(paint_rect), Some(hit_rect));
}

fn add_button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    key: &str,
    rect: (f32, f32, f32, f32),
    stat: ui::Stat,
    available: i64,
) {
    let id = format!("character.add.{key}");
    let interaction_rect = frame.rect(rect.0, rect.1, rect.2, rect.3);
    let response = frame.interact(ui, &id, interaction_rect);
    let uri = assets::image_uri(
        "add-button",
        usize::from(response.is_pointer_button_down_on()),
    );
    let state = assets::paint(ui, uri.clone(), frame.rect(rect.0, rect.1, rect.2, rect.3));
    if response.clicked() {
        let control = ui.input(|input| input.modifiers.ctrl);
        let amount = if control { 5 } else { 1 };
        if available >= amount {
            frame.events.extend(std::iter::repeat_n(
                ui::UiEvent::AllocStat(stat),
                amount as usize,
            ));
        }
    }
    frame.record(
        &id,
        "window.Character",
        UiNodeKind::Button,
        rect,
        vec![UiPaintTrace::Image {
            asset_id: "add-button".into(),
            mode: UiImageMode::Exact,
        }],
        Some("typed_ui_event"),
    );
    frame.observe_image(&id, uri, state);
    frame.observe_image_size(&id, [18, 17]);
    frame.resolve_geometry(&id, Some(rect), Some(rect));
}

fn text(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    rect: (f32, f32, f32, f32),
    value: &str,
    color: egui::Color32,
    role: &str,
) {
    let size = source_text::paint(
        ui,
        frame.plane,
        frame.rect(rect.0, rect.1, rect.2, rect.3).min,
        &[(value, color)],
    );
    frame.record(
        id,
        "window.Character",
        UiNodeKind::Text,
        rect,
        vec![UiPaintTrace::Text {
            value: value.into(),
            role: role.into(),
            font_size_centi: 1200,
            color: format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b()),
        }],
        None,
    );
    frame.observe_text(id, value, FONT_SIZE, size);
    frame.resolve_geometry(id, Some(rect), None);
}

fn suffix_text(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    rect: (f32, f32, f32, f32),
    base: &str,
    suffix: &str,
    suffix_color: egui::Color32,
    suffix_role: &str,
) {
    let value = format!("{base}{suffix}");
    let origin = frame.rect(rect.0, rect.1, rect.2, rect.3).min;
    let size = source_text::paint(
        ui,
        frame.plane,
        origin,
        &[(base, TEXT), (suffix, suffix_color)],
    );
    let mut paints = vec![UiPaintTrace::Text {
        value: base.into(),
        role: "character.primary".into(),
        font_size_centi: 1200,
        color: format!("#{:02x}{:02x}{:02x}", TEXT.r(), TEXT.g(), TEXT.b()),
    }];
    if !suffix.is_empty() {
        paints.push(UiPaintTrace::Text {
            value: suffix.into(),
            role: suffix_role.into(),
            font_size_centi: 1200,
            color: format!(
                "#{:02x}{:02x}{:02x}",
                suffix_color.r(),
                suffix_color.g(),
                suffix_color.b()
            ),
        });
    }
    frame.record(id, "window.Character", UiNodeKind::Text, rect, paints, None);
    frame.observe_text(id, &value, FONT_SIZE, size);
    frame.resolve_geometry(id, Some(rect), None);
}

fn button_label(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    rect: (f32, f32, f32, f32),
    value: &str,
) {
    let target = frame.rect(rect.0, rect.1, rect.2 - 1.0, rect.3);
    let source_width = source_text::width(value);
    let origin = target.center()
        - egui::vec2(
            source_width * frame.plane.scale,
            FONT_SIZE * frame.plane.scale,
        ) * 0.5;
    source_text::paint(ui, frame.plane, origin, &[(value, TEXT)]);
}
