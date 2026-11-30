//! Painter-independent UI contracts, resolved Bevy traces, and field diffs.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// A rectangle in the game's fixed 800x600 logical coordinate system.
///
/// Values are stored in hundredths of a logical pixel so reports remain stable
/// across device scale factors without comparing floating-point strings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogicalRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl LogicalRect {
    pub fn from_f32(x: f32, y: f32, width: f32, height: f32) -> Self {
        let fixed = |value: f32| (value * 100.0).round() as i32;
        Self {
            x: fixed(x),
            y: fixed(y),
            width: fixed(width),
            height: fixed(height),
        }
    }

    pub fn display(self) -> String {
        format!(
            "[{:.2}, {:.2}, {:.2}, {:.2}]",
            self.x as f32 / 100.0,
            self.y as f32 / 100.0,
            self.width as f32 / 100.0,
            self.height as f32 / 100.0,
        )
    }

    fn within(self, other: Self, tolerance: i32) -> bool {
        (self.x - other.x).abs() <= tolerance
            && (self.y - other.y).abs() <= tolerance
            && (self.width - other.width).abs() <= tolerance
            && (self.height - other.height).abs() <= tolerance
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiNodeKind {
    Window,
    Panel,
    Container,
    Button,
    Slot,
    Image,
    Text,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiImageMode {
    Exact,
    Stretch,
    NineSlice,
    Tiled,
}

/// Values read from Bevy's real components after construction. This is
/// deliberately separate from `UiTraceMetadata`, which describes semantic
/// intent rather than observed renderer state.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiComponentObservation {
    /// Renderer-resolved paint bounds when they intentionally differ from the
    /// semantic layout/hit rectangle (as in the original fixed-canvas client).
    pub resolved_paint_rect: Option<LogicalRect>,
    /// Renderer-resolved pointer bounds when they intentionally differ from
    /// the painted sprite bounds.
    pub resolved_hit_rect: Option<LogicalRect>,
    pub node_present: bool,
    pub display: Option<String>,
    pub position_type: Option<String>,
    pub overflow_x: Option<String>,
    pub overflow_y: Option<String>,
    pub flex_direction: Option<String>,
    pub flex_wrap: Option<String>,
    pub align_items: Option<String>,
    pub justify_content: Option<String>,
    pub width: Option<String>,
    pub height: Option<String>,
    pub min_width: Option<String>,
    pub min_height: Option<String>,
    pub max_width: Option<String>,
    pub max_height: Option<String>,
    pub margin: Option<[String; 4]>,
    pub padding: Option<[String; 4]>,
    pub border_width: Option<[String; 4]>,
    pub row_gap: Option<String>,
    pub column_gap: Option<String>,
    pub text_present: bool,
    pub text_value: Option<String>,
    pub font_source: Option<String>,
    pub font_size: Option<String>,
    /// Actual glyph layout size after Bevy/Parley shaping, in centipixels.
    pub text_layout_size: Option<[i32; 2]>,
    pub text_color: Option<String>,
    pub image_present: bool,
    pub image_path: Option<String>,
    pub image_mode: Option<UiImageMode>,
    pub image_tint: Option<String>,
    pub image_source_rect: Option<LogicalRect>,
    pub image_flip_x: Option<bool>,
    pub image_flip_y: Option<bool>,
    pub image_asset_state: Option<String>,
    pub image_decoded_size: Option<[u32; 2]>,
    pub image_sampler: Option<String>,
    pub image_atlas_index: Option<usize>,
    pub background_present: bool,
    pub background_color: Option<String>,
    pub border_present: bool,
    pub border_colors: Option<[String; 4]>,
    pub button_present: bool,
    pub interaction_state: Option<String>,
    pub pickable_present: bool,
    pub pickable_blocks_lower: Option<bool>,
    pub pickable_hoverable: Option<bool>,
    pub interaction_disabled: bool,
    pub focused: bool,
    /// 界面缩放 placement (`ui_placement`); `None` is the source size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placement: Option<crate::ui_placement::UiPlacement>,
}

/// Optional assertions over actual Bevy components. `None` means the field is
/// outside this contract; explicit presence booleans distinguish that from an
/// asserted absent component.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiComponentContract {
    pub node_present: Option<bool>,
    pub display: Option<String>,
    pub position_type: Option<String>,
    pub overflow_x: Option<String>,
    pub overflow_y: Option<String>,
    pub flex_direction: Option<String>,
    pub flex_wrap: Option<String>,
    pub align_items: Option<String>,
    pub justify_content: Option<String>,
    pub width: Option<String>,
    pub height: Option<String>,
    pub min_width: Option<String>,
    pub min_height: Option<String>,
    pub max_width: Option<String>,
    pub max_height: Option<String>,
    pub margin: Option<[String; 4]>,
    pub padding: Option<[String; 4]>,
    pub border_width: Option<[String; 4]>,
    pub row_gap: Option<String>,
    pub column_gap: Option<String>,
    pub text_present: Option<bool>,
    pub text_value: Option<String>,
    pub font_source: Option<String>,
    pub font_size: Option<String>,
    pub text_color: Option<String>,
    pub image_present: Option<bool>,
    pub image_path_suffix: Option<String>,
    pub image_mode: Option<UiImageMode>,
    pub image_tint: Option<String>,
    pub image_source_rect: Option<LogicalRect>,
    pub image_flip_x: Option<bool>,
    pub image_flip_y: Option<bool>,
    pub image_asset_state: Option<String>,
    pub image_decoded_size: Option<[u32; 2]>,
    pub image_sampler: Option<String>,
    pub image_atlas_index: Option<usize>,
    pub background_present: Option<bool>,
    pub background_color: Option<String>,
    pub border_present: Option<bool>,
    pub border_colors: Option<[String; 4]>,
    pub button_present: Option<bool>,
    pub interaction_state: Option<String>,
    pub pickable_present: Option<bool>,
    pub pickable_blocks_lower: Option<bool>,
    pub pickable_hoverable: Option<bool>,
    pub interaction_disabled: Option<bool>,
    pub focused: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UiPaintTrace {
    Image {
        asset_id: String,
        mode: UiImageMode,
    },
    Text {
        value: String,
        role: String,
        font_size_centi: i32,
        color: String,
    },
    ItemSlot {
        container: String,
        index: u32,
        item_id: Option<String>,
        icon_id: Option<String>,
        quantity: u32,
        enchant: u32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContractProvenance {
    OriginalManifest,
    OriginalClient,
    ApprovedExtension,
}

/// What Bevy actually resolved after its layout pass.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiRenderNode {
    pub id: String,
    pub parent_id: Option<String>,
    pub kind: UiNodeKind,
    pub rect: Option<LogicalRect>,
    pub clip_rect: Option<LogicalRect>,
    pub declared_z: Option<i32>,
    pub computed_order: Option<u32>,
    /// Whether the production renderer explicitly described this node rather
    /// than letting the observer infer the default `Container` shape.
    pub trace_metadata_present: bool,
    pub visible: bool,
    pub paint: Vec<UiPaintTrace>,
    pub interaction: Option<String>,
    #[serde(default)]
    pub components: UiComponentObservation,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiRenderTree {
    pub logical_size: [u32; 2],
    pub nodes: Vec<UiRenderNode>,
    /// Coverage of Bevy UI entities that are not directly present in the
    /// semantic trace. Contracts choose which gap categories are hard gates.
    #[serde(default)]
    pub coverage: UiTraceCoverage,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiTraceCoverage {
    pub total_ui_nodes: usize,
    pub semantic_nodes: usize,
    pub metadata_nodes: usize,
    pub owned_nodes: usize,
    pub owned_layout_nodes: usize,
    pub owned_paint_nodes: usize,
    pub unobserved_layout_nodes: usize,
    pub unobserved_paint_nodes: usize,
    pub unobserved_interaction_nodes: usize,
    pub gaps: Vec<UiTraceCoverageGap>,
    pub ownership_issues: Vec<UiTraceOwnershipIssue>,
}

/// Aggregated by the nearest semantic ancestor so reports remain stable even
/// though Bevy entity ids are intentionally ephemeral.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiTraceCoverageGap {
    pub nearest_semantic_ancestor: Option<String>,
    pub layout_nodes: usize,
    pub paint_nodes: usize,
    pub interaction_nodes: usize,
}

/// Stable ownership validation result. Entity ids are deliberately omitted;
/// identical failures are aggregated so reports do not change between runs.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiTraceOwnershipIssue {
    pub owner_id: String,
    pub nearest_semantic_ancestor: Option<String>,
    pub role: String,
    pub reason: String,
    pub count: usize,
}

/// A reference node. Optional fields are deliberately not compared.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiNodeContract {
    pub id: String,
    pub provenance: ContractProvenance,
    pub parent_id: Option<String>,
    pub kind: Option<UiNodeKind>,
    pub rect: Option<LogicalRect>,
    pub clip_rect: Option<LogicalRect>,
    pub declared_z: Option<i32>,
    pub computed_order: Option<u32>,
    pub require_trace_metadata: bool,
    pub visible: Option<bool>,
    pub paint: Option<Vec<UiPaintTrace>>,
    pub interaction: Option<String>,
    pub components: Option<UiComponentContract>,
}

impl UiNodeContract {
    pub fn layout(
        id: impl Into<String>,
        provenance: ContractProvenance,
        parent_id: impl Into<String>,
        kind: UiNodeKind,
        rect: LogicalRect,
    ) -> Self {
        Self {
            id: id.into(),
            provenance,
            parent_id: Some(parent_id.into()),
            kind: Some(kind),
            rect: Some(rect),
            clip_rect: None,
            declared_z: None,
            computed_order: None,
            require_trace_metadata: true,
            visible: Some(true),
            paint: None,
            interaction: None,
            components: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiContract {
    pub id: String,
    pub logical_size: [u32; 2],
    pub scope_prefixes: Vec<String>,
    pub reject_unexpected_nodes: bool,
    #[serde(default)]
    pub observation_policy: UiObservationPolicy,
    pub nodes: Vec<UiNodeContract>,
}

/// Controls whether trace coverage is merely diagnostic or contract-failing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiObservationPolicy {
    pub reject_unobserved_layout: bool,
    pub reject_unobserved_paint: bool,
    pub reject_unobserved_interaction: bool,
    pub reject_invalid_ownership: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiDiffKind {
    MissingNode,
    UnexpectedNode,
    DuplicateNode,
    InvalidContract,
    InvalidOwnership,
    UnobservedNode,
    WrongValue,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiRenderDiff {
    pub node_id: String,
    pub path: String,
    pub expected: String,
    pub actual: String,
    pub kind: UiDiffKind,
    pub provenance: Option<ContractProvenance>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiDiffReport {
    pub contract_id: String,
    pub passed: bool,
    pub expected_nodes: usize,
    pub actual_nodes_in_scope: usize,
    pub diffs: Vec<UiRenderDiff>,
}

/// One independent source declaration that a screen contract must account for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiSourceDeclaration {
    pub id: String,
    pub source: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UiDeclarationDisposition {
    ContractNodes {
        node_ids: Vec<String>,
    },
    ApprovedReplacement {
        node_ids: Vec<String>,
        rationale: String,
    },
    OutOfScope {
        rationale: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiDeclarationDecision {
    pub declaration_id: String,
    pub disposition: UiDeclarationDisposition,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiDeclarationDiffKind {
    MissingDecision,
    UnknownDeclaration,
    DuplicateDeclaration,
    DuplicateDecision,
    MissingContractNode,
    UnaccountedContractNode,
    InvalidRationale,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiDeclarationDiff {
    pub declaration_id: String,
    pub expected: String,
    pub actual: String,
    pub kind: UiDeclarationDiffKind,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiDeclarationCoverageReport {
    pub passed: bool,
    pub declaration_count: usize,
    pub decision_count: usize,
    pub diffs: Vec<UiDeclarationDiff>,
}

/// Fails closed when a source declaration is silently omitted or a manifest
/// backed contract node has no independent declaration mapping.
pub fn compare_declaration_coverage(
    declarations: &[UiSourceDeclaration],
    decisions: &[UiDeclarationDecision],
    contract: &UiContract,
) -> UiDeclarationCoverageReport {
    let declaration_counts = declarations.iter().fold(BTreeMap::new(), |mut map, value| {
        *map.entry(value.id.as_str()).or_insert(0_usize) += 1;
        map
    });
    let decision_counts = decisions.iter().fold(BTreeMap::new(), |mut map, value| {
        *map.entry(value.declaration_id.as_str()).or_insert(0_usize) += 1;
        map
    });
    let contract_ids = contract
        .nodes
        .iter()
        .map(|node| node.id.as_str())
        .collect::<BTreeSet<_>>();
    let mut mapped_nodes = BTreeSet::new();
    let mut diffs = Vec::new();

    for (id, count) in declaration_counts.iter().filter(|(_, count)| **count > 1) {
        diffs.push(UiDeclarationDiff {
            declaration_id: (*id).into(),
            expected: "one source declaration".into(),
            actual: format!("{count} declarations"),
            kind: UiDeclarationDiffKind::DuplicateDeclaration,
        });
    }
    for declaration in declarations {
        if !decision_counts.contains_key(declaration.id.as_str()) {
            diffs.push(UiDeclarationDiff {
                declaration_id: declaration.id.clone(),
                expected: "explicit disposition".into(),
                actual: "missing".into(),
                kind: UiDeclarationDiffKind::MissingDecision,
            });
        }
    }
    for (id, count) in decision_counts.iter().filter(|(_, count)| **count > 1) {
        diffs.push(UiDeclarationDiff {
            declaration_id: (*id).into(),
            expected: "one disposition".into(),
            actual: format!("{count} dispositions"),
            kind: UiDeclarationDiffKind::DuplicateDecision,
        });
    }
    for decision in decisions {
        if !declaration_counts.contains_key(decision.declaration_id.as_str()) {
            diffs.push(UiDeclarationDiff {
                declaration_id: decision.declaration_id.clone(),
                expected: "known source declaration".into(),
                actual: "unknown".into(),
                kind: UiDeclarationDiffKind::UnknownDeclaration,
            });
        }
        let (node_ids, rationale) = match &decision.disposition {
            UiDeclarationDisposition::ContractNodes { node_ids } => (node_ids.as_slice(), None),
            UiDeclarationDisposition::ApprovedReplacement {
                node_ids,
                rationale,
            } => (node_ids.as_slice(), Some(rationale.as_str())),
            UiDeclarationDisposition::OutOfScope { rationale } => {
                (&[][..], Some(rationale.as_str()))
            }
        };
        if rationale.is_some_and(|value| value.trim().is_empty()) {
            diffs.push(UiDeclarationDiff {
                declaration_id: decision.declaration_id.clone(),
                expected: "non-empty rationale".into(),
                actual: "empty".into(),
                kind: UiDeclarationDiffKind::InvalidRationale,
            });
        }
        for node_id in node_ids {
            if contract_ids.contains(node_id.as_str()) {
                mapped_nodes.insert(node_id.as_str());
            } else {
                diffs.push(UiDeclarationDiff {
                    declaration_id: decision.declaration_id.clone(),
                    expected: format!("contract node {node_id}"),
                    actual: "missing".into(),
                    kind: UiDeclarationDiffKind::MissingContractNode,
                });
            }
        }
    }
    for node in &contract.nodes {
        if !mapped_nodes.contains(node.id.as_str()) {
            diffs.push(UiDeclarationDiff {
                declaration_id: node.id.clone(),
                expected: "mapped source declaration".into(),
                actual: "unaccounted contract node".into(),
                kind: UiDeclarationDiffKind::UnaccountedContractNode,
            });
        }
    }
    diffs.sort_by(|left, right| {
        (&left.declaration_id, left.kind as u8).cmp(&(&right.declaration_id, right.kind as u8))
    });
    UiDeclarationCoverageReport {
        passed: diffs.is_empty(),
        declaration_count: declarations.len(),
        decision_count: decisions.len(),
        diffs,
    }
}

/// Compares a canonical contract with Bevy's resolved tree.
///
/// `tolerance_centi_px=100` permits at most one logical pixel of rounding.
pub fn compare_ui_tree(
    contract: &UiContract,
    actual: &UiRenderTree,
    tolerance_centi_px: i32,
) -> UiDiffReport {
    let mut actual_by_id = BTreeMap::new();
    let mut actual_id_counts = BTreeMap::<&str, usize>::new();
    for node in &actual.nodes {
        *actual_id_counts.entry(node.id.as_str()).or_default() += 1;
        actual_by_id.entry(node.id.as_str()).or_insert(node);
    }
    let mut expected_id_counts = BTreeMap::<&str, usize>::new();
    for node in &contract.nodes {
        *expected_id_counts.entry(node.id.as_str()).or_default() += 1;
    }
    let expected_ids = contract
        .nodes
        .iter()
        .map(|node| node.id.as_str())
        .collect::<BTreeSet<_>>();
    let mut diffs = Vec::new();

    if actual.logical_size != contract.logical_size {
        diffs.push(UiRenderDiff {
            node_id: "$tree".into(),
            path: "logical_size".into(),
            expected: format!("{:?}", contract.logical_size),
            actual: format!("{:?}", actual.logical_size),
            kind: UiDiffKind::WrongValue,
            provenance: None,
        });
    }
    if contract.scope_prefixes.is_empty() {
        diffs.push(UiRenderDiff {
            node_id: "$contract".into(),
            path: "scope_prefixes".into(),
            expected: "at least one non-empty prefix".into(),
            actual: "empty".into(),
            kind: UiDiffKind::InvalidContract,
            provenance: None,
        });
    }
    for prefix in &contract.scope_prefixes {
        if prefix.is_empty() {
            diffs.push(UiRenderDiff {
                node_id: "$contract".into(),
                path: "scope_prefixes".into(),
                expected: "non-empty prefix".into(),
                actual: "empty prefix".into(),
                kind: UiDiffKind::InvalidContract,
                provenance: None,
            });
        }
    }
    for (id, count) in expected_id_counts.iter().filter(|(_, count)| **count > 1) {
        diffs.push(UiRenderDiff {
            node_id: (*id).into(),
            path: "node".into(),
            expected: "one contract node".into(),
            actual: format!("{count} contract nodes"),
            kind: UiDiffKind::InvalidContract,
            provenance: None,
        });
    }
    for expected in &contract.nodes {
        if !contract
            .scope_prefixes
            .iter()
            .any(|prefix| expected.id.starts_with(prefix))
        {
            diffs.push(UiRenderDiff {
                node_id: expected.id.clone(),
                path: "scope".into(),
                expected: format!("one of {:?}", contract.scope_prefixes),
                actual: "outside contract scope".into(),
                kind: UiDiffKind::InvalidContract,
                provenance: Some(expected.provenance),
            });
        }
    }
    for (id, count) in actual_id_counts.iter().filter(|(id, count)| {
        **count > 1
            && contract
                .scope_prefixes
                .iter()
                .any(|prefix| id.starts_with(prefix))
    }) {
        diffs.push(UiRenderDiff {
            node_id: (*id).into(),
            path: "semantic_id".into(),
            expected: "unique".into(),
            actual: format!("present {count} times"),
            kind: UiDiffKind::DuplicateNode,
            provenance: None,
        });
    }

    for expected in &contract.nodes {
        let Some(actual) = actual_by_id.get(expected.id.as_str()).copied() else {
            diffs.push(UiRenderDiff {
                node_id: expected.id.clone(),
                path: "node".into(),
                expected: "present".into(),
                actual: "missing".into(),
                kind: UiDiffKind::MissingNode,
                provenance: Some(expected.provenance),
            });
            continue;
        };
        let mut wrong = |path: &str, expected_value: String, actual_value: String| {
            diffs.push(UiRenderDiff {
                node_id: expected.id.clone(),
                path: path.into(),
                expected: expected_value,
                actual: actual_value,
                kind: UiDiffKind::WrongValue,
                provenance: Some(expected.provenance),
            });
        };
        if let Some(value) = expected.kind {
            if actual.kind != value {
                wrong("kind", format!("{value:?}"), format!("{:?}", actual.kind));
            }
        }
        if let Some(value) = expected.rect {
            if actual
                .rect
                .is_none_or(|rect| !rect.within(value, tolerance_centi_px))
            {
                wrong(
                    "rect",
                    value.display(),
                    actual
                        .rect
                        .map_or_else(|| "missing".into(), LogicalRect::display),
                );
            }
        }
        if let Some(value) = expected.clip_rect {
            if actual
                .clip_rect
                .is_none_or(|rect| !rect.within(value, tolerance_centi_px))
            {
                wrong(
                    "clip_rect",
                    value.display(),
                    actual
                        .clip_rect
                        .map_or_else(|| "missing".into(), LogicalRect::display),
                );
            }
        }
        if let Some(value) = expected.declared_z {
            if actual.declared_z != Some(value) {
                wrong(
                    "declared_z",
                    value.to_string(),
                    format!("{:?}", actual.declared_z),
                );
            }
        }
        if let Some(value) = expected.computed_order {
            if actual.computed_order != Some(value) {
                wrong(
                    "computed_order",
                    value.to_string(),
                    format!("{:?}", actual.computed_order),
                );
            }
        }
        if expected.require_trace_metadata && !actual.trace_metadata_present {
            wrong("trace_metadata", "present".into(), "missing".into());
        }
        if let Some(value) = expected.visible {
            if actual.visible != value {
                wrong("visible", value.to_string(), actual.visible.to_string());
            }
        }
        if let Some(value) = &expected.paint {
            compare_paint(value, &actual.paint, &mut wrong);
        }
        if let Some(value) = &expected.interaction {
            if actual.interaction.as_ref() != Some(value) {
                wrong(
                    "interaction",
                    value.clone(),
                    actual
                        .interaction
                        .clone()
                        .unwrap_or_else(|| "missing".into()),
                );
            }
        }
        if let Some(value) = &expected.parent_id {
            if actual.parent_id.as_ref() != Some(value) {
                wrong(
                    "parent_id",
                    value.clone(),
                    actual.parent_id.clone().unwrap_or_else(|| "missing".into()),
                );
            }
        }
        if let Some(value) = &expected.components {
            compare_components(value, &actual.components, &mut wrong);
        }
    }

    let actual_nodes_in_scope = actual
        .nodes
        .iter()
        .filter(|node| {
            contract
                .scope_prefixes
                .iter()
                .any(|prefix| node.id.starts_with(prefix))
        })
        .count();
    if contract.reject_unexpected_nodes {
        for actual in actual.nodes.iter().filter(|node| {
            contract
                .scope_prefixes
                .iter()
                .any(|prefix| node.id.starts_with(prefix))
        }) {
            if !expected_ids.contains(actual.id.as_str()) {
                diffs.push(UiRenderDiff {
                    node_id: actual.id.clone(),
                    path: "node".into(),
                    expected: "absent".into(),
                    actual: "present".into(),
                    kind: UiDiffKind::UnexpectedNode,
                    provenance: None,
                });
            }
        }
    }
    compare_trace_coverage(contract, actual, &mut diffs);
    diffs.sort_by(|left, right| (&left.node_id, &left.path).cmp(&(&right.node_id, &right.path)));
    UiDiffReport {
        contract_id: contract.id.clone(),
        passed: diffs.is_empty(),
        expected_nodes: contract.nodes.len(),
        actual_nodes_in_scope,
        diffs,
    }
}

fn compare_trace_coverage(
    contract: &UiContract,
    actual: &UiRenderTree,
    diffs: &mut Vec<UiRenderDiff>,
) {
    let in_scope = |id: Option<&str>| {
        id.is_some_and(|id| {
            contract
                .scope_prefixes
                .iter()
                .any(|prefix| id.starts_with(prefix))
        })
    };
    if contract.observation_policy.reject_invalid_ownership {
        for issue in &actual.coverage.ownership_issues {
            if !in_scope(Some(&issue.owner_id))
                && !in_scope(issue.nearest_semantic_ancestor.as_deref())
            {
                continue;
            }
            diffs.push(UiRenderDiff {
                node_id: issue.owner_id.clone(),
                path: format!("trace_ownership.{}", issue.role),
                expected: "valid TraceOwnedBy relation".into(),
                actual: format!("{} ({} node(s))", issue.reason, issue.count),
                kind: UiDiffKind::InvalidOwnership,
                provenance: None,
            });
        }
    }
    for gap in &actual.coverage.gaps {
        if !in_scope(gap.nearest_semantic_ancestor.as_deref()) {
            continue;
        }
        let owner = gap
            .nearest_semantic_ancestor
            .clone()
            .unwrap_or_else(|| "$tree".into());
        for (path, reject, count) in [
            (
                "trace_coverage.layout",
                contract.observation_policy.reject_unobserved_layout,
                gap.layout_nodes,
            ),
            (
                "trace_coverage.paint",
                contract.observation_policy.reject_unobserved_paint,
                gap.paint_nodes,
            ),
            (
                "trace_coverage.interaction",
                contract.observation_policy.reject_unobserved_interaction,
                gap.interaction_nodes,
            ),
        ] {
            if reject && count > 0 {
                diffs.push(UiRenderDiff {
                    node_id: owner.clone(),
                    path: path.into(),
                    expected: "0 unexplained node(s)".into(),
                    actual: format!("{count} unexplained node(s)"),
                    kind: UiDiffKind::UnobservedNode,
                    provenance: None,
                });
            }
        }
    }
}

fn compare_components(
    expected: &UiComponentContract,
    actual: &UiComponentObservation,
    wrong: &mut impl FnMut(&str, String, String),
) {
    if let Some(value) = expected.node_present {
        compare_value(
            wrong,
            "components.node_present",
            &value,
            &actual.node_present,
        );
    }
    macro_rules! compare_component_field {
        ($field:ident) => {
            compare_optional(
                wrong,
                concat!("components.", stringify!($field)),
                expected.$field.as_ref(),
                actual.$field.as_ref(),
            );
        };
    }
    compare_component_field!(display);
    compare_component_field!(position_type);
    compare_component_field!(overflow_x);
    compare_component_field!(overflow_y);
    compare_component_field!(flex_direction);
    compare_component_field!(flex_wrap);
    compare_component_field!(align_items);
    compare_component_field!(justify_content);
    compare_component_field!(width);
    compare_component_field!(height);
    compare_component_field!(min_width);
    compare_component_field!(min_height);
    compare_component_field!(max_width);
    compare_component_field!(max_height);
    compare_component_field!(margin);
    compare_component_field!(padding);
    compare_component_field!(border_width);
    compare_component_field!(row_gap);
    compare_component_field!(column_gap);
    if let Some(value) = expected.text_present {
        compare_value(
            wrong,
            "components.text_present",
            &value,
            &actual.text_present,
        );
    }
    compare_optional(
        wrong,
        "components.text_value",
        expected.text_value.as_ref(),
        actual.text_value.as_ref(),
    );
    compare_optional(
        wrong,
        "components.font_source",
        expected.font_source.as_ref(),
        actual.font_source.as_ref(),
    );
    compare_optional(
        wrong,
        "components.font_size",
        expected.font_size.as_ref(),
        actual.font_size.as_ref(),
    );
    compare_optional(
        wrong,
        "components.text_color",
        expected.text_color.as_ref(),
        actual.text_color.as_ref(),
    );
    if let Some(value) = expected.image_present {
        compare_value(
            wrong,
            "components.image_present",
            &value,
            &actual.image_present,
        );
    }
    if let Some(suffix) = &expected.image_path_suffix {
        if actual
            .image_path
            .as_ref()
            .is_none_or(|path| !path.ends_with(suffix))
        {
            wrong(
                "components.image_path",
                format!("suffix {suffix:?}"),
                actual
                    .image_path
                    .clone()
                    .unwrap_or_else(|| "missing".into()),
            );
        }
    }
    compare_optional(
        wrong,
        "components.image_mode",
        expected.image_mode.as_ref(),
        actual.image_mode.as_ref(),
    );
    compare_optional(
        wrong,
        "components.image_tint",
        expected.image_tint.as_ref(),
        actual.image_tint.as_ref(),
    );
    compare_optional(
        wrong,
        "components.image_source_rect",
        expected.image_source_rect.as_ref(),
        actual.image_source_rect.as_ref(),
    );
    compare_optional(
        wrong,
        "components.image_flip_x",
        expected.image_flip_x.as_ref(),
        actual.image_flip_x.as_ref(),
    );
    compare_optional(
        wrong,
        "components.image_flip_y",
        expected.image_flip_y.as_ref(),
        actual.image_flip_y.as_ref(),
    );
    compare_component_field!(image_asset_state);
    compare_component_field!(image_decoded_size);
    compare_component_field!(image_sampler);
    compare_component_field!(image_atlas_index);
    compare_optional(
        wrong,
        "components.background_present",
        expected.background_present.as_ref(),
        Some(&actual.background_present),
    );
    compare_optional(
        wrong,
        "components.background_color",
        expected.background_color.as_ref(),
        actual.background_color.as_ref(),
    );
    compare_optional(
        wrong,
        "components.border_present",
        expected.border_present.as_ref(),
        Some(&actual.border_present),
    );
    compare_optional(
        wrong,
        "components.border_colors",
        expected.border_colors.as_ref(),
        actual.border_colors.as_ref(),
    );
    if let Some(value) = expected.button_present {
        compare_value(
            wrong,
            "components.button_present",
            &value,
            &actual.button_present,
        );
    }
    compare_component_field!(interaction_state);
    if let Some(value) = expected.pickable_present {
        compare_value(
            wrong,
            "components.pickable_present",
            &value,
            &actual.pickable_present,
        );
    }
    compare_component_field!(pickable_blocks_lower);
    compare_component_field!(pickable_hoverable);
    if let Some(value) = expected.interaction_disabled {
        compare_value(
            wrong,
            "components.interaction_disabled",
            &value,
            &actual.interaction_disabled,
        );
    }
    if let Some(value) = expected.focused {
        compare_value(wrong, "components.focused", &value, &actual.focused);
    }
}

fn compare_optional<T: std::fmt::Debug + PartialEq>(
    wrong: &mut impl FnMut(&str, String, String),
    path: &str,
    expected: Option<&T>,
    actual: Option<&T>,
) {
    if let Some(expected) = expected {
        if let Some(actual) = actual {
            compare_value(wrong, path, expected, actual);
        } else {
            wrong(path, format!("{expected:?}"), "missing".into());
        }
    }
}

fn compare_paint(
    expected: &[UiPaintTrace],
    actual: &[UiPaintTrace],
    wrong: &mut impl FnMut(&str, String, String),
) {
    if expected.len() != actual.len() {
        wrong(
            "paint.length",
            expected.len().to_string(),
            actual.len().to_string(),
        );
    }
    for (index, expected) in expected.iter().enumerate() {
        let Some(actual) = actual.get(index) else {
            wrong(
                &format!("paint[{index}]"),
                format!("{expected:?}"),
                "missing".into(),
            );
            continue;
        };
        match (expected, actual) {
            (
                UiPaintTrace::Image {
                    asset_id: expected_asset,
                    mode: expected_mode,
                },
                UiPaintTrace::Image {
                    asset_id: actual_asset,
                    mode: actual_mode,
                },
            ) => {
                compare_value(
                    wrong,
                    &format!("paint[{index}].asset_id"),
                    expected_asset,
                    actual_asset,
                );
                compare_value(
                    wrong,
                    &format!("paint[{index}].mode"),
                    expected_mode,
                    actual_mode,
                );
            }
            (
                UiPaintTrace::Text {
                    value: expected_value,
                    role: expected_role,
                    font_size_centi: expected_size,
                    color: expected_color,
                },
                UiPaintTrace::Text {
                    value: actual_value,
                    role: actual_role,
                    font_size_centi: actual_size,
                    color: actual_color,
                },
            ) => {
                compare_value(
                    wrong,
                    &format!("paint[{index}].value"),
                    expected_value,
                    actual_value,
                );
                compare_value(
                    wrong,
                    &format!("paint[{index}].role"),
                    expected_role,
                    actual_role,
                );
                compare_value(
                    wrong,
                    &format!("paint[{index}].font_size_centi"),
                    expected_size,
                    actual_size,
                );
                compare_value(
                    wrong,
                    &format!("paint[{index}].color"),
                    expected_color,
                    actual_color,
                );
            }
            (
                UiPaintTrace::ItemSlot {
                    container: expected_container,
                    index: expected_index,
                    item_id: expected_item,
                    icon_id: expected_icon,
                    quantity: expected_quantity,
                    enchant: expected_enchant,
                },
                UiPaintTrace::ItemSlot {
                    container: actual_container,
                    index: actual_index,
                    item_id: actual_item,
                    icon_id: actual_icon,
                    quantity: actual_quantity,
                    enchant: actual_enchant,
                },
            ) => {
                compare_value(
                    wrong,
                    &format!("paint[{index}].container"),
                    expected_container,
                    actual_container,
                );
                compare_value(
                    wrong,
                    &format!("paint[{index}].index"),
                    expected_index,
                    actual_index,
                );
                compare_value(
                    wrong,
                    &format!("paint[{index}].item_id"),
                    expected_item,
                    actual_item,
                );
                compare_value(
                    wrong,
                    &format!("paint[{index}].icon_id"),
                    expected_icon,
                    actual_icon,
                );
                compare_value(
                    wrong,
                    &format!("paint[{index}].quantity"),
                    expected_quantity,
                    actual_quantity,
                );
                compare_value(
                    wrong,
                    &format!("paint[{index}].enchant"),
                    expected_enchant,
                    actual_enchant,
                );
            }
            _ => wrong(
                &format!("paint[{index}].kind"),
                paint_kind(expected).into(),
                paint_kind(actual).into(),
            ),
        }
    }
}

fn compare_value<T: std::fmt::Debug + PartialEq>(
    wrong: &mut impl FnMut(&str, String, String),
    path: &str,
    expected: &T,
    actual: &T,
) {
    if expected != actual {
        wrong(path, format!("{expected:?}"), format!("{actual:?}"));
    }
}

fn paint_kind(value: &UiPaintTrace) -> &'static str {
    match value {
        UiPaintTrace::Image { .. } => "image",
        UiPaintTrace::Text { .. } => "text",
        UiPaintTrace::ItemSlot { .. } => "item_slot",
    }
}

#[cfg(test)]
#[path = "ui_trace_tests.rs"]
mod tests;
