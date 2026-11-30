//! Structural render tests of the 玩法介绍 tab: the real egui draw of the
//! Activity Hub, read back through its `UiRenderTree`.

use std::collections::BTreeMap;

use xlqy_core::activity_hub::{guide_entries, ActivityHubEvent, ActivityTab, GuideEntry};
use xlqy_core::{reduce, UiEvent, UiModel};
use xlqy_testkit::{UiPaintTrace, UiRenderTree};

use super::snapshot_tests::{
    click_node, demo_fixture, draw_full_demo_scene, rect_of, EguiSoftwareRenderer,
};

fn open_guide() -> (UiModel, xlqy_core::world::WorldSnapshot) {
    let (mut model, world) = demo_fixture();
    reduce(
        &mut model,
        UiEvent::ActivityHub(ActivityHubEvent::SelectTab(ActivityTab::Guide)),
    );
    (model, world)
}

fn render(
    renderer: &mut EguiSoftwareRenderer,
    model: &UiModel,
    world: &xlqy_core::world::WorldSnapshot,
) -> UiRenderTree {
    let mut trace = UiRenderTree::default();
    for _ in 0..2 {
        let (_, frame_trace, _) = renderer.render_frame(Vec::new(), None, |ctx, plane, ev, tr| {
            draw_full_demo_scene(ctx, plane, model, world, 1.25, ev, tr);
        });
        trace = frame_trace;
    }
    trace
}

fn node_texts(trace: &UiRenderTree, id: &str) -> Option<Vec<String>> {
    let node = trace.nodes.iter().find(|node| node.id == id)?;
    Some(
        node.paint
            .iter()
            .filter_map(|paint| match paint {
                UiPaintTrace::Text { value, .. } => Some(value.clone()),
                _ => None,
            })
            .collect(),
    )
}

fn texts(trace: &UiRenderTree, id: &str) -> Vec<String> {
    node_texts(trace, id).unwrap_or_else(|| panic!("node {id} not found"))
}

fn inside(inner: (f32, f32, f32, f32), outer: (f32, f32, f32, f32)) -> bool {
    inner.0 >= outer.0 - 0.01
        && inner.1 >= outer.1 - 0.01
        && inner.0 + inner.2 <= outer.0 + outer.2 + 0.01
        && inner.1 + inner.3 <= outer.1 + outer.3 + 0.01
}

fn overlaps(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

/// `(current, total)` from the pager counter; a single-page guide has none.
fn pager(trace: &UiRenderTree) -> (usize, usize) {
    let Some(values) = node_texts(trace, "activity-hub.guide.pager") else {
        return (1, 1);
    };
    let (current, total) = values[0].split_once('/').expect("n/m counter");
    (current.parse().unwrap(), total.parse().unwrap())
}

/// Every heading and line of `entry` paired with how often it must be drawn
/// at least (headings may repeat on continued pages, lines exactly once).
fn expected_lines(entry: &GuideEntry) -> BTreeMap<String, usize> {
    let mut lines = BTreeMap::new();
    for section in &entry.sections {
        for line in &section.lines {
            *lines.entry((*line).to_owned()).or_insert(0) += 1;
        }
    }
    lines
}

#[test]
fn guide_tab_opens_on_the_beginner_guide_and_lists_every_entry() {
    // Arrange
    let mut renderer = EguiSoftwareRenderer::new();
    let (model, world) = open_guide();
    let window = super::WINDOW;

    // Act
    let trace = render(&mut renderer, &model, &world);

    // Assert
    assert_eq!(texts(&trace, "activity-hub.tab.guide"), ["玩法介绍"]);
    assert_eq!(texts(&trace, "activity-hub.guide.page"), ["新手入门"]);
    assert_eq!(texts(&trace, "activity-hub.guide.section.0")[0], "开局");
    let page = rect_of(&trace, "activity-hub.guide.page").expect("page rect");
    for entry in guide_entries() {
        let id = format!("activity-hub.guide.entry.{}", entry.id);
        assert_eq!(texts(&trace, &id), [entry.title], "{id}");
        let rect = rect_of(&trace, &id).expect("entry rect");
        assert!(inside(rect, window), "{id} {rect:?} outside {window:?}");
        assert!(!overlaps(rect, page), "{id} {rect:?} overlaps page {page:?}");
    }
}

#[test]
fn every_guide_page_fits_the_card_and_every_line_is_drawn_once() {
    // Arrange
    let mut renderer = EguiSoftwareRenderer::new();
    let (mut model, world) = open_guide();
    let window = super::WINDOW;

    // Act
    let mut drawn: Vec<(GuideEntry, Vec<UiRenderTree>)> = Vec::new();
    for (index, entry) in guide_entries().into_iter().enumerate() {
        model.activity_hub.guide_entry = u8::try_from(index).unwrap();
        let mut pages = Vec::new();
        for page in 0..16_u8 {
            model.activity_hub.guide_page = page;
            let trace = render(&mut renderer, &model, &world);
            let (current, total) = pager(&trace);
            pages.push(trace);
            if current == total {
                break;
            }
        }
        drawn.push((entry, pages));
    }

    // Assert
    for (entry, pages) in &drawn {
        let mut seen: BTreeMap<String, usize> = BTreeMap::new();
        for (page_index, trace) in pages.iter().enumerate() {
            assert_eq!(pager(trace).0, page_index + 1, "{} page counter", entry.id);
            let page = rect_of(trace, "activity-hub.guide.page").expect("page rect");
            assert!(inside(page, window), "{}: page {page:?} outside {window:?}", entry.id);
            for id in ["activity-hub.guide.pager", "activity-hub.guide.page-prev", "activity-hub.guide.page-next"] {
                if let Some(rect) = rect_of(trace, id) {
                    assert!(inside(rect, page), "{}: {id} {rect:?} outside page", entry.id);
                }
            }
            for (index, section) in entry.sections.iter().enumerate() {
                let id = format!("activity-hub.guide.section.{index}");
                let Some(values) = node_texts(trace, &id) else {
                    continue;
                };
                let rect = rect_of(trace, &id).expect("section rect");
                assert!(
                    inside(rect, page),
                    "{} page {page_index} section {index} {rect:?} overflows page {page:?}",
                    entry.id
                );
                if let Some(pager) = rect_of(trace, "activity-hub.guide.pager") {
                    assert!(!overlaps(rect, pager), "{} section {index} overlaps the pager", entry.id);
                }
                assert_eq!(values[0], section.heading, "{} section {index} heading", entry.id);
                for value in &values[1..] {
                    *seen.entry(value.clone()).or_insert(0) += 1;
                }
            }
        }
        assert_eq!(seen, expected_lines(entry), "{}: lines drawn across pages", entry.id);
    }
    let multi_page = drawn.iter().filter(|(_, pages)| pages.len() > 1).count();
    assert!(multi_page > 0, "the long guides must be paginated");
}

#[test]
fn next_page_button_turns_the_page_without_a_server_request() {
    // Arrange
    let mut renderer = EguiSoftwareRenderer::new();
    let (mut model, world) = open_guide();
    let daily = guide_entries().iter().position(|entry| entry.id == "daily").unwrap();
    model.activity_hub.guide_entry = u8::try_from(daily).unwrap();
    let first = render(&mut renderer, &model, &world);
    let (_, total) = pager(&first);

    // Act
    let (_, events) = click_node(&mut renderer, &model, &world, "activity-hub.guide.page-next");

    // Assert
    assert!(total > 1, "日常活动 spans more than one page");
    assert!(events.iter().any(|event| matches!(
        event,
        UiEvent::ActivityHub(ActivityHubEvent::SelectGuidePage(1))
    )));
    let mut actions = Vec::new();
    for event in events {
        actions.extend(reduce(&mut model, event));
    }
    assert!(actions.is_empty(), "{actions:?}");
    let second = render(&mut renderer, &model, &world);
    assert_eq!(pager(&second), (2, total));
    assert_eq!(texts(&second, "activity-hub.guide.page"), ["日常活动"]);
}

#[test]
fn clicking_the_chest_entry_selects_it_without_a_server_request() {
    // Arrange
    let mut renderer = EguiSoftwareRenderer::new();
    let (mut model, world) = open_guide();
    let chest = guide_entries().iter().position(|entry| entry.id == "treasure").unwrap();

    // Act
    let (_, events) = click_node(&mut renderer, &model, &world, "activity-hub.guide.entry.treasure");

    // Assert
    assert!(events.iter().any(|event| matches!(
        event,
        UiEvent::ActivityHub(ActivityHubEvent::SelectGuideEntry(index)) if usize::from(*index) == chest
    )));
    let mut actions = Vec::new();
    for event in events {
        actions.extend(reduce(&mut model, event));
    }
    assert!(actions.is_empty(), "{actions:?}");
    let trace = render(&mut renderer, &model, &world);
    assert_eq!(texts(&trace, "activity-hub.guide.page"), ["宝箱与钥匙"]);
    assert_eq!(texts(&trace, "activity-hub.guide.section.0")[0], "宝箱在哪");
}
