//! Temporal scopes, typed expectations, and semantic evaluation.

use std::{fmt, sync::Arc};

use crate::{
    AtMost, DiffKind, Equals, Field, FieldReadError, FieldSample, LogicalTime, Monotonic,
    SemanticDiff, SemanticFrame, Stable, TraceError, ValueRule,
};

/// Inclusive temporal scope for one contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemporalScope {
    /// Exactly one logical timestamp in clock segment zero.
    At(LogicalTime),
    /// Every observed frame in an inclusive logical range in segment zero.
    During {
        /// Inclusive start.
        start: LogicalTime,
        /// Inclusive end.
        end: LogicalTime,
    },
    /// Every frame across all clock segments.
    Always,
}

/// Selects one exact logical timestamp.
pub const fn at_time(time: LogicalTime) -> TemporalScope {
    TemporalScope::At(time)
}

/// Selects one inclusive logical range.
pub const fn during_times(start: LogicalTime, end: LogicalTime) -> TemporalScope {
    TemporalScope::During { start, end }
}

/// Selects every semantic frame.
pub const fn always() -> TemporalScope {
    TemporalScope::Always
}

/// One typed field plus a reusable sequence rule.
pub struct FieldExpectation<T> {
    field: Field<T>,
    rule: Arc<dyn ValueRule<T>>,
}

impl<T> fmt::Debug for FieldExpectation<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("FieldExpectation")
            .field("field", &self.field)
            .field("rule", &self.rule.description())
            .finish()
    }
}

impl<T> Field<T>
where
    T: PartialEq + fmt::Display + Send + Sync + 'static,
{
    /// Requires equality for each selected frame.
    pub fn eq(self, expected: T) -> FieldExpectation<T> {
        FieldExpectation {
            field: self,
            rule: Arc::new(Equals::new(expected)),
        }
    }

    /// Requires the value to remain equal to its first selected value.
    pub fn stable(self) -> FieldExpectation<T> {
        FieldExpectation {
            field: self,
            rule: Arc::new(Stable::new()),
        }
    }
}

impl<T> Field<T>
where
    T: PartialOrd + fmt::Display + Send + Sync + 'static,
{
    /// Requires every selected value to be at most the bound.
    pub fn at_most(self, maximum: T) -> FieldExpectation<T> {
        FieldExpectation {
            field: self,
            rule: Arc::new(AtMost::new(maximum)),
        }
    }

    /// Requires a nondecreasing sequence.
    pub fn monotonic(self) -> FieldExpectation<T> {
        FieldExpectation {
            field: self,
            rule: Arc::new(Monotonic::new()),
        }
    }
}

trait DynContract: Send + Sync {
    fn validate(&self) -> Option<ContractError>;
    fn evaluate(&self, scenario_id: &str, frames: &[SemanticFrame]) -> Vec<SemanticDiff>;
}

struct ScopedContract<T> {
    scope: TemporalScope,
    expectation: FieldExpectation<T>,
}

impl<T> DynContract for ScopedContract<T>
where
    T: Clone + fmt::Display + Send + Sync + 'static,
{
    fn validate(&self) -> Option<ContractError> {
        match self.scope {
            TemporalScope::During { start, end } if start > end => {
                Some(ContractError::InvalidTemporalRange { start, end })
            }
            _ => None,
        }
    }

    fn evaluate(&self, scenario_id: &str, frames: &[SemanticFrame]) -> Vec<SemanticDiff> {
        let selected = select_frames(self.scope, frames);
        if selected.is_empty() {
            return vec![missing_observation_diff(
                scenario_id,
                self.scope,
                &self.expectation.field,
                self.expectation.rule.description(),
            )];
        }

        let mut diffs = Vec::new();
        let mut samples = Vec::new();
        let mut sample_frames = Vec::new();
        for frame in selected {
            match self.expectation.field.read(frame) {
                Ok(value) => {
                    let index = samples.len();
                    samples.push(FieldSample { index, value });
                    sample_frames.push(frame);
                }
                Err(error) => diffs.push(read_error_diff(
                    scenario_id,
                    frame,
                    &self.expectation.field,
                    self.expectation.rule.description(),
                    error,
                )),
            }
        }

        for failure in self.expectation.rule.evaluate(&samples) {
            let frame = sample_frames[failure.sample_index];
            diffs.push(SemanticDiff {
                scenario_id: scenario_id.into(),
                logical_time: Some(frame.logical_time()),
                component_id: self.expectation.field.component_id().cloned(),
                layer: self.expectation.field.layer(),
                path: self.expectation.field.path().clone(),
                expected: failure.expected,
                actual: failure.actual,
                kind: failure.kind,
                provenance: Some(frame.provenance()),
            });
        }
        diffs
    }
}

/// Result of evaluating one contract set.
#[derive(Clone, Debug)]
pub struct EvaluationResult {
    /// Stable scenario identity.
    pub scenario_id: String,
    /// Number of semantic frames evaluated.
    pub frame_count: usize,
    /// Number of contracts evaluated.
    pub contract_count: usize,
    /// Every structured semantic difference.
    pub diffs: Vec<SemanticDiff>,
    /// Trace validation failure, if evaluation could not safely proceed.
    pub trace_error: Option<TraceError>,
    /// Invalid contract configuration, if evaluation could not safely proceed.
    pub contract_errors: Vec<ContractError>,
}

impl EvaluationResult {
    /// Returns true only when the trace is valid and no contracts differ.
    pub fn passed(&self) -> bool {
        self.trace_error.is_none() && self.contract_errors.is_empty() && self.diffs.is_empty()
    }

    /// Returns the first difference in logical/component/path order.
    pub fn first_diff(&self) -> Option<&SemanticDiff> {
        self.diffs.first()
    }
}

/// Fail-closed contract configuration errors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContractError {
    /// An inclusive temporal range ends before it starts.
    InvalidTemporalRange {
        /// Declared range start.
        start: LogicalTime,
        /// Declared range end.
        end: LogicalTime,
    },
}

/// A named collection of semantic contracts.
#[derive(Default)]
pub struct ContractSet {
    scenario_id: String,
    contracts: Vec<Box<dyn DynContract>>,
}

impl ContractSet {
    /// Starts a contract set for one scenario.
    pub fn new(scenario_id: impl Into<String>) -> Self {
        Self {
            scenario_id: scenario_id.into(),
            contracts: Vec::new(),
        }
    }

    /// Adds one typed expectation over a temporal scope.
    pub fn expect<T>(mut self, scope: TemporalScope, expectation: FieldExpectation<T>) -> Self
    where
        T: Clone + fmt::Display + Send + Sync + 'static,
    {
        self.contracts
            .push(Box::new(ScopedContract { scope, expectation }));
        self
    }

    /// Validates and evaluates the complete trace.
    pub fn evaluate(&self, frames: &[SemanticFrame]) -> EvaluationResult {
        let contract_errors = self
            .contracts
            .iter()
            .filter_map(|contract| contract.validate())
            .collect::<Vec<_>>();
        if !contract_errors.is_empty() {
            return EvaluationResult {
                scenario_id: self.scenario_id.clone(),
                frame_count: frames.len(),
                contract_count: self.contracts.len(),
                diffs: Vec::new(),
                trace_error: None,
                contract_errors,
            };
        }
        if let Err(error) = SemanticFrame::validate_sequence(frames) {
            return EvaluationResult {
                scenario_id: self.scenario_id.clone(),
                frame_count: frames.len(),
                contract_count: self.contracts.len(),
                diffs: Vec::new(),
                trace_error: Some(error),
                contract_errors: Vec::new(),
            };
        }
        if let Some(first) = frames.first() {
            if first.scenario_id() != self.scenario_id {
                return EvaluationResult {
                    scenario_id: self.scenario_id.clone(),
                    frame_count: frames.len(),
                    contract_count: self.contracts.len(),
                    diffs: Vec::new(),
                    trace_error: Some(TraceError::ScenarioMismatch {
                        expected: self.scenario_id.clone(),
                        actual: first.scenario_id().into(),
                    }),
                    contract_errors: Vec::new(),
                };
            }
        }
        let mut diffs = self
            .contracts
            .iter()
            .flat_map(|contract| contract.evaluate(&self.scenario_id, frames))
            .collect::<Vec<_>>();
        diffs.sort_by(|left, right| {
            left.logical_time
                .map(LogicalTime::as_millis)
                .cmp(&right.logical_time.map(LogicalTime::as_millis))
                .then_with(|| layer_rank(left.layer).cmp(&layer_rank(right.layer)))
                .then_with(|| left.component_id.cmp(&right.component_id))
                .then_with(|| left.path.as_str().cmp(right.path.as_str()))
        });
        EvaluationResult {
            scenario_id: self.scenario_id.clone(),
            frame_count: frames.len(),
            contract_count: self.contracts.len(),
            diffs,
            trace_error: None,
            contract_errors: Vec::new(),
        }
    }
}

const fn layer_rank(layer: crate::TraceLayer) -> u8 {
    match layer {
        crate::TraceLayer::Server => 0,
        crate::TraceLayer::ClientDomain => 1,
        crate::TraceLayer::ViewState => 2,
        crate::TraceLayer::RenderPlan => 3,
        crate::TraceLayer::ResolvedPaint => 4,
    }
}

fn select_frames(scope: TemporalScope, frames: &[SemanticFrame]) -> Vec<&SemanticFrame> {
    match scope {
        TemporalScope::At(time) => frames
            .iter()
            .filter(|frame| frame.clock_segment() == 0 && frame.logical_time() == time)
            .collect(),
        TemporalScope::During { start, end } => frames
            .iter()
            .filter(|frame| {
                frame.clock_segment() == 0
                    && frame.logical_time() >= start
                    && frame.logical_time() <= end
            })
            .collect(),
        TemporalScope::Always => frames.iter().collect(),
    }
}

fn missing_observation_diff<T>(
    scenario_id: &str,
    scope: TemporalScope,
    field: &Field<T>,
    expected: String,
) -> SemanticDiff {
    let logical_time = match scope {
        TemporalScope::At(time) => Some(time),
        TemporalScope::During { start, .. } => Some(start),
        TemporalScope::Always => None,
    };
    SemanticDiff {
        scenario_id: scenario_id.into(),
        logical_time,
        component_id: field.component_id().cloned(),
        layer: field.layer(),
        path: field.path().clone(),
        expected,
        actual: "no semantic frame selected by temporal scope".into(),
        kind: DiffKind::MissingObservation,
        provenance: None,
    }
}

fn read_error_diff<T>(
    scenario_id: &str,
    frame: &SemanticFrame,
    field: &Field<T>,
    expected: String,
    error: FieldReadError,
) -> SemanticDiff {
    let (kind, actual, component_id) = match error {
        FieldReadError::MissingComponent(component) => (
            DiffKind::MissingComponent,
            "component is absent".into(),
            Some(component),
        ),
        FieldReadError::MissingField => (
            DiffKind::MissingField,
            "field is absent from typed component state".into(),
            field.component_id().cloned(),
        ),
    };
    SemanticDiff {
        scenario_id: scenario_id.into(),
        logical_time: Some(frame.logical_time()),
        component_id,
        layer: field.layer(),
        path: field.path().clone(),
        expected,
        actual,
        kind,
        provenance: Some(frame.provenance()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        logical_time_ms, player, provenance, AnimationTrace, ComponentId, ComponentTrace,
        PlayerAction, PlayerTrace, StateProvenance, TraceLayer,
    };

    fn frames() -> Vec<SemanticFrame> {
        [(0, 0, 0, 10), (80, 1, 1, 11), (160, 2, 0, 9)]
            .into_iter()
            .enumerate()
            .map(|(index, (time, requested, displayed, apply_sequence))| {
                SemanticFrame::new(
                    "movement/run-frame-selection",
                    logical_time_ms(time),
                    index as u64 + 1,
                )
                .with_provenance(StateProvenance {
                    client_apply_sequence: apply_sequence,
                    view_revision: index as u64 + 20,
                    ..StateProvenance::default()
                })
                .with_component(ComponentTrace::local_player(
                    true,
                    PlayerTrace {
                        world_x: 1_000 + time as i64,
                        world_y: 750,
                        action: PlayerAction::Run,
                        animation: Some(AnimationTrace {
                            requested_frame: requested,
                            displayed_frame: Some(displayed),
                        }),
                    },
                ))
            })
            .collect()
    }

    fn ui_tree(x: f32) -> crate::UiRenderTree {
        crate::UiRenderTree {
            logical_size: [800, 600],
            nodes: vec![crate::UiRenderNode {
                id: "inventory.gold-value".into(),
                parent_id: Some("window.Inventory".into()),
                kind: crate::UiNodeKind::Text,
                rect: Some(crate::LogicalRect::from_f32(x, 10.0, 80.0, 14.0)),
                clip_rect: None,
                declared_z: Some(100),
                computed_order: Some(4),
                trace_metadata_present: true,
                visible: true,
                paint: Vec::new(),
                interaction: None,
                components: crate::UiComponentObservation::default(),
            }],
            coverage: crate::UiTraceCoverage::default(),
        }
    }

    #[test]
    fn ui_tree_fields_participate_in_temporal_stability_contracts() {
        let frames = [
            SemanticFrame::new("ui/incremental", logical_time_ms(0), 1).with_ui_tree(ui_tree(10.0)),
            SemanticFrame::new("ui/incremental", logical_time_ms(80), 2)
                .with_ui_tree(ui_tree(11.0)),
        ];
        let result = ContractSet::new("ui/incremental")
            .expect(
                always(),
                crate::ui_node("inventory.gold-value").visible().eq(true),
            )
            .expect(
                always(),
                crate::ui_node("inventory.gold-value").rect().stable(),
            )
            .evaluate(&frames);

        assert!(!result.passed());
        let diff = result
            .first_diff()
            .expect("changed UI rect must be reported");
        assert_eq!(diff.logical_time, Some(logical_time_ms(80)));
        assert_eq!(diff.path.as_str(), "ui.inventory.gold-value.rect");
        assert_eq!(diff.layer, TraceLayer::ResolvedPaint);
    }

    #[test]
    fn passing_contracts_have_no_diffs() {
        let result = ContractSet::new("movement/run-frame-selection")
            .expect(always(), player().action().eq(PlayerAction::Run))
            .expect(
                at_time(logical_time_ms(160)),
                player().requested_frame().eq(2),
            )
            .expect(always(), provenance().view_revision().monotonic())
            .evaluate(&frames());
        assert!(result.passed());
        assert!(result.diffs.is_empty());
    }

    #[test]
    fn value_and_stale_revision_diffs_are_structured_and_ordered() {
        let result = ContractSet::new("movement/run-frame-selection")
            .expect(
                at_time(logical_time_ms(160)),
                player().displayed_frame().eq(2),
            )
            .expect(always(), provenance().client_apply_sequence().monotonic())
            .evaluate(&frames());
        assert!(!result.passed());
        assert_eq!(result.diffs.len(), 2);
        assert_eq!(result.diffs[0].kind, DiffKind::StaleRevision);
        assert_eq!(result.diffs[0].logical_time, Some(logical_time_ms(160)));
        assert_eq!(result.diffs[1].kind, DiffKind::WrongValue);
        assert_eq!(result.diffs[1].expected, "2");
        assert_eq!(result.diffs[1].actual, "0");
    }

    #[test]
    fn exact_time_without_a_frame_is_a_missing_observation() {
        let result = ContractSet::new("movement/run-frame-selection")
            .expect(
                at_time(logical_time_ms(40)),
                player().requested_frame().eq(1),
            )
            .evaluate(&frames());
        let diff = result.first_diff().unwrap();
        assert_eq!(diff.kind, DiffKind::MissingObservation);
        assert_eq!(diff.logical_time, Some(logical_time_ms(40)));
    }

    #[test]
    fn during_scope_evaluates_every_selected_frame() {
        let result = ContractSet::new("movement/run-frame-selection")
            .expect(
                during_times(logical_time_ms(0), logical_time_ms(80)),
                player().world_x().at_most(1_050),
            )
            .evaluate(&frames());
        let diff = result.first_diff().unwrap();
        assert_eq!(diff.logical_time, Some(logical_time_ms(80)));
        assert_eq!(diff.actual, "1080");
    }

    #[test]
    fn missing_component_reports_component_and_layer() {
        let frame = SemanticFrame::new("movement/run-frame-selection", logical_time_ms(0), 1);
        let result = ContractSet::new("movement/run-frame-selection")
            .expect(always(), player().visible().eq(true))
            .evaluate(&[frame]);
        let diff = result.first_diff().unwrap();
        assert_eq!(diff.kind, DiffKind::MissingComponent);
        assert_eq!(diff.layer, TraceLayer::RenderPlan);
        assert_eq!(diff.component_id, Some(ComponentId::local_player()));
    }

    #[test]
    fn invalid_trace_stops_contract_evaluation() {
        let mut trace = frames();
        trace.swap(0, 1);
        let result = ContractSet::new("movement/run-frame-selection")
            .expect(always(), player().visible().eq(true))
            .evaluate(&trace);
        assert!(!result.passed());
        assert_eq!(
            result.trace_error,
            Some(TraceError::NonMonotonicLogicalTime)
        );
        assert!(result.diffs.is_empty());
    }

    #[test]
    fn contract_set_rejects_trace_from_another_scenario() {
        let result = ContractSet::new("movement/different-scenario")
            .expect(always(), player().visible().eq(true))
            .evaluate(&frames());
        assert_eq!(
            result.trace_error,
            Some(TraceError::ScenarioMismatch {
                expected: "movement/different-scenario".into(),
                actual: "movement/run-frame-selection".into(),
            })
        );
    }

    #[test]
    fn reversed_temporal_range_is_a_contract_error_not_a_missing_frame() {
        let result = ContractSet::new("movement/run-frame-selection")
            .expect(
                during_times(logical_time_ms(160), logical_time_ms(80)),
                player().visible().eq(true),
            )
            .evaluate(&frames());
        assert_eq!(
            result.contract_errors,
            vec![ContractError::InvalidTemporalRange {
                start: logical_time_ms(160),
                end: logical_time_ms(80),
            }]
        );
        assert!(result.diffs.is_empty());
    }

    #[test]
    fn stable_matcher_reports_the_first_illegal_change() {
        let result = ContractSet::new("movement/run-frame-selection")
            .expect(always(), player().world_x().stable())
            .evaluate(&frames());
        let first = result.first_diff().unwrap();
        assert_eq!(first.kind, DiffKind::IllegalChange);
        assert_eq!(first.logical_time, Some(logical_time_ms(80)));
        assert_eq!(first.expected, "unchanged from 1000");
    }
}
