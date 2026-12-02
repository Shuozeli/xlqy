use bevy_egui::egui;
use xlqy_testkit::{UiNodeKind, UiPaintTrace, UiRenderTree};

use crate::screen_ui::root::SourcePlane;

use super::{assets, character_animation::CharacterCreateAnimation, frame::SessionFrame};

const ANIMATION_ID: &str = "xlqy.session.character-create.animation";

pub fn draw(
    context: &egui::Context,
    plane: SourcePlane,
    state: &xlqy_app::SessionState,
    interactive: &mut Vec<egui::Rect>,
    events: &mut Vec<xlqy_app::SessionEvent>,
    trace: &mut UiRenderTree,
) {
    context.request_repaint_after(std::time::Duration::from_millis(40));
    egui::Area::new("xlqy.session.character-create".into())
        .order(egui::Order::Foreground)
        .fixed_pos(plane.origin)
        .show(context, |ui| {
            ui.set_min_size(plane.rect.size());
            ui.set_max_size(plane.rect.size());
            let mut frame = SessionFrame::new(plane, interactive, events, trace);
            frame.record(
                "session.character-create",
                "ui.screen-tree",
                UiNodeKind::Window,
                (0.0, 0.0, 800.0, 600.0),
                Vec::new(),
                Some("screen_input_capture"),
            );
            paint_scene(ui, &mut frame, state);
            archetype_buttons(ui, &mut frame, state);
            name_input(ui, &mut frame, state);
            frame.button(
                ui,
                "session.character-create.confirm",
                "session.character-create.panel",
                (543.0, 553.0, 98.0, 20.0),
                xlqy_core::tr!("确定"),
                true,
                false,
                xlqy_app::SessionEvent::SubmitCharacterCreate,
            );
            frame.button(
                ui,
                "session.character-create.cancel",
                "session.character-create.panel",
                (655.0, 553.0, 98.0, 20.0),
                xlqy_core::tr!("取消"),
                true,
                false,
                xlqy_app::SessionEvent::BackToCharacterSelect,
            );
            paint_status(ui, &mut frame, state);
            if context.input(|input| input.key_pressed(egui::Key::Enter)) {
                frame
                    .events
                    .push(xlqy_app::SessionEvent::SubmitCharacterCreate);
            }
            if context.input(|input| input.key_pressed(egui::Key::Escape)) {
                frame
                    .events
                    .push(xlqy_app::SessionEvent::BackToCharacterSelect);
            }
        });
}

fn paint_scene(ui: &egui::Ui, frame: &mut SessionFrame<'_>, state: &xlqy_app::SessionState) {
    let now_ms = ui.ctx().input(|input| (input.time * 1_000.0) as u64);
    let id = egui::Id::new(ANIMATION_ID);
    let mut animation = ui.ctx().data_mut(|data| {
        data.get_temp::<CharacterCreateAnimation>(id)
            .unwrap_or_else(|| CharacterCreateAnimation::new(state.archetype, now_ms))
    });
    animation.synchronize_archetype(state.archetype);
    let frames_ready = assets::preload_hero_frames(ui.ctx(), state.archetype);
    if frames_ready && animation.action_is_pending() {
        if let Some(archetype) = animation.start_pending_action(now_ms) {
            assets::play_voice(archetype);
        }
    }
    let hero_frame = animation.hero_frame(now_ms);
    let (cloud_1_x, cloud_2_x) = animation.cloud_positions(now_ms);
    ui.ctx().data_mut(|data| data.insert_temp(id, animation));

    frame.image(
        ui,
        "session.character-create.background",
        "session.character-create",
        "character-create-background",
        assets::background("create"),
        (0.0, 0.0, 800.0, 600.0),
    );
    frame.image(
        ui,
        "session.character-create.cloud-1",
        "session.character-create",
        "cloud-1",
        assets::uri("character-creation/images/cloud-1_f000.png"),
        (cloud_1_x, 400.0, 800.0, 200.0),
    );
    frame.image(
        ui,
        "session.character-create.cloud-2",
        "session.character-create",
        "cloud-2",
        assets::uri("character-creation/images/cloud-2_f000.png"),
        (cloud_2_x, 430.0, 800.0, 170.0),
    );
    frame.image(
        ui,
        "session.character-create.hero",
        "session.character-create",
        &format!(
            "{}-{}-{:03}",
            state.archetype.asset_key(),
            hero_frame.phase.asset_key(),
            hero_frame.index
        ),
        assets::hero_frame(
            state.archetype,
            hero_frame.phase.asset_key(),
            hero_frame.index,
        ),
        (-30.0, 120.0, 640.0, 480.0),
    );
    let hero_hit_rect = frame.rect((-30.0, 120.0, 430.0, 340.0));
    frame.interactive.push(hero_hit_rect);
    let response = ui.interact(
        hero_hit_rect,
        egui::Id::new("session.character-create.hero-action"),
        egui::Sense::click(),
    );
    if response.clicked() {
        play_archetype_action(ui.ctx(), state.archetype, now_ms);
    }
    frame.image(
        ui,
        "session.character-create.panel",
        "session.character-create",
        "creation-panel",
        assets::uri("character-creation/images/creation-panel_f000.png"),
        (510.0, 310.0, 275.0, 275.0),
    );
    frame.image(
        ui,
        "session.character-create.name-frame",
        "session.character-create",
        "name-input-frame",
        assets::uri("character-creation/images/name-input-frame_f000.png"),
        (175.0, 562.0, 202.0, 19.0),
    );
}

fn archetype_buttons(
    ui: &mut egui::Ui,
    frame: &mut SessionFrame<'_>,
    state: &xlqy_app::SessionState,
) {
    let rects = [
        (522.0, 344.0, 122.0, 59.0),
        (651.0, 344.0, 122.0, 59.0),
        (522.0, 414.0, 122.0, 59.0),
        (651.0, 414.0, 122.0, 59.0),
        (522.0, 484.0, 122.0, 59.0),
        (651.0, 484.0, 122.0, 59.0),
    ];
    for (archetype, rect) in xlqy_app::SourceArchetype::ALL.into_iter().zip(rects) {
        let screen_rect = frame.rect(rect);
        frame.interactive.push(screen_rect);
        let response = ui.interact(
            screen_rect,
            egui::Id::new(("session.character-create.archetype", archetype.asset_key())),
            egui::Sense::click(),
        );
        if response.clicked() {
            let now_ms = ui.ctx().input(|input| (input.time * 1_000.0) as u64);
            play_archetype_action(ui.ctx(), archetype, now_ms);
            frame
                .events
                .push(xlqy_app::SessionEvent::ChooseArchetype(archetype));
        }
        frame.image(
            ui,
            &format!(
                "session.character-create.archetype.{}",
                archetype.asset_key()
            ),
            "session.character-create.panel",
            archetype.asset_key(),
            assets::archetype(archetype),
            rect,
        );
        if state.archetype == archetype {
            ui.painter().rect_stroke(
                screen_rect,
                2.0,
                egui::Stroke::new(2.0 * frame.plane.scale, egui::Color32::GOLD),
                egui::StrokeKind::Inside,
            );
        }
        frame.record(
            &format!("session.character-create.choice.{}", archetype.asset_key()),
            "session.character-create.panel",
            UiNodeKind::Button,
            rect,
            vec![UiPaintTrace::Text {
                value: archetype.label().into(),
                role: "character.archetype".into(),
                font_size_centi: 1200,
                color: "ui.text".into(),
            }],
            Some("choose_archetype"),
        );
    }
}

fn play_archetype_action(
    context: &egui::Context,
    archetype: xlqy_app::SourceArchetype,
    now_ms: u64,
) {
    let id = egui::Id::new(ANIMATION_ID);
    context.data_mut(|data| {
        let mut animation = data
            .get_temp::<CharacterCreateAnimation>(id)
            .unwrap_or_else(|| CharacterCreateAnimation::new(archetype, now_ms));
        animation.prepare_action(archetype);
        data.insert_temp(id, animation);
    });
    context.request_repaint();
}

fn name_input(ui: &mut egui::Ui, frame: &mut SessionFrame<'_>, state: &xlqy_app::SessionState) {
    // CharCreate.cpp:128-131: the 「姓名：」 label left of the edit box.
    let label_rect = (180.0, 566.0, 36.0, 13.0);
    let label = xlqy_core::tr!("姓名：");
    ui.painter().text(
        frame.rect(label_rect).left_center(),
        egui::Align2::LEFT_CENTER,
        label,
        crate::screen_ui::fonts::source(frame.plane.scale),
        egui::Color32::WHITE,
    );
    frame.record(
        "session.character-create.name-label",
        "session.character-create.name-frame",
        UiNodeKind::Text,
        label_rect,
        vec![UiPaintTrace::Text {
            value: label.into(),
            role: "session.label".into(),
            font_size_centi: 1200,
            color: "ui.text".into(),
        }],
        None,
    );
    let rect = (223.0, 562.0, 202.0, 20.0);
    let screen_rect = frame.rect(rect);
    frame.interactive.push(screen_rect);
    let mut value = state.new_character_name.clone();
    let response = ui.put(
        screen_rect,
        egui::TextEdit::singleline(&mut value)
            .frame(egui::Frame::NONE)
            .char_limit(14)
            .text_color(egui::Color32::WHITE),
    );
    if response.changed() {
        frame
            .events
            .push(xlqy_app::SessionEvent::EditCharacterName(value));
    }
    frame.record(
        "session.character-create.name",
        "session.character-create.name-frame",
        UiNodeKind::Container,
        rect,
        Vec::new(),
        Some("edit_character_name"),
    );
}

fn paint_status(ui: &egui::Ui, frame: &mut SessionFrame<'_>, state: &xlqy_app::SessionState) {
    if state.status.is_empty() {
        return;
    }
    let rect = (178.0, 532.0, 300.0, 24.0);
    ui.painter().text(
        frame.rect(rect).center(),
        egui::Align2::CENTER_CENTER,
        &state.status,
        crate::screen_ui::fonts::source(frame.plane.scale),
        egui::Color32::from_rgb(246, 218, 148),
    );
    frame.record(
        "session.character-create.status",
        "session.character-create",
        UiNodeKind::Text,
        rect,
        vec![UiPaintTrace::Text {
            value: state.status.clone(),
            role: "session.status".into(),
            font_size_centi: 1200,
            color: "ui.text".into(),
        }],
        None,
    );
}
