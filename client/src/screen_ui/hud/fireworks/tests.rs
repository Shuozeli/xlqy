use super::*;
use crate::screen_ui::activity_hub::snapshot_tests::EguiSoftwareRenderer;
use xlqy_core::fireworks::FireworksEvent;
use xlqy_core::stage_clear::{STAGE_MS, TOWER, WIND_TERRACE};

const STAGE_SECONDS: f64 = STAGE_MS as f64 / 1_000.0;
/// A moment when most rockets of a stage show have burst.
const MID_SHOW: f32 = 1.3;

fn checkpoint() -> StageCleared {
    StageCleared { activity: WIND_TERRACE, stage: 2, stages: 4, finished: false, title: "通过第2个检查点（2/4）".into() }
}

fn summit() -> StageCleared {
    StageCleared { activity: TOWER, stage: 30, stages: 0, finished: true, title: "通天塔登顶！".into() }
}

fn bounds() -> egui::Rect {
    egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(WIDTH, HEIGHT))
}

/// Pixels of one software-rendered frame of `cleared` at `elapsed` seconds,
/// with its trace (`None`: no show).
fn render(renderer: &mut EguiSoftwareRenderer, show: Option<(&StageCleared, f32)>) -> (Vec<u8>, UiRenderTree) {
    let (pixels, trace, _) = renderer.render_frame(Vec::new(), None, |ctx, plane, _, trace| {
        if let Some((cleared, elapsed)) = show {
            paint(ctx, plane, cleared, &scene(cleared, elapsed), trace);
        }
    });
    (pixels, trace)
}

/// Pixels of one frame drawn by `play` at `now` for `player`.
fn render_played(renderer: &mut EguiSoftwareRenderer, player: &mut FireworksPlayer, now: f64) -> Vec<u8> {
    renderer.render_frame(Vec::new(), None, |ctx, plane, _, trace| play(ctx, plane, player, now, trace)).0
}

fn bright_pixels(pixels: &[u8], blank: &[u8]) -> usize {
    pixels
        .chunks_exact(4)
        .zip(blank.chunks_exact(4))
        .filter(|(pixel, under)| pixel != under && brightness(pixel) > 3 * 190)
        .count()
}

fn node<'a>(trace: &'a UiRenderTree, id: &str) -> Option<&'a xlqy_testkit::UiRenderNode> {
    trace.nodes.iter().find(|node| node.id == id)
}

/// The banner's traced rect (source px).
fn banner_rect(trace: &UiRenderTree) -> (f32, f32, f32, f32) {
    let rect = node(trace, BANNER_ID).and_then(|node| node.rect).expect("banner rect");
    let px = |centi: i32| centi as f32 / 100.0;
    (px(rect.x), px(rect.y), px(rect.width), px(rect.height))
}

fn brightness(pixel: &[u8]) -> u32 {
    pixel[..3].iter().map(|channel| u32::from(*channel)).sum()
}

/// A player that started `cleared` at `started` on the HUD clock, with the
/// process-wide stage-clear inbox emptied (callers hold its lock).
fn started_player(cleared: StageCleared, started: f64) -> FireworksPlayer {
    crate::runtime::inbox::stage_clear::drain();
    let mut player = FireworksPlayer::default();
    player.receive([FireworksEvent::Cleared(cleared)], started);
    player
}

#[test]
fn a_mid_show_frame_paints_bright_firework_pixels() {
    // Arrange
    let mut renderer = EguiSoftwareRenderer::new();
    let (blank, _) = render(&mut renderer, None);

    // Act
    let (pixels, _) = render(&mut renderer, Some((&checkpoint(), MID_SHOW)));

    // Assert
    let bright = bright_pixels(&pixels, &blank);
    assert!(bright > 150, "only {bright} bright pixels");
}

#[test]
fn the_screen_is_unchanged_once_the_show_has_ended() {
    // Arrange
    let _serial = crate::runtime::inbox::stage_clear::SERIAL.lock().unwrap_or_else(|poison| poison.into_inner());
    let mut renderer = EguiSoftwareRenderer::new();
    let (blank, _) = render(&mut renderer, None);
    let mut player = started_player(checkpoint(), 10.0);
    let during = render_played(&mut renderer, &mut player, 10.0 + f64::from(MID_SHOW));

    // Act
    let after = render_played(&mut renderer, &mut player, 10.0 + STAGE_SECONDS);

    // Assert
    assert_ne!(during, blank, "the show painted while it played");
    assert!(after == blank, "the show left pixels behind");
}

#[test]
fn nothing_is_painted_before_the_show_starts() {
    // Arrange
    let _serial = crate::runtime::inbox::stage_clear::SERIAL.lock().unwrap_or_else(|poison| poison.into_inner());
    let mut renderer = EguiSoftwareRenderer::new();
    let (blank, _) = render(&mut renderer, None);
    let mut player = started_player(checkpoint(), 10.0);

    // Act
    let before = render_played(&mut renderer, &mut player, 9.5);

    // Assert
    assert!(before == blank);
}

#[test]
fn a_session_reset_in_the_inbox_stops_the_show_on_the_next_frame() {
    // Arrange
    let _serial = crate::runtime::inbox::stage_clear::SERIAL.lock().unwrap_or_else(|poison| poison.into_inner());
    let mut renderer = EguiSoftwareRenderer::new();
    let (blank, _) = render(&mut renderer, None);
    let mut player = started_player(checkpoint(), 10.0);
    crate::runtime::inbox::stage_clear::reset();

    // Act
    let pixels = render_played(&mut renderer, &mut player, 10.0 + f64::from(MID_SHOW));

    // Assert
    assert!(pixels == blank);
    assert_eq!(player.last(), None);
}

#[test]
fn the_same_moment_paints_the_same_pixels() {
    // Arrange
    let mut renderer = EguiSoftwareRenderer::new();
    let (first, _) = render(&mut renderer, Some((&summit(), 2.4)));

    // Act
    let (second, _) = render(&mut renderer, Some((&summit(), 2.4)));

    // Assert
    assert!(first == second);
}

#[test]
fn the_banner_shows_the_server_title_over_the_show() {
    // Arrange
    let mut renderer = EguiSoftwareRenderer::new();

    // Act
    let (_, trace) = render(&mut renderer, Some((&checkpoint(), MID_SHOW)));

    // Assert
    let show = node(&trace, ID).expect("fireworks node");
    assert!(show.interaction.is_none());
    let banner = node(&trace, BANNER_ID).expect("banner node");
    assert_eq!(banner.parent_id.as_deref(), Some(ID));
    assert!(matches!(&banner.paint[..], [UiPaintTrace::Text { value, .. }] if value == "通过第2个检查点（2/4）"));
}

#[test]
fn the_banner_paints_gold_text_on_a_dark_ribbon() {
    // Arrange
    let mut renderer = EguiSoftwareRenderer::new();
    let (blank, _) = render(&mut renderer, None);
    let title = StageCleared { title: "Floor 2 cleared".into(), ..checkpoint() };

    // Act
    let (pixels, trace) = render(&mut renderer, Some((&title, 0.6)));

    // Assert
    let (x, y, w, h) = banner_rect(&trace);
    let inside = |index: usize| {
        let (px, py) = ((index % WIDTH as usize) as f32, (index / WIDTH as usize) as f32);
        px >= x + 8.0 && px < x + w - 8.0 && py >= y + 6.0 && py < y + h - 6.0
    };
    let ribbon: Vec<(&[u8], &[u8])> = pixels
        .chunks_exact(4)
        .zip(blank.chunks_exact(4))
        .enumerate()
        .filter(|(index, _)| inside(*index))
        .map(|(_, pair)| pair)
        .collect();
    let gold = ribbon.iter().filter(|(pixel, _)| pixel[0] > 200 && pixel[1] > 150 && pixel[2] < 140).count();
    let darker = ribbon.iter().filter(|(pixel, under)| brightness(pixel) < brightness(under)).count();
    assert!(gold > 30, "{gold} gold pixels");
    assert!(darker > ribbon.len() / 2, "{darker} of {} pixels darkened", ribbon.len());
}

#[test]
fn the_finale_banner_is_larger_than_a_stage_banner() {
    // Arrange
    let mut renderer = EguiSoftwareRenderer::new();
    let (_, stage) = render(&mut renderer, Some((&checkpoint(), 1.0)));

    // Act
    let (_, finale) = render(&mut renderer, Some((&summit(), 1.0)));

    // Assert
    let height = |trace: &UiRenderTree| banner_rect(trace).3;
    let size = |trace: &UiRenderTree| match &node(trace, BANNER_ID).expect("banner").paint[0] {
        UiPaintTrace::Text { font_size_centi, .. } => *font_size_centi,
        _ => 0,
    };
    assert!(height(&finale) > height(&stage) && size(&finale) > size(&stage));
}

#[test]
fn the_show_paints_on_its_own_layer_under_the_hud_and_windows() {
    // Arrange
    let ctx = egui::Context::default();
    let cleared = checkpoint();
    let frame = scene(&cleared, MID_SHOW);
    let layer = egui::LayerId::new(LAYER_ORDER, egui::Id::new(ID));
    let mut trace = UiRenderTree::default();
    let mut on_layer = 0;

    // Act
    let output = ctx.run_ui(egui::RawInput { screen_rect: Some(bounds()), ..Default::default() }, |ui| {
        paint(ui.ctx(), SourcePlane::from_viewport(bounds()), &cleared, &frame, &mut trace);
        on_layer = ui.ctx().graphics(|graphics| graphics.get(layer).map_or(0, |list| list.all_entries().len()));
    });

    // Assert
    assert!(on_layer > 0 && on_layer == output.shapes.len(), "{on_layer} of {}", output.shapes.len());
    assert!(LAYER_ORDER < egui::Order::Foreground, "under the HUD, windows and dialogs");
    assert!(LAYER_ORDER > crate::screen_ui::fade::ScreenFadeState::LAYER_ORDER, "over the world and its fade");
}

#[test]
fn the_show_never_takes_the_pointer() {
    // Arrange
    let ctx = egui::Context::default();
    let cleared = checkpoint();
    let frame = scene(&cleared, MID_SHOW);
    let spark = egui::pos2(frame.sparks[0].at.0, frame.sparks[0].at.1);
    let mut trace = UiRenderTree::default();
    // A bare pass like the game's (no root `Ui` of a test harness).
    let mut draw = |events: Vec<egui::Event>| {
        ctx.begin_pass(egui::RawInput { screen_rect: Some(bounds()), events, ..Default::default() });
        paint(&ctx, SourcePlane::from_viewport(bounds()), &cleared, &frame, &mut trace);
        let _ = ctx.end_pass();
    };
    draw(vec![egui::Event::PointerMoved(spark)]);

    // Act
    draw(vec![egui::Event::PointerButton {
        pos: spark,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Default::default(),
    }]);

    // Assert: the show's layer is no hit-testable area, so the press goes to
    // whatever lies under it (the world or a HUD control).
    let layer = egui::LayerId::new(LAYER_ORDER, egui::Id::new(ID));
    assert!(ctx.memory(|memory| memory.layer_ids().all(|area| area != layer)));
    assert_ne!(ctx.layer_id_at(spark), Some(layer));
    assert!(!ctx.egui_wants_pointer_input());
}

#[test]
fn a_show_that_ran_while_minimised_is_over_on_restore() {
    // Arrange
    use bevy::prelude::{App, Update};
    use crate::runtime::inbox::stage_clear;
    let _serial = stage_clear::SERIAL.lock().unwrap_or_else(|poison| poison.into_inner());
    stage_clear::drain();
    stage_clear::queue(Some(checkpoint()));
    let mut timeline = crate::clock::RenderTimeline::new(false);
    timeline.now = std::time::Duration::from_secs(100);
    let mut app = App::new();
    app.init_resource::<crate::screen_ui::root::ScreenUiRuntime>()
        .insert_resource(timeline)
        .add_systems(Update, keep_time);

    // Act
    app.update();

    // Assert
    let player = &app.world().resource::<crate::screen_ui::root::ScreenUiRuntime>().fireworks;
    assert!(stage_clear::drain().is_empty());
    assert!(player.show(100.0).is_some());
    assert!(player.show(100.0 + STAGE_SECONDS + 0.1).is_none());
}
