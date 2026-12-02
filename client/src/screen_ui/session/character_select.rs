use bevy_egui::egui;
use xlqy_testkit::{UiNodeKind, UiPaintTrace, UiRenderTree};

use crate::screen_ui::root::SourcePlane;

use super::{assets, character_animation::CharacterCreateAnimation, frame::SessionFrame};

const ANIMATION_ID: &str = "xlqy.session.character-select.animation";

#[derive(Clone, Copy)]
struct SelectAnimationState {
    selected: usize,
    animation: CharacterCreateAnimation,
}

impl SelectAnimationState {
    fn sync(
        &mut self,
        selected: usize,
        archetype: xlqy_app::SourceArchetype,
        replay_action: bool,
    ) {
        if self.selected != selected {
            self.selected = selected;
            self.animation.prepare_action(archetype);
        } else {
            self.animation.synchronize_archetype(archetype);
            if replay_action {
                self.animation.prepare_action(archetype);
            }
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
    context.request_repaint_after(std::time::Duration::from_millis(40));
    egui::Area::new("xlqy.session.character-select".into())
        .order(egui::Order::Foreground)
        .fixed_pos(plane.origin)
        .show(context, |ui| {
            ui.set_min_size(plane.rect.size());
            ui.set_max_size(plane.rect.size());
            let mut frame = SessionFrame::new(plane, interactive, events, trace);
            frame.record(
                "session.character-select",
                "ui.screen-tree",
                UiNodeKind::Window,
                (0.0, 0.0, 800.0, 600.0),
                Vec::new(),
                Some("screen_input_capture"),
            );
            frame.image(
                ui,
                "session.character-select.background",
                "session.character-select",
                "character-select-background",
                assets::background("select"),
                (0.0, 0.0, 800.0, 600.0),
            );
            let mut replay_action = false;
            let selected_archetype = state
                .selected_character()
                .and_then(xlqy_app::LobbyCharacter::archetype);
            if selected_archetype.is_some() {
                // Allow clicking directly on the displayed character figure to replay its animation.
                let hero_hit = frame.rect((120.0, 170.0, 360.0, 360.0));
                frame.interactive.push(hero_hit);
                let hero_resp = ui
                    .interact(
                        hero_hit,
                        egui::Id::new("session.character-select.hero.hit"),
                        egui::Sense::click(),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if hero_resp.clicked() {
                    replay_action = true;
                }
            }
            frame.image(
                ui,
                "session.character-select.panel",
                "session.character-select",
                "character-select-panel",
                assets::uri("session/images/character-panel_f000.png"),
                (630.0, 223.0, 148.0, 357.0),
            );
            if character_rows(ui, &mut frame, state) == Some(state.selected) {
                replay_action = true;
            }
            if let Some(archetype) = selected_archetype {
                let now_ms = ui.ctx().input(|input| (input.time * 1_000.0) as u64);
                let id = egui::Id::new(ANIMATION_ID);
                let mut anim_state = ui.ctx().data_mut(|data| {
                    data.get_temp::<SelectAnimationState>(id)
                        .unwrap_or(SelectAnimationState {
                            selected: state.selected,
                            animation: CharacterCreateAnimation::new(archetype, now_ms),
                        })
                });
                anim_state.sync(state.selected, archetype, replay_action);
                let frames_ready = assets::preload_hero_frames(ui.ctx(), archetype);
                if frames_ready && anim_state.animation.action_is_pending() {
                    if let Some(started) = anim_state.animation.start_pending_action(now_ms) {
                        assets::play_voice(started);
                    }
                }
                let hero_frame = anim_state.animation.hero_frame(now_ms);
                ui.ctx().data_mut(|data| data.insert_temp(id, anim_state));
                frame.image(
                    ui,
                    "session.character-select.hero",
                    "session.character-select",
                    &format!(
                        "{}-{}-{:03}",
                        archetype.asset_key(),
                        hero_frame.phase.asset_key(),
                        hero_frame.index,
                    ),
                    assets::hero_frame(archetype, hero_frame.phase.asset_key(), hero_frame.index),
                    (-20.0, 110.0, 640.0, 480.0),
                );
            }
            bottom_buttons(ui, &mut frame, state);
            page_buttons(ui, &mut frame, state);
            paint_status(ui, &mut frame, state);
            if let Some(draft) = state.delete_prompt.as_deref() {
                super::delete_prompt::draw(ui, &mut frame, draft);
                return;
            }
            let already_submitted = frame
                .events
                .iter()
                .any(|event| matches!(event, xlqy_app::SessionEvent::SubmitSelectedCharacter));
            if !already_submitted && context.input(|input| input.key_pressed(egui::Key::Enter)) {
                frame
                    .events
                    .push(xlqy_app::SessionEvent::SubmitSelectedCharacter);
            }
        });
}

fn character_rows(
    ui: &mut egui::Ui,
    frame: &mut SessionFrame<'_>,
    state: &xlqy_app::SessionState,
) -> Option<usize> {
    let mut clicked_index = None;
    let start = state.page * 4;
    for (slot, character) in state.characters.iter().skip(start).take(4).enumerate() {
        let index = start + slot;
        let rect = (642.0, 255.0 + slot as f32 * 71.0, 121.0, 60.0);
        let screen_rect = frame.rect(rect);
        frame.interactive.push(screen_rect);
        let response = ui
            .interact(
                screen_rect,
                egui::Id::new(("session.character-select.row", index)),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if response.clicked() {
            if character.archetype().is_some() {
                clicked_index = Some(index);
                frame
                    .events
                    .push(xlqy_app::SessionEvent::SelectCharacter(index));
            }
        }
        if let Some(archetype) = character.archetype() {
            frame.image(
                ui,
                &format!("session.character-select.row.{index}.portrait"),
                "session.character-select.panel",
                archetype.asset_key(),
                assets::archetype(archetype),
                rect,
            );
        } else {
            paint_text(ui, frame, xlqy_core::tr!("角色数据错误"), rect, egui::Color32::LIGHT_RED);
        }
        if state.selected == index {
            ui.painter().rect_stroke(
                screen_rect,
                1.0,
                egui::Stroke::new(2.0 * frame.plane.scale, egui::Color32::GOLD),
                egui::StrokeKind::Inside,
            );
        }
        let name_rect = (676.0, rect.1 + 7.0, 82.0, 19.0);
        let level_rect = (676.0, rect.1 + 30.0, 82.0, 17.0);
        paint_text(ui, frame, &character.name, name_rect, egui::Color32::WHITE);
        paint_text(
            ui,
            frame,
            &xlqy_core::tr!("等级 {}", character.level),
            level_rect,
            egui::Color32::from_rgb(238, 218, 149),
        );
        frame.record(
            &format!("session.character-select.row.{index}"),
            "session.character-select.panel",
            UiNodeKind::Button,
            rect,
            vec![UiPaintTrace::Text {
                value: character.name.clone(),
                role: "character.name".into(),
                font_size_centi: 1200,
                color: "ui.text".into(),
            }],
            Some("select_character"),
        );
    }
    clicked_index
}

fn bottom_buttons(ui: &mut egui::Ui, frame: &mut SessionFrame<'_>, state: &xlqy_app::SessionState) {
    frame.button(
        ui,
        "session.character-select.enter",
        "session.character-select",
        (95.0, 557.0, 98.0, 20.0),
        xlqy_core::tr!("进入游戏"),
        state
            .selected_character()
            .and_then(xlqy_app::LobbyCharacter::archetype)
            .is_some(),
        false,
        xlqy_app::SessionEvent::SubmitSelectedCharacter,
    );
    frame.button(
        ui,
        "session.character-select.create",
        "session.character-select",
        (215.0, 557.0, 98.0, 20.0),
        xlqy_core::tr!("新建角色"),
        state.characters.len() < 4,
        false,
        xlqy_app::SessionEvent::OpenCharacterCreate,
    );
    frame.button(
        ui,
        "session.character-select.delete",
        "session.character-select",
        (335.0, 557.0, 98.0, 20.0),
        xlqy_core::tr!("删除角色"),
        state.selected_character().is_some(),
        false,
        xlqy_app::SessionEvent::OpenCharacterDelete,
    );
    frame.button(
        ui,
        "session.character-select.back",
        "session.character-select",
        (455.0, 557.0, 98.0, 20.0),
        xlqy_core::tr!("返回上步"),
        true,
        false,
        xlqy_app::SessionEvent::BackToLogin,
    );
}

fn page_buttons(ui: &mut egui::Ui, frame: &mut SessionFrame<'_>, state: &xlqy_app::SessionState) {
    frame.button(
        ui,
        "session.character-select.previous",
        "session.character-select.panel",
        (636.0, 543.0, 58.0, 20.0),
        xlqy_core::tr!("上一页"),
        state.page > 0,
        false,
        xlqy_app::SessionEvent::PreviousPage,
    );
    frame.button(
        ui,
        "session.character-select.next",
        "session.character-select.panel",
        (700.0, 543.0, 58.0, 20.0),
        xlqy_core::tr!("下一页"),
        (state.page + 1) * 4 < state.characters.len(),
        false,
        xlqy_app::SessionEvent::NextPage,
    );
}

fn paint_status(ui: &egui::Ui, frame: &mut SessionFrame<'_>, state: &xlqy_app::SessionState) {
    if state.characters.is_empty() {
        paint_text(
            ui,
            frame,
            xlqy_core::tr!("尚未创建角色，请选择“新建角色”"),
            (190.0, 505.0, 360.0, 24.0),
            egui::Color32::from_rgb(241, 220, 157),
        );
    } else if !state.status.is_empty() {
        paint_text(
            ui,
            frame,
            &state.status,
            (190.0, 505.0, 360.0, 24.0),
            egui::Color32::from_rgb(241, 220, 157),
        );
    }
}

fn paint_text(
    ui: &egui::Ui,
    frame: &SessionFrame<'_>,
    value: &str,
    rect: (f32, f32, f32, f32),
    color: egui::Color32,
) {
    ui.painter().text(
        frame.rect(rect).center(),
        egui::Align2::CENTER_CENTER,
        value,
        crate::screen_ui::fonts::source(frame.plane.scale),
        color,
    );
}

#[cfg(test)]
mod tests {
    use super::SelectAnimationState;
    use crate::screen_ui::session::character_animation::{CharacterCreateAnimation, HeroPhase};
    use xlqy_app::SourceArchetype;

    #[test]
    fn switching_character_or_clicking_selected_hero_queues_action_animation() {
        let mut state = SelectAnimationState {
            selected: 0,
            animation: CharacterCreateAnimation::new(SourceArchetype::WarriorMale, 0),
        };
        assert_eq!(state.animation.hero_frame(0).phase, HeroPhase::Standing);
        assert!(!state.animation.action_is_pending());

        // Clicking the currently selected row or figure replays its action clip.
        state.sync(0, SourceArchetype::WarriorMale, true);
        assert!(state.animation.action_is_pending());
        assert_eq!(
            state.animation.start_pending_action(100),
            Some(SourceArchetype::WarriorMale)
        );
        assert_eq!(state.animation.hero_frame(100).phase, HeroPhase::Action);

        // Switching to a different character queues the new character's action once.
        state.sync(1, SourceArchetype::MageFemale, false);
        assert_eq!(state.selected, 1);
        assert!(state.animation.action_is_pending());
        assert_eq!(
            state.animation.start_pending_action(200),
            Some(SourceArchetype::MageFemale)
        );
        assert_eq!(state.animation.hero_frame(200).phase, HeroPhase::Action);
    }
}
