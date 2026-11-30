//! Structured semantic differences.

use std::fmt;

use crate::{ComponentId, LogicalTime, StateProvenance};

/// The layer at which an expectation was evaluated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TraceLayer {
    /// Server-authoritative state or ordered event.
    Server,
    /// Client-owned domain state after event application.
    ClientDomain,
    /// Pure presentation/view projection.
    ViewState,
    /// Selected layout, action, asset, and requested frame.
    RenderPlan,
    /// Asset/frame actually submitted to the painter.
    ResolvedPaint,
}

/// Stable semantic field path.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FieldPath(String);

impl FieldPath {
    /// Constructs a field path owned by typed accessors.
    pub(crate) fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// Returns the report representation.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for FieldPath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Machine-readable mismatch category.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DiffKind {
    /// No frame exists at the required logical checkpoint.
    MissingObservation,
    /// A selected component is absent.
    MissingComponent,
    /// A component exists but does not carry the required typed state.
    MissingField,
    /// A value differs from its contract.
    WrongValue,
    /// A sequence/revision moved backwards.
    StaleRevision,
    /// A value changed where stability was required.
    IllegalChange,
}

/// One actionable semantic difference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SemanticDiff {
    /// Stable scenario identity.
    pub scenario_id: String,
    /// Logical time of the frame which demonstrates the mismatch.
    pub logical_time: Option<LogicalTime>,
    /// Component involved, when applicable.
    pub component_id: Option<ComponentId>,
    /// Layer at which the mismatch was found.
    pub layer: TraceLayer,
    /// Typed semantic field path.
    pub path: FieldPath,
    /// Human-readable structured expectation.
    pub expected: String,
    /// Actual value or missing-state description.
    pub actual: String,
    /// Machine-readable mismatch category.
    pub kind: DiffKind,
    /// State provenance at the failing frame.
    pub provenance: Option<StateProvenance>,
}
