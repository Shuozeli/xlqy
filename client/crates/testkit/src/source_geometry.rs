//! Source-game geometry channels for fixed-layout UI verification.
//!
//! The original XLQY client did not use one rectangle for every concern. A
//! node anchor, its native sprite paint bounds, its mouse hit box, and the
//! canvas clip were independent. This harness keeps those channels separate so
//! a renderer cannot appear correct merely because its layout rectangle is.

use serde::{Deserialize, Serialize};

use crate::{ContractProvenance, LogicalRect, UiRenderTree};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogicalPoint {
    pub x: i32,
    pub y: i32,
}

impl LogicalPoint {
    pub fn from_f32(x: f32, y: f32) -> Self {
        let fixed = |value: f32| (value * 100.0).round() as i32;
        Self {
            x: fixed(x),
            y: fixed(y),
        }
    }

    fn display(self) -> String {
        format!(
            "[{:.2}, {:.2}]",
            self.x as f32 / 100.0,
            self.y as f32 / 100.0,
        )
    }
}

/// Three-state expectation. `Ignore` deliberately opts a channel out;
/// `Absent` proves it must not exist; `Exact` compares its value.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "expect", content = "value", rename_all = "snake_case")]
pub enum GeometryExpectation<T> {
    #[default]
    Ignore,
    Absent,
    Exact(T),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "expect", content = "value", rename_all = "snake_case")]
pub enum ClipExpectation {
    #[default]
    Ignore,
    /// The original renderer clipped only against the fixed logical canvas.
    /// Bevy may report that canvas explicitly or omit a redundant full-canvas
    /// clip, but any smaller ancestor/node clip is a failure.
    CanvasOnly,
    Exact(LogicalRect),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceGeometryNode {
    pub id: String,
    pub provenance: ContractProvenance,
    pub anchor: GeometryExpectation<LogicalPoint>,
    pub layout_rect: GeometryExpectation<LogicalRect>,
    pub paint_rect: GeometryExpectation<LogicalRect>,
    pub hit_rect: GeometryExpectation<LogicalRect>,
    pub clip_rect: ClipExpectation,
    pub asset_canvas_size: GeometryExpectation<[u32; 2]>,
}

impl SourceGeometryNode {
    pub fn new(id: impl Into<String>, provenance: ContractProvenance) -> Self {
        Self {
            id: id.into(),
            provenance,
            anchor: GeometryExpectation::Ignore,
            layout_rect: GeometryExpectation::Ignore,
            paint_rect: GeometryExpectation::Ignore,
            hit_rect: GeometryExpectation::Ignore,
            clip_rect: ClipExpectation::Ignore,
            asset_canvas_size: GeometryExpectation::Ignore,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceGeometryContract {
    pub id: String,
    pub logical_size: [u32; 2],
    pub nodes: Vec<SourceGeometryNode>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceGeometryDiff {
    pub node_id: String,
    pub channel: String,
    pub expected: String,
    pub actual: String,
    pub provenance: ContractProvenance,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceGeometryReport {
    pub contract_id: String,
    pub passed: bool,
    pub checked_nodes: usize,
    pub diffs: Vec<SourceGeometryDiff>,
}

pub fn compare_source_geometry(
    contract: &SourceGeometryContract,
    actual: &UiRenderTree,
    tolerance_centi_px: i32,
) -> SourceGeometryReport {
    let canvas = LogicalRect::from_f32(
        0.0,
        0.0,
        contract.logical_size[0] as f32,
        contract.logical_size[1] as f32,
    );
    let mut diffs = Vec::new();

    for expected in &contract.nodes {
        let matches = actual
            .nodes
            .iter()
            .filter(|node| node.id == expected.id)
            .collect::<Vec<_>>();
        if matches.len() != 1 {
            diffs.push(SourceGeometryDiff {
                node_id: expected.id.clone(),
                channel: "node".into(),
                expected: "exactly one semantic node".into(),
                actual: format!("{} nodes", matches.len()),
                provenance: expected.provenance,
            });
            continue;
        }
        let node = matches[0];
        let anchor = node.rect.map(|rect| LogicalPoint {
            x: rect.x,
            y: rect.y,
        });
        let layout_rect = node.rect;
        let paints = !node.paint.is_empty()
            || node.components.image_present
            || node.components.text_present
            || node.components.background_present
            || node.components.border_present;
        let paint_rect = node
            .components
            .resolved_paint_rect
            .or_else(|| paints.then_some(node.rect).flatten());
        let accepts_pointer = node.interaction.is_some() || node.components.button_present;
        let hit_rect = node
            .components
            .resolved_hit_rect
            .or_else(|| accepts_pointer.then_some(node.rect).flatten());

        compare_point(
            expected,
            "anchor",
            &expected.anchor,
            anchor,
            tolerance_centi_px,
            &mut diffs,
        );
        compare_rect(
            expected,
            "layout_rect",
            &expected.layout_rect,
            layout_rect,
            tolerance_centi_px,
            &mut diffs,
        );
        compare_rect(
            expected,
            "paint_rect",
            &expected.paint_rect,
            paint_rect,
            tolerance_centi_px,
            &mut diffs,
        );
        compare_rect(
            expected,
            "hit_rect",
            &expected.hit_rect,
            hit_rect,
            tolerance_centi_px,
            &mut diffs,
        );
        compare_clip(
            expected,
            &expected.clip_rect,
            node.clip_rect,
            canvas,
            tolerance_centi_px,
            &mut diffs,
        );
        compare_size(
            expected,
            &expected.asset_canvas_size,
            node.components.image_decoded_size,
            &mut diffs,
        );
    }

    diffs.sort_by(|left, right| {
        (&left.node_id, &left.channel).cmp(&(&right.node_id, &right.channel))
    });
    SourceGeometryReport {
        contract_id: contract.id.clone(),
        passed: diffs.is_empty(),
        checked_nodes: contract.nodes.len(),
        diffs,
    }
}

fn compare_point(
    node: &SourceGeometryNode,
    channel: &str,
    expected: &GeometryExpectation<LogicalPoint>,
    actual: Option<LogicalPoint>,
    tolerance: i32,
    diffs: &mut Vec<SourceGeometryDiff>,
) {
    compare_expectation(
        node,
        channel,
        expected,
        actual,
        |left, right| {
            (left.x - right.x).abs() <= tolerance && (left.y - right.y).abs() <= tolerance
        },
        |value| value.display(),
        diffs,
    );
}

fn compare_rect(
    node: &SourceGeometryNode,
    channel: &str,
    expected: &GeometryExpectation<LogicalRect>,
    actual: Option<LogicalRect>,
    tolerance: i32,
    diffs: &mut Vec<SourceGeometryDiff>,
) {
    compare_expectation(
        node,
        channel,
        expected,
        actual,
        |left, right| rects_match(*left, *right, tolerance),
        |value| value.display(),
        diffs,
    );
}

fn compare_size(
    node: &SourceGeometryNode,
    expected: &GeometryExpectation<[u32; 2]>,
    actual: Option<[u32; 2]>,
    diffs: &mut Vec<SourceGeometryDiff>,
) {
    compare_expectation(
        node,
        "asset_canvas_size",
        expected,
        actual,
        PartialEq::eq,
        |value| format!("{value:?}"),
        diffs,
    );
}

fn compare_clip(
    node: &SourceGeometryNode,
    expected: &ClipExpectation,
    actual: Option<LogicalRect>,
    canvas: LogicalRect,
    tolerance: i32,
    diffs: &mut Vec<SourceGeometryDiff>,
) {
    let (matches, expected_text) = match expected {
        ClipExpectation::Ignore => return,
        ClipExpectation::CanvasOnly => (
            actual.is_none_or(|value| rects_match(value, canvas, tolerance)),
            format!("canvas only ({})", canvas.display()),
        ),
        ClipExpectation::Exact(value) => (
            actual.is_some_and(|actual| rects_match(actual, *value, tolerance)),
            value.display(),
        ),
    };
    if !matches {
        diffs.push(SourceGeometryDiff {
            node_id: node.id.clone(),
            channel: "clip_rect".into(),
            expected: expected_text,
            actual: actual.map_or_else(|| "absent".into(), LogicalRect::display),
            provenance: node.provenance,
        });
    }
}

fn compare_expectation<T>(
    node: &SourceGeometryNode,
    channel: &str,
    expected: &GeometryExpectation<T>,
    actual: Option<T>,
    matches: impl Fn(&T, &T) -> bool,
    display: impl Fn(&T) -> String,
    diffs: &mut Vec<SourceGeometryDiff>,
) {
    let (ok, expected_text) = match expected {
        GeometryExpectation::Ignore => return,
        GeometryExpectation::Absent => (actual.is_none(), "absent".into()),
        GeometryExpectation::Exact(value) => (
            actual.as_ref().is_some_and(|actual| matches(actual, value)),
            display(value),
        ),
    };
    if !ok {
        diffs.push(SourceGeometryDiff {
            node_id: node.id.clone(),
            channel: channel.into(),
            expected: expected_text,
            actual: actual.as_ref().map_or_else(|| "absent".into(), display),
            provenance: node.provenance,
        });
    }
}

fn rects_match(left: LogicalRect, right: LogicalRect, tolerance: i32) -> bool {
    (left.x - right.x).abs() <= tolerance
        && (left.y - right.y).abs() <= tolerance
        && (left.width - right.width).abs() <= tolerance
        && (left.height - right.height).abs() <= tolerance
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{UiComponentObservation, UiNodeKind, UiRenderNode, UiTraceCoverage};

    fn rect(x: f32, y: f32, width: f32, height: f32) -> LogicalRect {
        LogicalRect::from_f32(x, y, width, height)
    }

    fn image_button(rect: LogicalRect, decoded: [u32; 2]) -> UiRenderNode {
        UiRenderNode {
            id: "character.confirm".into(),
            parent_id: Some("window.Character".into()),
            kind: UiNodeKind::Button,
            rect: Some(rect),
            clip_rect: None,
            declared_z: None,
            computed_order: None,
            trace_metadata_present: true,
            visible: true,
            paint: Vec::new(),
            interaction: Some("typed_ui_event".into()),
            components: UiComponentObservation {
                image_present: true,
                image_decoded_size: Some(decoded),
                button_present: true,
                ..UiComponentObservation::default()
            },
        }
    }

    #[test]
    fn distinguishes_native_paint_from_larger_hit_box() {
        let hit = rect(21.0, 255.0, 52.0, 16.0);
        let paint = rect(21.0, 255.0, 51.0, 16.0);
        let mut expected =
            SourceGeometryNode::new("character.confirm", ContractProvenance::OriginalManifest);
        expected.anchor = GeometryExpectation::Exact(LogicalPoint::from_f32(21.0, 255.0));
        expected.layout_rect = GeometryExpectation::Exact(hit);
        expected.hit_rect = GeometryExpectation::Exact(hit);
        expected.paint_rect = GeometryExpectation::Exact(paint);
        expected.clip_rect = ClipExpectation::CanvasOnly;
        expected.asset_canvas_size = GeometryExpectation::Exact([51, 16]);
        let contract = SourceGeometryContract {
            id: "character/source-geometry".into(),
            logical_size: [800, 600],
            nodes: vec![expected],
        };
        let actual = UiRenderTree {
            logical_size: [800, 600],
            nodes: vec![image_button(hit, [51, 16])],
            coverage: UiTraceCoverage::default(),
        };

        let report = compare_source_geometry(&contract, &actual, 0);
        assert!(!report.passed);
        assert_eq!(report.diffs.len(), 1);
        assert_eq!(report.diffs[0].channel, "paint_rect");
    }

    #[test]
    fn rejects_node_local_clip_for_canvas_clipped_source_ui() {
        let value = rect(20.0, 51.0, 100.0, 125.0);
        let mut expected =
            SourceGeometryNode::new("character.portrait", ContractProvenance::OriginalClient);
        expected.paint_rect = GeometryExpectation::Exact(value);
        expected.clip_rect = ClipExpectation::CanvasOnly;
        let contract = SourceGeometryContract {
            id: "character/source-geometry".into(),
            logical_size: [800, 600],
            nodes: vec![expected],
        };
        let mut actual_node = image_button(value, [100, 125]);
        actual_node.id = "character.portrait".into();
        actual_node.kind = UiNodeKind::Image;
        actual_node.interaction = None;
        actual_node.components.button_present = false;
        actual_node.clip_rect = Some(value);
        let actual = UiRenderTree {
            logical_size: [800, 600],
            nodes: vec![actual_node],
            coverage: UiTraceCoverage::default(),
        };

        let report = compare_source_geometry(&contract, &actual, 0);
        assert!(report.diffs.iter().any(|diff| diff.channel == "clip_rect"));
    }
}
