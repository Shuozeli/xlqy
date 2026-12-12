use super::*;
use crate::screen_ui::{frame::ScreenFrame, root::SourcePlane};
use xlqy_core::UiEvent;
use xlqy_testkit::UiRenderTree;

type Rect = (f32, f32, f32, f32);

const SMALL_MINIMAP: Rect = (640.0, 17.0, 160.0, 120.0);
const LARGE_MINIMAP: Rect = (480.0, 17.0, 320.0, 240.0);
/// Top-left skill-effect strip: up to 12 icons at (10 + i*32, 20).
const STATUS_STRIP: Rect = (10.0, 20.0, 12.0 * 32.0, 30.0);

fn overlaps(a: Rect, b: Rect) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

fn column(minimap_width: Option<f32>) -> Vec<Rect> {
    let left = anchor_left(minimap_width);
    (0..ActivityShortcut::ALL.len())
        .map(|index| button_rect(index, left))
        .collect()
}

fn render(ctx: &egui::Context, left: f32, input: Vec<egui::Event>) -> (UiRenderTree, Vec<UiEvent>) {
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let mut trace = UiRenderTree::default();
    let mut events = Vec::new();
    let mut interactive = Vec::new();
    let _ = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            events: input,
            ..Default::default()
        },
        |_| {
            egui::Area::new("activity-shortcuts-test".into())
                .fixed_pos(egui::Pos2::ZERO)
                .show(ctx, |ui| {
                    ui.set_min_size(egui::vec2(800.0, 600.0));
                    let mut frame = ScreenFrame::new(
                        SourcePlane::from_viewport(bounds),
                        &mut interactive,
                        &mut events,
                        &mut trace,
                    );
                    draw(ui, &mut frame, left, &Default::default(), 1.25);
                });
        },
    );
    (trace, events)
}

fn click(id: &str) -> Vec<UiEvent> {
    let ctx = egui::Context::default();
    let left = anchor_left(Some(160.0));
    let (trace, _) = render(&ctx, left, Vec::new());
    let node = trace.nodes.iter().find(|node| node.id == id).expect(id);
    let r = node.rect.as_ref().unwrap();
    let pos = egui::pos2(
        (r.x as f32 + r.width as f32 / 2.0) / 100.0,
        (r.y as f32 + r.height as f32 / 2.0) / 100.0,
    );
    render(&ctx, left, vec![egui::Event::PointerMoved(pos)]);
    let mut events = Vec::new();
    for pressed in [true, false] {
        let input = vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        }];
        events.extend(render(&ctx, left, input).1);
    }
    events
}

#[test]
fn the_column_hugs_the_small_minimap_without_covering_it() {
    // Arrange
    let width = Some(SMALL_MINIMAP.2);

    // Act
    let rects = column(width);

    // Assert
    let last = rects.last().unwrap();
    assert_eq!(rects.len(), 6);
    assert!(rects.iter().all(|rect| !overlaps(*rect, SMALL_MINIMAP)));
    assert!(rects.iter().all(|rect| rect.0 + rect.2 <= SMALL_MINIMAP.0));
    assert!(last.1 + last.3 <= SMALL_MINIMAP.1 + SMALL_MINIMAP.3);
}

#[test]
fn the_column_follows_the_large_minimap_edge() {
    // Arrange
    let width = Some(LARGE_MINIMAP.2);

    // Act
    let rects = column(width);

    // Assert
    assert!(rects.iter().all(|rect| !overlaps(*rect, LARGE_MINIMAP)));
    assert_eq!(rects[0].0 + rects[0].2 + GAP, LARGE_MINIMAP.0);
}

#[test]
fn every_layout_stays_inside_the_hud_and_clear_of_other_controls() {
    for width in [Some(160.0), Some(320.0), None] {
        // Arrange
        let team_list = (super::super::team_list::X, 18.0, 135.0, 37.0 * 5.0);

        // Act
        let rects = column(width);

        // Assert
        for (index, rect) in rects.iter().enumerate() {
            assert!(
                rect.0 >= 0.0 && rect.0 + rect.2 <= 800.0,
                "{width:?} {index}"
            );
            // Below the 800x18 top panel, above the bottom status panel.
            assert!(rect.1 >= 18.0, "{width:?} {index}");
            assert!(
                rect.1 + rect.3 <= super::super::BOTTOM_Y,
                "{width:?} {index}"
            );
            assert!(!overlaps(*rect, STATUS_STRIP), "{width:?} {index}");
            if width.is_none() {
                assert!(!overlaps(*rect, team_list), "{width:?} {index}");
            }
            for other in &rects[index + 1..] {
                assert!(!overlaps(*rect, *other), "{width:?} {index}");
            }
        }
    }
}

#[test]
fn a_loading_minimap_uses_its_selected_size() {
    // Arrange
    let cases = [
        (true, Some(120.0), 0),
        (true, Some(240.0), 1),
        (true, None, 0),
        (true, None, 2),
        (false, Some(120.0), 0),
    ];

    // Act
    let widths: Vec<_> = cases
        .iter()
        .map(|(visible, height, state)| minimap_width(*visible, *height, *state))
        .collect();

    // Assert
    assert_eq!(
        widths,
        [Some(160.0), Some(320.0), Some(160.0), Some(320.0), None]
    );
}

#[test]
fn the_trace_lists_six_labelled_buttons() {
    // Arrange
    let ctx = egui::Context::default();

    // Act
    let (trace, events) = render(&ctx, anchor_left(Some(160.0)), Vec::new());

    // Assert
    assert!(events.is_empty());
    let labels: Vec<_> = trace
        .nodes
        .iter()
        .filter(|node| node.parent_id.as_deref() == Some(PARENT))
        .map(|node| {
            let label = node.paint.iter().find_map(|paint| match paint {
                UiPaintTrace::Text { value, .. } => Some(value.clone()),
                _ => None,
            });
            (node.id.clone(), label.unwrap_or_default())
        })
        .collect();
    assert_eq!(
        labels,
        [
            (
                "hud.activity-shortcuts.activity".to_owned(),
                "活动".to_owned()
            ),
            ("hud.activity-shortcuts.daily".to_owned(), "每日".to_owned()),
            (
                "hud.activity-shortcuts.welfare".to_owned(),
                "福利".to_owned()
            ),
            (
                "hud.activity-shortcuts.weekly".to_owned(),
                "周常".to_owned()
            ),
            (
                "hud.activity-shortcuts.dungeon".to_owned(),
                "副本".to_owned()
            ),
            (
                "hud.activity-shortcuts.calendar".to_owned(),
                "日历".to_owned()
            ),
        ]
    );
}

#[test]
fn clicking_welfare_emits_the_welfare_shortcut() {
    // Arrange
    let id = "hud.activity-shortcuts.welfare";

    // Act
    let events = click(id);

    // Assert
    assert!(matches!(
        events.as_slice(),
        [UiEvent::ActivityShortcut(ActivityShortcut::Welfare)]
    ));
}

#[test]
fn activity_daily_and_calendar_open_the_daily_panel() {
    // Arrange
    use xlqy_core::daily_panel::{DailyEvent, DailyTab};
    let ids = ["activity", "daily", "calendar"];

    // Act
    let tabs = ids.map(|id| match click(&format!("hud.activity-shortcuts.{id}")).as_slice() {
        [UiEvent::DailyPanel(DailyEvent::Open(tab))] => Some(*tab),
        _ => None,
    });

    // Assert
    assert_eq!(tabs, [Some(DailyTab::Today), Some(DailyTab::Today), Some(DailyTab::Calendar)]);
}

#[test]
fn english_labels_fit_their_buttons() {
    // Arrange
    use xlqy_core::i18n::{with_ui_locale, Locale};

    // Act
    let labels: Vec<_> = with_ui_locale(Locale::En, || {
        ActivityShortcut::ALL
            .iter()
            .map(|shortcut| shortcut.label().to_owned())
            .collect()
    });

    // Assert
    assert_eq!(
        labels,
        ["Events", "Daily", "Rewards", "Weekly", "Dungeon", "Calendar"]
    );
    for label in &labels {
        let width = crate::screen_ui::source_text::width(label);
        assert!(width + 4.0 <= WIDTH, "{label:?} is {width} wide");
    }
}
