use crate::screen_ui::guide_link;
use bevy_egui::egui;
use xlqy_testkit::{UiImageMode, UiNodeKind, UiPaintTrace};

use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame, source_label, source_text};
use crate::ui::{SkillPanelView, UiEvent, WindowId};

pub(in crate::screen_ui) const WINDOW: (f32, f32, f32, f32) = (490.0, 18.0, 309.0, 376.0);
/// KmUiLabel/KmUiButton keep KmUiNode's default `m_Color = 0xffff`
/// (blade2/src/KmUiNode.cpp:23); Skill.cpp never recolours them.
const TEXT: egui::Color32 = source_label::rgb565(0xffff);
/// Tab buttons: x 23 + 70 * i, the selected one raised to y 65, the rest
/// at 69 (KmMySkill::Init / ChangePage, Skill.cpp:69-88, 228-236).
pub(super) fn tab_rect(index: usize, page: usize) -> (f32, f32, f32, f32) {
    let y = if index == page { 65.0 } else { 69.0 };
    (WINDOW.0 + 23.0 + 70.0 * index as f32, WINDOW.1 + y, 56.0, 22.0)
}

pub fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    assets: &ScreenAssets,
    window: WindowId,
    data: &SkillPanelView,
    now: f64,
) {
    let mut hovered_skill = None;
    let id = format!("window.{window:?}");
    frame.record(
        &id,
        "ui.screen-tree",
        UiNodeKind::Window,
        WINDOW,
        Vec::new(),
        Some("screen_input_capture"),
    );
    frame
        .interactive_rects
        .push(frame.rect(WINDOW.0, WINDOW.1, WINDOW.2, WINDOW.3));
    let page = data.page.clamp(0, 3) as usize;
    // Opaque dark-slate backing prevents right-side HUD capsules, minimap, and
    // daily tracker from bleeding through the semi-transparent legacy skill frame.
    let bg_rect = frame.rect(WINDOW.0, WINDOW.1, WINDOW.2, WINDOW.3);
    ui.painter().rect_filled(
        bg_rect,
        4.0,
        egui::Color32::from_rgba_unmultiplied(10, 16, 24, 246),
    );
    if let Some(uri) = assets.skills["frames"]
        .as_array()
        .and_then(|values| values.get(page))
        .and_then(|value| value.as_str())
    {
        image(
            ui,
            frame,
            "skills.panel",
            &id,
            uri,
            &format!("skills-window-frame-{page}"),
            WINDOW,
        );
    }
    button(
        ui,
        frame,
        assets.skills["close"].as_str(),
        &format!("{id}.close"),
        &id,
        (779.0, 28.0, 15.0, 15.0),
        UiEvent::CloseWindow(window),
    );
    guide_link::beside_close(ui, frame, &id, xlqy_core::guide_links::GuideTopic::Skills, (779.0, 28.0, 15.0, 15.0));
    // m_FightSkill / m_LiveSkill: 44x12 atCenter labels at window (94, 41)
    // and (236, 41) showing GpSpc->m_FightPoint / m_LivePoint
    // (Skill.cpp:58-64, 220-226; KmUiLabel.cpp:44-46).
    for (semantic, x, value) in [
        ("skills.fight-points", 584.0, data.fight_pts),
        ("skills.life-points", 726.0, data.live_pts),
    ] {
        let value = value.to_string();
        let left = x + (44.0 - source_text::width(&value)) * 0.5;
        text(ui, frame, semantic, &id, (left, 59.0, 44.0, 12.0), &value);
    }
    frame.record(
        "skills.tabs",
        &id,
        UiNodeKind::Container,
        (513.0, 83.0, 266.0, 26.0),
        Vec::new(),
        None,
    );

    for index in 0..4 {
        let label = data.tab_label(index);
        let rect = tab_rect(index, page);
        let response = frame.interact(
            ui,
            &format!("skills.tab.{index}"),
            frame.rect(rect.0, rect.1, rect.2, rect.3),
        );
        centered(
            ui,
            frame,
            &format!("skills.tab.{index}.label"),
            &id,
            rect,
            &label,
        );
        if response.clicked() {
            frame.events.push(UiEvent::SkillPage(index as u8));
        }
        frame.record(
            format!("skills.tab.{index}"),
            &id,
            UiNodeKind::Button,
            rect,
            Vec::new(),
            Some("typed_ui_event"),
        );
    }
    for skill in &data.skills {
        let Some(entry) = assets.skills["layout"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|entry| entry["id"].as_str() == Some(&skill.skill_id))
        else {
            continue;
        };
        let (Some(x), Some(y)) = (entry["x"].as_f64(), entry["y"].as_f64()) else {
            continue;
        };
        let rect = super::level::icon_rect((WINDOW.0, WINDOW.1), (x as f32, y as f32));
        let semantic = format!("skills.icon.{}", skill.skill_id);
        let response = frame.interact(ui, &semantic, frame.rect(rect.0, rect.1, rect.2, rect.3));
        let mut image_observation = None;
        if let Some(uri) = entry["icon"].as_str() {
            let state = texture_state(ui.ctx(), uri);
            egui::Image::from_uri(uri)
                .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
                .tint(if skill.learned {
                    egui::Color32::WHITE
                } else {
                    egui::Color32::from_gray(96)
                })
                .fit_to_exact_size(frame.rect(rect.0, rect.1, rect.2, rect.3).size())
                .paint_at(ui, frame.rect(rect.0, rect.1, rect.2, rect.3));
            image_observation = Some((uri.to_owned(), state));
        }
        // KmSkill::Draw: icon, then the 间隔进度 frame, then the level.
        super::cooling::paint(ui, frame, &id, rect, skill, now);
        super::level::paint(ui, frame, &id, rect, skill);
        if response.clicked() {
            // KmMySkill::OnMouseDown refuses with a ShowMessage notice
            // (Skill.cpp:135-157) before it picks the skill up.
            if let Some(message) = xlqy_core::skill_view::pick_refusal(skill) {
                frame.events.push(UiEvent::ShowNotice(message.into()));
            } else if skill.state == xlqy_core::SkillState::Usable {
                frame
                    .events
                    .push(UiEvent::PickSkill(skill.skill_id.clone()));
            }
        }
        // The source client permits right-click point allocation for every
        // active skill, including a trainer-learned level-zero skill.  The
        // server owns the level, school-total, numen, prerequisite and point
        // gates.  `can_advance` is only a presentation hint because the
        // catalogue projection intentionally does not carry every unlock
        // field; using it as a transport gate silently swallowed valid source
        // upgrades (notably high-tier 0 -> 1 allocations).
        if response.secondary_clicked() && skill.learned && skill.level < skill.max_level {
            frame
                .events
                .push(UiEvent::UpgradeSkill(skill.skill_id.clone()));
        }
        if response.hovered() {
            hovered_skill = Some((rect, skill.clone()));
        }
        frame.record(
            &semantic,
            &id,
            UiNodeKind::Button,
            rect,
            vec![UiPaintTrace::Image {
                asset_id: skill.skill_id.clone(),
                mode: UiImageMode::Exact,
            }],
            Some("typed_ui_event"),
        );
        if let Some((uri, state)) = image_observation {
            frame.observe_image(&semantic, uri, state);
        }
    }
    if let Some((anchor, skill)) = hovered_skill {
        super::hint::skill_tooltip(ui, frame, anchor, &skill);
    }
}

fn image(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    parent: &str,
    uri: &str,
    asset: &str,
    rect: (f32, f32, f32, f32),
) {
    let state = texture_state(ui.ctx(), uri);
    egui::Image::from_uri(uri)
        .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
        .fit_to_exact_size(frame.rect(rect.0, rect.1, rect.2, rect.3).size())
        .paint_at(ui, frame.rect(rect.0, rect.1, rect.2, rect.3));
    frame.record(
        id,
        parent,
        UiNodeKind::Image,
        rect,
        vec![UiPaintTrace::Image {
            asset_id: asset.into(),
            mode: UiImageMode::Exact,
        }],
        None,
    );
    frame.observe_image(id, uri.to_owned(), state);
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
fn button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    uri: Option<&str>,
    id: &str,
    parent: &str,
    rect: (f32, f32, f32, f32),
    event: UiEvent,
) {
    let response = frame.interact(ui, id, frame.rect(rect.0, rect.1, rect.2, rect.3));
    if let Some(uri) = uri {
        egui::Image::from_uri(uri)
            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
            .fit_to_exact_size(frame.rect(rect.0, rect.1, rect.2, rect.3).size())
            .paint_at(ui, frame.rect(rect.0, rect.1, rect.2, rect.3));
    }
    if response.clicked() {
        frame.events.push(event)
    }
    frame.record(
        id,
        parent,
        UiNodeKind::Button,
        rect,
        Vec::new(),
        Some("typed_ui_event"),
    );
}
fn text(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    parent: &str,
    rect: (f32, f32, f32, f32),
    value: &str,
) {
    let size = source_text::paint(
        ui,
        frame.plane,
        frame.rect(rect.0, rect.1, rect.2, rect.3).min,
        &[(value, TEXT)],
    );
    frame.record(
        id,
        parent,
        UiNodeKind::Text,
        rect,
        vec![UiPaintTrace::Text {
            value: value.into(),
            role: "skills.value".into(),
            font_size_centi: 1200,
            color: source_label::hex(TEXT),
        }],
        None,
    );
    frame.observe_text(id, value, 12.0, size);
}
fn centered(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    parent: &str,
    rect: (f32, f32, f32, f32),
    value: &str,
) {
    let x = rect.0 + (rect.2 - source_text::width(value)) * 0.5;
    text(
        ui,
        frame,
        id,
        parent,
        (x, rect.1 + 5.0, rect.2, 12.0),
        value,
    );
}
