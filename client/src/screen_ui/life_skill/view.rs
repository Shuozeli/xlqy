use crate::screen_ui::guide_link;
use bevy_egui::egui;
use xlqy_core::{CraftList, CraftPhase, SlotRef, UiEvent, WindowId};
use xlqy_testkit::UiNodeKind;

use crate::screen_ui::{
    assets::ScreenAssets,
    frame::ScreenFrame,
    inventory::{paint_item, paint_item_tooltip},
    source_list_box::{self, SourceListBox},
};

use super::widgets::{centered, image, image_button, label, list_box, paint};
use super::WINDOW;
pub(crate) use super::effect::{effect_frame, effect_key};
const TEXT: egui::Color32 = egui::Color32::from_rgb(0, 255, 0);
const SELECTED: egui::Color32 = egui::Color32::from_rgb(255, 238, 144);

#[allow(clippy::too_many_arguments)]
pub fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    assets: &ScreenAssets,
    world: &xlqy_core::WorldSnapshot,
    data: &xlqy_core::LifeSkillView,
    effect: Option<(&'static str, f64)>,
    v3_hud: Option<&mut crate::screen_ui::v3_panels::V3HudState>,
) {
    let pending = data
        .result
        .as_ref()
        .is_some_and(|result| result.phase == CraftPhase::Pending);
    frame.record(
        "window.LifeSkill",
        "ui.screen-tree",
        UiNodeKind::Window,
        WINDOW,
        Vec::new(),
        Some("screen_input_capture"),
    );
    frame
        .interactive_rects
        .push(frame.rect(WINDOW.0, WINDOW.1, WINDOW.2, WINDOW.3));
    image(
        ui,
        frame,
        assets.image("panel-crafting"),
        "life-skill.panel",
        "panel-crafting",
        WINDOW,
    );
    let mut hovered_tooltip = None;
    if image_button(
        ui,
        frame,
        assets.image("button-close"),
        "window.LifeSkill.close",
        "button-close",
        (289.0, 28.0, 15.0, 15.0),
        UiEvent::CloseWindow(WindowId::LifeSkill),
    ) && pending
    {
        // Combined.cpp consumes every pointer press while m_WaitComb or
        // m_BeginComb is active. The shared button records the hit target,
        // but the close event is removed before it reaches the reducer.
        frame.events.pop();
    }

    let close = (289.0, 28.0, 15.0, 15.0);
    guide_link::beside_close(ui, frame, "window.LifeSkill", xlqy_core::guide_links::GuideTopic::LifeSkills, close);

    // KmItemList(7,37,37,37,4,8): four rows by eight columns. This occupies
    // y=55..203 and deliberately ends before the three source list boxes.
    for index in 0..32usize {
        let col = index % 8;
        let row = index / 8;
        let source = (
            7.0 + col as f32 * 37.0,
            55.0 + row as f32 * 37.0,
            35.0,
            35.0,
        );
        let slot_ref = SlotRef::LifeSkill(index as u32);
        let response = frame.interact(
            ui,
            &format!("life-skill.slot.{index}"),
            frame.rect(source.0, source.1, source.2, source.3),
        );
        let item = data.slots.get(index).and_then(Option::as_ref);
        if let Some(item) = item {
            paint_item(
                ui,
                frame.plane,
                frame.rect(source.0, source.1, source.2, source.3),
                item,
            );
        }
        // Combined.cpp::OnMouseMove resolves m_HintItem from every occupied
        // crafting slot and Draw() paints its normal KmItem hint last.
        let target = frame.rect(source.0, source.1, source.2, source.3);
        let source_hovered = ui.input(|input| {
            input
                .pointer
                .hover_pos()
                .is_some_and(|position| target.contains(position))
        });
        if source_hovered && item.is_some() {
            ui.painter().rect_stroke(
                target,
                0.0,
                (1.0, egui::Color32::from_rgb(235, 203, 139)),
                egui::StrokeKind::Outside,
            );
            hovered_tooltip =
                xlqy_core::item_tooltip(world, slot_ref).map(|tooltip| (source, tooltip));
        }
        if !pending && response.clicked() {
            frame.events.push(UiEvent::SlotClicked {
                slot: slot_ref,
                occupant: xlqy_core::slot_occupant(world, slot_ref),
            });
        }
        frame.record(
            format!("life-skill.slot.{index}"),
            "window.LifeSkill",
            UiNodeKind::Button,
            source,
            Vec::new(),
            Some("typed_ui_event"),
        );
    }

    list_box(ui, frame, (16.0, 214.0, 63.0, 141.0));
    let operation_start = data.scroll_starts[0];
    for (line, operation) in data.operations.iter().skip(operation_start).take(11).enumerate() {
        let rect = (16.0, 214.0 + line as f32 * 12.0, 51.0, 12.0);
        let response = frame.interact(
            ui,
            &format!("life-skill.operation.{}", operation.action),
            frame.rect(rect.0, rect.1, rect.2, rect.3),
        );
        label(
            ui,
            frame,
            (rect.0, rect.1, 40.0, rect.3),
            &operation.label,
            if operation.selected { SELECTED } else { TEXT },
        );
        if !pending && response.clicked() {
            frame
                .events
                .push(UiEvent::SelectCraftOperation(operation.action));
        }
        frame.record(
            format!("life-skill.operation.{}", operation.action),
            "window.LifeSkill",
            UiNodeKind::Button,
            rect,
            Vec::new(),
            Some("typed_ui_event"),
        );
    }
    if let Some(line) = source_list_box::scrollbar(
        ui,
        frame,
        SourceListBox {
            id: "life-skill.operation-list",
            parent: "window.LifeSkill",
            rect: (16.0, 214.0, 63.0, 141.0),
            line_height: 12.0,
            line_index: operation_start,
            item_count: data.operations.len(),
        },
    ) {
        if !pending {
            frame.events.push(UiEvent::ScrollCraftList {
                list: CraftList::Operations,
                line,
            });
        }
    }

    list_box(ui, frame, (89.0, 214.0, 99.0, 141.0));
    let recipe_start = data.scroll_starts[1];
    for (line, (index, recipe)) in data
        .recipes
        .iter()
        .enumerate()
        .skip(recipe_start)
        .take(11)
        .enumerate()
    {
        let rect = (89.0, 214.0 + line as f32 * 12.0, 87.0, 12.0);
        let response = frame.interact(
            ui,
            &format!("life-skill.recipe.{index}"),
            frame.rect(rect.0, rect.1, rect.2, rect.3),
        );
        label(
            ui,
            frame,
            rect,
            // Combined.cpp:208/226 lists the section name, not the output.
            &recipe.recipe,
            if recipe.selected { SELECTED } else { TEXT },
        );
        if !pending && response.clicked() {
            frame.events.push(UiEvent::SelectCraftRecipe(index));
        }
        frame.record(
            format!("life-skill.recipe.{index}"),
            "window.LifeSkill",
            UiNodeKind::Button,
            rect,
            Vec::new(),
            Some("typed_ui_event"),
        );
    }
    if let Some(line) = source_list_box::scrollbar(
        ui,
        frame,
        SourceListBox {
            id: "life-skill.recipe-list",
            parent: "window.LifeSkill",
            rect: (89.0, 214.0, 99.0, 141.0),
            line_height: 12.0,
            line_index: recipe_start,
            item_count: data.recipes.len(),
        },
    ) {
        if !pending {
            frame.events.push(UiEvent::ScrollCraftList {
                list: CraftList::Recipes,
                line,
            });
        }
    }

    list_box(ui, frame, (198.0, 214.0, 99.0, 141.0));
    if let Some(recipe) = data.recipes.get(data.selected_recipe) {
        let requirement_start = data.scroll_starts[2];
        for (line, requirement) in recipe
            .requirements
            .iter()
            .skip(requirement_start)
            .take(11)
            .enumerate()
        {
            let y = 214.0 + line as f32 * 12.0;
            label(
                ui,
                frame,
                (198.0, y, 65.0, 12.0),
                &requirement.item_name,
                if requirement.owned >= u32::from(requirement.required) {
                    TEXT
                } else {
                    egui::Color32::from_rgb(255, 96, 96)
                },
            );
            label(
                ui,
                frame,
                (263.0, y, 34.0, 12.0),
                &format!("{}/{}", requirement.owned, requirement.required),
                TEXT,
            );
        }
        if let Some(line) = source_list_box::scrollbar(
            ui,
            frame,
            SourceListBox {
                id: "life-skill.requirement-list",
                parent: "window.LifeSkill",
                rect: (198.0, 214.0, 99.0, 141.0),
                line_height: 12.0,
                line_index: requirement_start,
                item_count: recipe.requirements.len(),
            },
        ) {
            if !pending {
                frame.events.push(UiEvent::ScrollCraftList {
                    list: CraftList::Requirements,
                    line,
                });
            }
        }
    } else {
        let _ = source_list_box::scrollbar(
            ui,
            frame,
            SourceListBox {
                id: "life-skill.requirement-list",
                parent: "window.LifeSkill",
                rect: (198.0, 214.0, 99.0, 141.0),
                line_height: 12.0,
                line_index: 0,
                item_count: 0,
            },
        );
    }

    let button_label = data
        .operations
        .iter()
        .find(|operation| operation.selected)
        .map_or(xlqy_core::tr!("生活技能"), |operation| operation.label.as_str());
    let button_rect = (107.0, 362.0, 98.0, 20.0);
    let response = frame.interact(
        ui,
        "life-skill.execute",
        frame.rect(button_rect.0, button_rect.1, button_rect.2, button_rect.3),
    );
    if let Some(uri) = assets.image_frame("button-crafting", usize::from(response.hovered())) {
        paint(
            ui,
            uri,
            frame.rect(button_rect.0, button_rect.1, button_rect.2, button_rect.3),
        );
    }
    centered(
        ui,
        frame,
        button_rect,
        if pending { xlqy_core::tr!("进行中") } else { button_label },
        if pending {
            egui::Color32::GRAY
        } else {
            SELECTED
        },
    );
    if !pending && response.clicked() {
        if data.selected_operation == 12 {
            frame.events.push(UiEvent::EquipmentInlay(
                xlqy_core::equipment_inlay::EquipmentInlayUiEvent::Open,
            ));
        } else {
            frame.events.extend(xlqy_core::craft_start::request(data));
        }
    }
    frame.record(
        "life-skill.execute",
        "window.LifeSkill",
        UiNodeKind::Button,
        button_rect,
        Vec::new(),
        Some("typed_ui_event"),
    );

    if let Some(v3) = v3_hud {
        if crate::screen_ui::v3_panels::glass_pill_button(
            ui,
            frame,
            "window.LifeSkill",
            "life-skill.alchemy_workshop",
            (214.0, 362.0, 82.0, 20.0),
            xlqy_core::tr!("丹器工坊"),
            v3.alchemy_open,
            !pending,
        ) {
            v3.alchemy_open = !v3.alchemy_open;
            if v3.alchemy_open {
                v3.needs_status_refresh = true;
            }
        }
    }

    if let Some((effect, elapsed_seconds)) = effect {
        if let Some(frames) = assets.windows["image_frames"][effect].as_array() {
            let index = effect_frame(pending, elapsed_seconds, frames.len());
            if let Some(uri) = index
                .and_then(|index| frames.get(index))
                .and_then(|value| value.as_str())
            {
                paint(ui, uri, frame.rect(0.0, 18.0, 320.0, 240.0));
            }
        }
    }
    if let Some((anchor, tooltip)) = hovered_tooltip {
        paint_item_tooltip(
            ui,
            frame,
            anchor,
            &tooltip,
            "life-skill",
            "window.LifeSkill",
        );
    }
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
