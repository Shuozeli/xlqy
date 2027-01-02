use crate::screen_ui::guide_link;
use bevy_egui::egui;
use xlqy_testkit::{UiImageMode, UiNodeKind, UiPaintTrace};

use crate::{
    screen_ui::{frame::ScreenFrame, source_text},
    ui,
};

use super::{assets, layout, model::CharacterRenderPlan};

mod widgets;
use widgets::{add_button, button, button_label, image, suffix_text, text};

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
    // Place 「?」 cleanly to the left of 「衣橱」 (180..228) on the header bar.
    guide_link::draw(
        ui,
        frame,
        "window.Character",
        xlqy_core::guide_links::GuideTopic::Grades,
        (161.0, 28.5),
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

    // Native 「衣橱」 and 「称号」 entry pills in the Character panel header (left of ×).
    if let Some(v3) = v3_hud {
        let wardrobe_src = (180.0, 23.0, 48.0, 17.0);
        if crate::screen_ui::v3_panels::glass_pill_button(
            ui,
            frame,
            "window.Character",
            "character.wardrobe",
            wardrobe_src,
            xlqy_core::tr!("衣橱"),
            v3.wardrobe_open,
            true,
        ) {
            v3.wardrobe_open = !v3.wardrobe_open;
            if v3.wardrobe_open {
                v3.titles_open = false;
                v3.gacha_open = false;
                v3.needs_status_refresh = true;
            }
        }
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
                v3.wardrobe_open = false;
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
