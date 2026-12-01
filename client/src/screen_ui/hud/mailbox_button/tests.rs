use super::*;
use crate::screen_ui::activity_hub::snapshot_tests::EguiSoftwareRenderer;
use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};
use xlqy_testkit::UiRenderTree;

type Rect = (f32, f32, f32, f32);

const SMALL_MINIMAP: Rect = (640.0, 17.0, 160.0, 120.0);
const LARGE_MINIMAP: Rect = (480.0, 17.0, 320.0, 240.0);
/// Top-left skill-effect strip: up to 12 icons at (10 + i*32, 20).
const STATUS_STRIP: Rect = (10.0, 20.0, 12.0 * 32.0, 30.0);
/// Top HUD target panel (`Menu.cpp` `DrawSelNpc`).
const TARGET_PANEL: Rect = (345.0, 20.0, 114.0, 17.0);
const TRACKER_LEFT: f32 = 630.0;

const WAITING: MailboxHud = MailboxHud { attention: true, badge: 3, open: false };
const QUIET: MailboxHud = MailboxHud { attention: false, badge: 0, open: false };

fn overlaps(a: Rect, b: Rect) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

fn draw_button(ctx: &egui::Context, hud: &MailboxHud, now: f64, events: &mut Vec<UiEvent>, trace: &mut UiRenderTree) {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let mut interactive = Vec::new();
    egui::Area::new("mailbox-button-test".into())
        .fixed_pos(egui::Pos2::ZERO)
        .show(ctx, |ui| {
            ui.set_min_size(egui::vec2(800.0, 600.0));
            let mut frame = ScreenFrame::new(SourcePlane::from_viewport(bounds), &mut interactive, events, trace);
            draw(ui, &mut frame, activity_shortcuts::anchor_left(Some(160.0)), hud, now);
        });
}

fn render(ctx: &egui::Context, hud: &MailboxHud, input: Vec<egui::Event>) -> (UiRenderTree, Vec<UiEvent>) {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let mut trace = UiRenderTree::default();
    let mut events = Vec::new();
    let _ = ctx.run_ui(
        egui::RawInput { screen_rect: Some(bounds), events: input, ..Default::default() },
        |_| draw_button(ctx, hud, 0.0, &mut events, &mut trace),
    );
    (trace, events)
}

fn node<'a>(trace: &'a UiRenderTree, id: &str) -> Option<&'a xlqy_testkit::UiRenderNode> {
    trace.nodes.iter().find(|node| node.id == id)
}

/// One software-rasterized frame at `now`, after the icon textures settled
/// (two consecutive frames at `now` paint the same pixels).
fn settled_pixels(renderer: &mut EguiSoftwareRenderer, hud: &MailboxHud, now: f64) -> Vec<u8> {
    let paint = |renderer: &mut EguiSoftwareRenderer| {
        renderer.render_frame(Vec::new(), None, |ctx, _, events, trace| draw_button(ctx, hud, now, events, trace)).0
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let mut last = paint(renderer);
    loop {
        let next = paint(renderer);
        if next == last {
            return next;
        }
        assert!(std::time::Instant::now() < deadline, "the mailbox icon never settled");
        std::thread::sleep(std::time::Duration::from_millis(5));
        last = next;
    }
}

#[test]
fn the_button_sits_under_the_shortcut_column_flush_with_its_left_edge() {
    // Arrange
    let left = activity_shortcuts::anchor_left(Some(SMALL_MINIMAP.2));

    // Act
    let rect = button_rect(left);

    // Assert
    assert_eq!(rect, (570.0, 141.0, WIDTH, HEIGHT));
}

#[test]
fn every_minimap_layout_keeps_the_button_clear_of_the_other_hud_controls() {
    for width in [Some(SMALL_MINIMAP.2), Some(LARGE_MINIMAP.2), None] {
        // Arrange
        let left = activity_shortcuts::anchor_left(width);
        let column: Vec<Rect> = (0..ActivityShortcut::ALL.len())
            .map(|index| activity_shortcuts::button_rect(index, left))
            .collect();
        let team_list = (super::super::team_list::X, 18.0, 135.0, 37.0 * 5.0);
        let minimap = width.map(|width| if width == SMALL_MINIMAP.2 { SMALL_MINIMAP } else { LARGE_MINIMAP });

        // Act
        let rect = button_rect(left);

        // Assert
        assert!(rect.0 >= 0.0 && rect.0 + rect.2 < TRACKER_LEFT, "{width:?} {rect:?}");
        assert!(rect.1 >= 18.0 && rect.1 + rect.3 <= super::super::BOTTOM_Y, "{width:?}");
        assert!(column.iter().all(|shortcut| !overlaps(rect, *shortcut)), "{width:?}");
        assert!(minimap.is_none_or(|minimap| !overlaps(rect, minimap)), "{width:?}");
        assert!(!overlaps(rect, team_list), "{width:?}");
        assert!(!overlaps(rect, STATUS_STRIP) && !overlaps(rect, TARGET_PANEL), "{width:?}");
    }
}

#[test]
fn the_glow_is_off_at_every_moment_without_waiting_mail() {
    // Arrange
    let moments = [0.0, 0.3, 0.6, 0.9, 123.45];

    // Act
    let levels: Vec<f32> = moments.iter().map(|now| blink_level(false, *now)).collect();

    // Assert
    assert!(levels.iter().all(|level| *level == 0.0));
}

#[test]
fn the_glow_pulses_once_per_blink_period_while_mail_waits() {
    // Arrange
    let moments = [0.0, BLINK_PERIOD / 4.0, BLINK_PERIOD / 2.0, BLINK_PERIOD, 10.0 * BLINK_PERIOD + BLINK_PERIOD / 2.0];

    // Act
    let levels: Vec<f32> = moments.iter().map(|now| blink_level(true, *now)).collect();

    // Assert
    let rounded: Vec<f32> = levels.iter().map(|level| (level * 100.0).round() / 100.0).collect();
    assert_eq!(rounded, [0.0, 0.5, 1.0, 0.0, 1.0]);
}

#[test]
fn the_full_icon_and_badge_show_while_mail_waits() {
    // Arrange
    let ctx = egui::Context::default();

    // Act
    let (trace, _) = render(&ctx, &WAITING, Vec::new());

    // Assert
    let button = node(&trace, ID).expect("mailbox button");
    assert!(matches!(&button.paint[0], UiPaintTrace::Image { asset_id, .. } if asset_id == "mailbox-full"));
    assert_eq!(button.interaction.as_deref(), Some("typed_ui_event"));
    let badge = node(&trace, "hud.mailbox.badge").expect("badge");
    assert!(matches!(&badge.paint[0], UiPaintTrace::Text { value, .. } if value == "3"));
}

#[test]
fn the_empty_icon_shows_without_a_badge_when_nothing_waits() {
    // Arrange
    let ctx = egui::Context::default();

    // Act
    let (trace, _) = render(&ctx, &QUIET, Vec::new());

    // Assert
    let button = node(&trace, ID).expect("mailbox button");
    assert!(matches!(&button.paint[0], UiPaintTrace::Image { asset_id, .. } if asset_id == "mailbox-empty"));
    assert!(matches!(&button.paint[1], UiPaintTrace::Text { value, .. } if value == "邮箱"));
    assert!(node(&trace, "hud.mailbox.badge").is_none());
}

#[test]
fn clicking_the_button_toggles_the_mailbox_window() {
    // Arrange
    let ctx = egui::Context::default();
    let (x, y, w, h) = button_rect(activity_shortcuts::anchor_left(Some(160.0)));
    let pos = egui::pos2(x + w / 2.0, y + h / 2.0);
    render(&ctx, &WAITING, Vec::new());
    render(&ctx, &WAITING, vec![egui::Event::PointerMoved(pos)]);

    // Act
    let mut events = Vec::new();
    for pressed in [true, false] {
        let input = vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        }];
        events.extend(render(&ctx, &WAITING, input).1);
    }

    // Assert
    assert!(matches!(events.as_slice(), [UiEvent::ToggleWindow(WindowId::Mailbox)]));
}

#[test]
fn the_icon_art_matches_the_drawn_pixel_size() {
    // Arrange
    let sizes = [26.0, 52.0];

    // Act
    let picked: Vec<(&str, &str)> = sizes
        .iter()
        .flat_map(|pixels| [icon(true, *pixels), icon(false, *pixels)])
        .map(|(asset, uri, _)| (asset, uri))
        .collect();

    // Assert
    assert_eq!(
        picked,
        [
            ("mailbox-full", "bytes://xlqy/hud/mailbox-full-32.png"),
            ("mailbox-empty", "bytes://xlqy/hud/mailbox-empty-32.png"),
            ("mailbox-full", "bytes://xlqy/hud/mailbox-full-64.png"),
            ("mailbox-empty", "bytes://xlqy/hud/mailbox-empty-64.png"),
        ]
    );
}

#[test]
fn the_embedded_icons_decode_at_their_named_sizes() {
    // Arrange
    let ctx = egui::Context::default();
    egui_extras::install_image_loaders(&ctx);
    let icons = [icon(true, 26.0), icon(false, 26.0), icon(true, 52.0), icon(false, 52.0)];

    // Act
    let sizes: Vec<[usize; 2]> = icons
        .iter()
        .map(|(_, uri, bytes)| {
            ctx.include_bytes(*uri, *bytes);
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
            loop {
                match ctx.try_load_image(uri, egui::load::SizeHint::default()) {
                    Ok(egui::load::ImagePoll::Ready { image }) => break image.size,
                    Ok(egui::load::ImagePoll::Pending { .. }) => {
                        assert!(std::time::Instant::now() < deadline, "{uri} never decoded");
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                    Err(error) => panic!("{uri}: {error}"),
                }
            }
        })
        .collect();

    // Assert
    assert_eq!(sizes, [[32, 32], [32, 32], [64, 64], [64, 64]]);
}

#[test]
fn the_waiting_button_repaints_as_it_blinks() {
    // Arrange
    let mut renderer = EguiSoftwareRenderer::new();
    egui_extras::install_image_loaders(&renderer.ctx);
    let dim = settled_pixels(&mut renderer, &WAITING, 0.0);

    // Act
    let bright = settled_pixels(&mut renderer, &WAITING, BLINK_PERIOD / 2.0);

    // Assert
    assert_ne!(dim, bright, "the glow must change the painted pixels");
}

#[test]
fn the_quiet_button_paints_the_same_pixels_at_any_moment() {
    // Arrange
    let mut renderer = EguiSoftwareRenderer::new();
    egui_extras::install_image_loaders(&renderer.ctx);
    let early = settled_pixels(&mut renderer, &QUIET, 0.0);

    // Act
    let later = settled_pixels(&mut renderer, &QUIET, BLINK_PERIOD / 2.0);

    // Assert
    assert_eq!(early, later);
}
