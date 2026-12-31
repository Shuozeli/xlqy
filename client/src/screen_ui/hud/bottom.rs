use bevy_egui::egui;
use xlqy_testkit::{UiImageMode, UiNodeKind, UiPaintTrace};

use crate::{
    screen_ui::{inventory, source_label},
    ui,
};

use super::{
    action_buttons, assets, cast, chat, model::BottomHudProjection, quick_hint, HudFrame, BOTTOM_Y,
};

const SLOT: f32 = 37.0;
/// `face/当前技能.Img` frames (exported as `current-skill_f000..f011`).
const CURRENT_SKILL_FRAMES: usize = 12;

/// Status.cpp:369-370 makes the selected-skill frame a `KmUiImage` with
/// `m_Speed = 2`; `KmUiImage::Active` (blade2 KmUiImage.cpp:31-45) advances
/// one frame every two 25 Hz `KmGame::Activate` ticks and loops.
pub(super) fn current_skill_frame(now: f64) -> usize {
    ((now.max(0.0) * 25.0 / 2.0 + 1e-6) as usize) % CURRENT_SKILL_FRAMES
}

pub fn draw(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    world: &ui::WorldSnapshot,
    model: &ui::UiModel,
    view: &BottomHudProjection,
    preparation: &crate::preparation_lifecycle::CastPreparation,
    now: f64,
) {
    let panel = frame.rect(0.0, BOTTOM_Y, 800.0, 65.0);
    let panel_uri = assets::frame_uri("main-panel", 0);
    let panel_state = assets::paint(ui, panel_uri.clone(), panel);
    frame.record(
        "hud",
        "ui.screen-tree",
        UiNodeKind::Container,
        (0.0, BOTTOM_Y, 800.0, 65.0),
        vec![UiPaintTrace::Image {
            asset_id: "main-panel".into(),
            mode: UiImageMode::Exact,
        }],
        None,
    );
    frame.observe_image("hud", panel_uri, panel_state);
    // Status.cpp OnMouseDown sets Done for every click inside the 800x65
    // panel. Claim it first so the controls registered after it still win.
    frame.claim_surface(ui, "hud.bottom-panel", panel);

    draw_quick_items(ui, frame, world, view);
    draw_quick_skills(ui, frame, world, model, view, now);
    draw_experience(ui, frame, view);
    let unread = xlqy_core::chat_window::unread_marks(model, world);
    action_buttons::draw(ui, frame, world.char.mount, unread, model.hud_popup);
    // Source chat popovers extend above the action-button strip and therefore
    // register after it for both paint and interaction order.
    chat::draw(ui, frame, world, model);
    cast::draw(ui, frame, preparation, now);
}

/// 36x36 item grid image (`GRID_SIZE`, KmItem.h:48).
pub(super) const ITEM_ICON: f32 = 36.0;
/// 30x30 skill icon (`m_Rect.right = left + 30`, KmSkillList.cpp:25).
pub(super) const SKILL_ICON: f32 = 30.0;

/// Status.cpp:393/408 pen the hotkeys at `3 + i*37` / `198 + i*37` and
/// `Y + 2`, i.e. one pixel right of and one pixel above the slot origin.
pub(super) fn hotkey_origin(slot_x: f32) -> (f32, f32) {
    (slot_x + 1.0, BOTTOM_Y + 2.0)
}

fn draw_quick_items(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    world: &ui::WorldSnapshot,
    view: &BottomHudProjection,
) {
    frame.record(
        "hud.quick-items",
        "hud",
        UiNodeKind::Container,
        (2.0, BOTTOM_Y + 3.0, SLOT * 5.0, SLOT),
        Vec::new(),
        None,
    );
    for (index, item) in view.quick_items.iter().enumerate() {
        let x = 2.0 + index as f32 * SLOT;
        let id = format!("hud.quick-item.{index}");
        let rect = frame.rect(x, BOTTOM_Y + 3.0, SLOT, SLOT);
        let response = frame.interact(ui, &id, rect);
        if response.clicked() || response.secondary_clicked() {
            frame.events.push(super::quick_items::click_event(
                index as u32,
                response.secondary_clicked(),
                item.as_ref().map(|item| item.occupant.clone()),
            ));
        }
        frame.record(
            id.clone(),
            "hud.quick-items",
            UiNodeKind::Slot,
            (x, BOTTOM_Y + 3.0, SLOT, SLOT),
            vec![UiPaintTrace::ItemSlot {
                container: "quick-item".into(),
                index: index as u32,
                item_id: item.as_ref().map(|item| item.name.clone()),
                icon_id: item
                    .as_ref()
                    .filter(|item| !item.icon.is_empty())
                    .map(|item| item.icon.clone()),
                quantity: item.as_ref().map_or(0, |item| item.quantity),
                enchant: 0,
            }],
            Some("typed_ui_event"),
        );
        if let Some(item) = item {
            if !item.icon.is_empty() {
                // KmItem::DrawItem blits the 36x36 grid image at the slot origin.
                let icon_rect = frame.rect(x, BOTTOM_Y + 3.0, ITEM_ICON, ITEM_ICON);
                let uri = assets::runtime_uri(&item.icon);
                let state = assets::paint(ui, uri.clone(), icon_rect);
                frame.record(
                    format!("{id}.icon"),
                    id.clone(),
                    UiNodeKind::Image,
                    (x, BOTTOM_Y + 3.0, ITEM_ICON, ITEM_ICON),
                    vec![UiPaintTrace::Image {
                        asset_id: item.icon.clone(),
                        mode: UiImageMode::Exact,
                    }],
                    None,
                );
                frame.observe_image(&format!("{id}.icon"), uri, state);
            }
            if item.quantity > 1 {
                let value = item.quantity.to_string();
                source_label::paint(
                    ui,
                    frame,
                    &format!("{id}.quantity"),
                    &id,
                    "hud.quick-item.quantity",
                    &value,
                    source_label::bottom_right(x, BOTTOM_Y + 3.0, ITEM_ICON, ITEM_ICON, &value),
                    source_label::QUANTITY,
                );
            }
        }
        source_label::paint(
            ui,
            frame,
            &format!("{id}.hotkey"),
            &id,
            "hud.quick-item.hotkey",
            &(index + 1).to_string(),
            hotkey_origin(x),
            source_label::HOTKEY,
        );
        if item.is_some() && inventory::item_hovered(ui, &response, rect) {
            quick_hint::item(ui, frame, world, index, x);
        }
    }
}

fn draw_quick_skills(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    world: &ui::WorldSnapshot,
    model: &ui::UiModel,
    view: &BottomHudProjection,
    now: f64,
) {
    frame.record(
        "hud.quick-skills",
        "hud",
        UiNodeKind::Container,
        (197.0, BOTTOM_Y + 3.0, SLOT * 10.0, SLOT),
        Vec::new(),
        None,
    );
    for (index, skill) in view.quick_skills.iter().enumerate() {
        let x = 197.0 + index as f32 * SLOT;
        let id = format!("hud.quick-skill.{index}");
        let rect = frame.rect(x, BOTTOM_Y + 3.0, SLOT, SLOT);
        let response = frame.interact(ui, &id, rect);
        if response.clicked() || response.secondary_clicked() {
            if let Some(event) = super::quick_items::skill_click_event(
                index as u32,
                response.secondary_clicked(),
                skill.as_ref().map(|skill| skill.skill_id.clone()),
            ) {
                frame.events.push(event);
            }
        }
        let paint = skill.as_ref().map_or_else(Vec::new, |skill| {
            vec![UiPaintTrace::Image {
                asset_id: skill.skill_id.clone(),
                mode: UiImageMode::Exact,
            }]
        });
        frame.record(
            id.clone(),
            "hud.quick-skills",
            UiNodeKind::Slot,
            (x, BOTTOM_Y + 3.0, SLOT, SLOT),
            paint,
            Some("typed_ui_event"),
        );
        if let Some(skill) = skill {
            // KmSkill::DrawQuick blits the 30x30 icon at slot + (3, 3).
            let icon_rect = frame.rect(x + 3.0, BOTTOM_Y + 6.0, SKILL_ICON, SKILL_ICON);
            let uri = assets::runtime_uri(&skill.skill_id);
            let state = assets::paint(ui, uri.clone(), icon_rect);
            frame.record(
                format!("{id}.icon"),
                id.clone(),
                UiNodeKind::Image,
                (x + 3.0, BOTTOM_Y + 6.0, SKILL_ICON, SKILL_ICON),
                vec![UiPaintTrace::Image {
                    asset_id: skill.skill_id.clone(),
                    mode: UiImageMode::Exact,
                }],
                None,
            );
            frame.observe_image(&format!("{id}.icon"), uri, state);
            let clock_id = egui::Id::new(("hud.quick-skills.cooldown", index, &skill.skill_id));
            let cooling = ui.ctx().data_mut(|data| {
                let clock =
                    data.get_temp_mut_or_default::<super::cooldown_clock::CooldownClock>(clock_id);
                clock.observe_progress(skill.progress, now);
                clock.frame(
                        skill.cooldown_remaining,
                        skill.cooldown_total,
                        now,
                        assets::COOLDOWN_FRAMES,
                    )
            });
            if let Some(cooling) = cooling {
                // KmSkill::DrawQuick draws the 30x30 strip frame over the icon.
                let overlay_rect = frame.rect(x + 3.0, BOTTOM_Y + 6.0, 30.0, 30.0);
                let overlay_uri = assets::cooldown_uri(cooling);
                let overlay_state = assets::paint_over(ui, overlay_uri.clone(), overlay_rect);
                // The observation needs its own semantic node: without it
                // `observe_image` panics as soon as any skill starts cooling.
                frame.record(
                    format!("{id}.cooldown"),
                    id.clone(),
                    UiNodeKind::Image,
                    (x + 3.0, BOTTOM_Y + 6.0, 30.0, 30.0),
                    vec![UiPaintTrace::Image {
                        asset_id: overlay_uri.clone(),
                        mode: UiImageMode::Exact,
                    }],
                    None,
                );
                frame.observe_image(&format!("{id}.cooldown"), overlay_uri, overlay_state);
            }
        }
        // The source bar never draws a level number; only the hotkey.
        source_label::paint(
            ui,
            frame,
            &format!("{id}.hotkey"),
            &id,
            "hud.quick-skill.hotkey",
            &format!("F{}", index + 1),
            hotkey_origin(x),
            source_label::HOTKEY,
        );
        if let Some(skill) = skill.as_ref() {
            if inventory::item_hovered(ui, &response, rect) {
                quick_hint::skill(ui, frame, world, index, &skill.skill_id, x);
            }
        }
    }

    let current_x = 197.0 + f32::from(model.current_quick_skill.min(9)) * SLOT;
    let current = frame.rect(current_x, BOTTOM_Y + 3.0, 37.0, 37.0);
    let current_uri = assets::frame_uri("current-skill", current_skill_frame(now));
    let current_state = assets::paint_over(ui, current_uri.clone(), current);
    frame.record(
        "hud.current-skill",
        "hud",
        UiNodeKind::Image,
        (current_x, BOTTOM_Y + 3.0, 37.0, 37.0),
        vec![UiPaintTrace::Image {
            asset_id: "current-skill".into(),
            mode: UiImageMode::Exact,
        }],
        None,
    );
    frame.observe_image("hud.current-skill", current_uri, current_state);
}

fn draw_experience(ui: &egui::Ui, frame: &mut HudFrame<'_>, view: &BottomHudProjection) {
    frame.record(
        "hud.experience",
        "hud",
        UiNodeKind::Container,
        (2.0, BOTTOM_Y + 56.0, 750.0, 3.0),
        Vec::new(),
        None,
    );
    let uri = assets::frame_uri("exp-bar", 0);
    let state = assets::paint_cropped(
        ui,
        uri.clone(),
        frame.rect(2.0, BOTTOM_Y + 56.0, 750.0, 3.0),
        view.experience_fraction,
    );
    frame.record(
        "hud.experience.fill",
        "hud.experience",
        UiNodeKind::Image,
        (2.0, BOTTOM_Y + 56.0, 750.0 * view.experience_fraction, 3.0),
        vec![UiPaintTrace::Image {
            asset_id: "exp-bar".into(),
            mode: UiImageMode::Exact,
        }],
        None,
    );
    frame.observe_image("hud.experience.fill", uri, state);
    source_label::paint(
        ui,
        frame,
        "hud.experience.label",
        "hud",
        "hud.experience.label",
        &view.experience_label,
        experience_label_origin(&view.experience_label),
        source_label::HOTKEY,
    );
}

/// `m_ExpValue.Init(749, 49, 55, 12)` with `atCenter` and colour `0xfff0`
/// (Status.cpp:337-340): KmUiLabel::Draw pens at
/// `X + (m_Width - strlen * 6) / 2` in C integer division (KmUiLabel.cpp:44-46).
pub(super) fn experience_label_origin(value: &str) -> (f32, f32) {
    let offset = (55 - value.len() as i32 * 6) / 2;
    (749.0 + offset as f32, BOTTOM_Y + 49.0)
}
