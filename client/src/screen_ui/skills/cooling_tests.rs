//! Skill-window counts, tab geometry and the 间隔进度 upgrade flash.
use bevy_egui::egui;
use xlqy_testkit::{UiPaintTrace, UiRenderTree};

use crate::screen_ui::{assets::ScreenAssets, hud::assets, root::SourcePlane};

fn panel(skill: xlqy_core::SkillView, page: i64) -> crate::ui::SkillPanelView {
    crate::ui::SkillPanelView {
        page,
        prof: "儒家".into(),
        school: 2,
        tabs: ["火系", "电系", "冰系", "生活"].map(str::to_owned).to_vec(),
        fight_pts: 7,
        live_pts: 12,
        tab_points: [4, 0, 15, 3],
        skills: vec![skill],
        learned: Vec::new(),
    }
}

/// A learned skill whose id has a layout cell in the shipped manifest.
fn laid_out_skill(level: i64) -> xlqy_core::SkillView {
    let assets = ScreenAssets::default();
    let id = assets.skills["layout"][0]["id"].as_str().unwrap().to_owned();
    xlqy_core::SkillView {
        skill_id: id,
        ..super::level_tests::skill(level, true, true)
    }
}

fn render(context: &egui::Context, data: &crate::ui::SkillPanelView, now: f64) -> UiRenderTree {
    let plane = SourcePlane::from_viewport(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(800.0, 600.0),
    ));
    let assets = ScreenAssets::default();
    let mut trace = UiRenderTree::default();
    let (mut rects, mut events) = (Vec::new(), Vec::new());
    let _ = context.run_ui(Default::default(), |ui| {
        super::draw(ui.ctx(), plane, &assets, data, now, &mut rects, &mut events, &mut trace);
    });
    trace
}

fn node<'a>(trace: &'a UiRenderTree, id: &str) -> Option<&'a xlqy_testkit::UiRenderNode> {
    trace.nodes.iter().find(|node| node.id == id)
}

/// LogicalRect stores centi-pixels.
fn px(value: i32) -> f32 {
    value as f32 / 100.0
}

fn text_of(trace: &UiRenderTree, id: &str) -> Option<(String, f32, f32, String)> {
    let node = node(trace, id)?;
    node.paint.iter().find_map(|paint| match paint {
        UiPaintTrace::Text { value, color, .. } => {
            Some((value.clone(), px(node.rect?.x), px(node.rect?.y), color.clone()))
        }
        _ => None,
    })
}

fn overlay(trace: &UiRenderTree, skill_id: &str) -> Option<String> {
    node(trace, &format!("skills.cooldown.{skill_id}"))?
        .paint
        .iter()
        .find_map(|paint| match paint {
            UiPaintTrace::Image { asset_id, .. } => Some(asset_id.clone()),
            _ => None,
        })
}

#[test]
fn tabs_show_the_points_invested_in_each_school() {
    // Arrange
    let context = egui::Context::default();
    let data = panel(laid_out_skill(1), 2);

    // Act
    let trace = render(&context, &data, 0.0);

    // Assert: `名称(点数)` captions, white, centred in each 56x22 button.
    let captions: Vec<_> = (0..4)
        .map(|index| text_of(&trace, &format!("skills.tab.{index}.label")).unwrap())
        .collect();
    assert_eq!(
        captions.iter().map(|caption| caption.0.as_str()).collect::<Vec<_>>(),
        ["火系(4)", "电系(0)", "冰系(15)", "生活(3)"]
    );
    assert!(captions.iter().all(|caption| caption.3 == "#ffffff"));
    // "冰系(15)" is 12+12+6+6+6+6 = 48 px wide in the 56 px button at x 653.
    assert_eq!(captions[2].1, 653.0 + 4.0);
}

#[test]
fn the_selected_tab_is_raised_four_pixels() {
    // Arrange
    let context = egui::Context::default();
    let data = panel(laid_out_skill(1), 2);

    // Act
    let trace = render(&context, &data, 0.0);

    // Assert: ChangePage puts the current tab at window y 65, others at 69.
    let tops: Vec<_> = (0..4)
        .map(|index| px(node(&trace, &format!("skills.tab.{index}")).unwrap().rect.unwrap().y))
        .collect();
    assert_eq!(tops, [87.0, 87.0, 83.0, 87.0]);
}

#[test]
fn free_point_counts_are_centred_in_their_labels() {
    // Arrange
    let context = egui::Context::default();
    let data = panel(laid_out_skill(1), 0);

    // Act
    let trace = render(&context, &data, 0.0);

    // Assert: atCenter in 44 px: (44 - 6) / 2 and (44 - 12) / 2.
    let fight = text_of(&trace, "skills.fight-points").unwrap();
    let life = text_of(&trace, "skills.life-points").unwrap();
    assert_eq!((fight.0.as_str(), fight.1, fight.2), ("7", 584.0 + 19.0, 59.0));
    assert_eq!((life.0.as_str(), life.1), ("12", 726.0 + 16.0));
}

#[test]
fn the_first_open_flashes_every_ready_learned_skill_once() {
    // Arrange: login delivered the skill; the window has never drawn it.
    let context = egui::Context::default();
    let data = panel(laid_out_skill(1), 0);
    let skill_id = data.skills[0].skill_id.clone();

    // Act
    let first = render(&context, &data, 0.0);
    let done = render(&context, &data, 1.2);

    // Assert: KmSkill keeps m_CoolTime = 31 until its first Draw.
    assert_eq!(overlay(&first, &skill_id), Some(assets::cooldown_uri(31)));
    assert_eq!(overlay(&done, &skill_id), None);
}

#[test]
fn adding_a_point_plays_the_ready_flash_on_the_icon() {
    // Arrange: the window has drawn the skill at level 1 and its first-open
    // flash has finished.
    let context = egui::Context::default();
    let before = laid_out_skill(1);
    let skill_id = before.skill_id.clone();
    let data = panel(before, 0);
    render(&context, &data, 0.0);
    let settled = render(&context, &data, 2.0);

    // Act: NM_EQUIP_SKILL brings level 2.
    let upgraded = panel(laid_out_skill(2), 0);
    let start = render(&context, &upgraded, 2.1);
    let later = render(&context, &upgraded, 2.5);
    let done = render(&context, &upgraded, 3.2);

    // Assert: frames 31.. of 间隔进度.Img at 25 fps, then nothing.
    assert_eq!(overlay(&settled, &skill_id), None);
    assert_eq!(overlay(&start, &skill_id), Some(assets::cooldown_uri(31)));
    assert_eq!(overlay(&later, &skill_id), Some(assets::cooldown_uri(41)));
    assert_eq!(overlay(&done, &skill_id), None);
}

#[test]
fn english_tab_captions_fit_the_56_pixel_buttons() {
    // Arrange: three-digit point totals in every school of every profession.
    let captions = xlqy_core::i18n::with_ui_locale(xlqy_core::i18n::Locale::En, || {
        [0, 1, 2]
            .into_iter()
            .flat_map(|school| {
                let mut data = panel(laid_out_skill(1), 0);
                data.school = school;
                data.tab_points = [100; 4];
                (0..4).map(move |index| data.tab_label(index))
            })
            .collect::<Vec<_>>()
    });

    // Act
    let widest = captions
        .iter()
        .map(|caption| crate::screen_ui::source_text::width(caption))
        .fold(0.0, f32::max);

    // Assert: translated, and none wider than the KmUiButton.
    assert!(captions.iter().all(|caption| caption.is_ascii()), "{captions:?}");
    assert!(widest <= 56.0, "{captions:?}");
}

#[test]
fn clicking_an_unlearned_skill_raises_the_original_notice() {
    // Arrange
    let mut skill = laid_out_skill(1);
    skill.learned = false;

    // Act
    let refusal = xlqy_core::skill_view::pick_refusal(&skill);

    // Assert: Skill.cpp:137.
    assert_eq!(
        refusal,
        Some("此技能没有学会，战斗技能找职业传功长老学习，生活技能找生活技能指导员学习。")
    );
}

#[test]
fn a_cooling_skill_shows_the_sweep_over_its_icon() {
    // Arrange: 5 s left of a 10 s 施法间隔.
    let context = egui::Context::default();
    let mut skill = laid_out_skill(1);
    skill.cooldown = 5;
    skill.current_level = Some(xlqy_core::SkillLevel {
        cooldown: 10,
        ..Default::default()
    });

    // Act
    let frame = super::cooling::frame_for(&context, &skill, 0.0);

    // Assert: 31 - 31 / (10 * 25) * 125 = 15.5 -> frame 15.
    assert_eq!(frame, Some(15));
}

#[test]
fn an_unlearned_skill_never_draws_the_strip() {
    // Arrange
    let context = egui::Context::default();
    let mut skill = laid_out_skill(1);
    skill.learned = false;
    skill.cooldown = 5;

    // Act
    let frame = super::cooling::frame_for(&context, &skill, 0.0);

    // Assert
    assert_eq!(frame, None);
}
