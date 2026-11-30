//! Typed semantic frames collected at deterministic logical times.

use std::fmt;

use crate::LogicalTime;

/// Revision and sequence values which explain the origin of one rendered frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StateProvenance {
    /// Latest server snapshot revision known to the client.
    pub server_snapshot_revision: Option<u64>,
    /// Latest ordered server event sequence known to the client.
    pub server_event_sequence: Option<u64>,
    /// Monotonic sequence of typed events applied by the client.
    pub client_apply_sequence: u64,
    /// Monotonic revision of the presentation model.
    pub view_revision: u64,
}

/// Stable semantic component identity.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ComponentId(String);

impl ComponentId {
    /// Constructs a non-empty hierarchical component identity.
    pub fn new(value: impl Into<String>) -> Result<Self, TraceError> {
        let value = value.into();
        if value.is_empty()
            || value.starts_with('/')
            || value.ends_with('/')
            || value.split('/').any(str::is_empty)
        {
            return Err(TraceError::InvalidComponentId(value));
        }
        Ok(Self(value))
    }

    /// Returns the stable path representation.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns the local player component identity.
    pub fn local_player() -> Self {
        Self("world/player/self".into())
    }

    /// Returns a stable transient-effect component identity.
    pub fn effect(skill_id: &str) -> Result<Self, TraceError> {
        Self::new(format!("effect/{skill_id}"))
    }

    /// Returns a stable identity for one concrete server-authored VFX stage.
    pub fn effect_instance(
        cast_id: &str,
        geometry_phase: u16,
        stage: xlqy_core::SkillVisualStage,
    ) -> Result<Self, TraceError> {
        Self::new(format!("effect/{cast_id}/{geometry_phase}/{stage}"))
    }
}

impl fmt::Display for ComponentId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Broad component kinds used for coverage and report grouping.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ComponentKind {
    /// The locally controlled player body.
    Player,
    /// A world entity body.
    Entity,
    /// A UI window or panel.
    Window,
    /// A transient combat effect.
    Effect,
}

/// Semantic player action selected before painting.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum PlayerAction {
    /// No movement or one-shot action.
    Stand,
    /// Source run animation.
    Run,
    /// Death animation.
    Dead,
    /// A named skill/action animation.
    Named(String),
}

impl fmt::Display for PlayerAction {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Stand => formatter.write_str("Stand"),
            Self::Run => formatter.write_str("Run"),
            Self::Dead => formatter.write_str("Dead"),
            Self::Named(name) => formatter.write_str(name),
        }
    }
}

/// Phase 2 animation trace subset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnimationTrace {
    /// Frame selected from logical time before asset resolution.
    pub requested_frame: i64,
    /// Frame actually submitted to the painter, if any.
    pub displayed_frame: Option<i64>,
}

/// Phase 2 player trace subset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerTrace {
    /// World-space X coordinate.
    pub world_x: i64,
    /// World-space Y coordinate.
    pub world_y: i64,
    /// Semantic action selected for this frame.
    pub action: PlayerAction,
    /// Optional animation selection.
    pub animation: Option<AnimationTrace>,
}

/// Typed one-shot animation effect selected and resolved by the painter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectTrace {
    /// Server-authored cast identity.
    pub cast_id: String,
    /// Stable skill declaration identity.
    pub skill_id: String,
    /// Concrete source geometry object.
    pub geometry_phase: u16,
    /// Source lifecycle stage selected by the production state machine.
    pub stage: xlqy_core::SkillVisualStage,
    /// Whether the clip is finite or loops only until authoritative retirement.
    pub playback: xlqy_core::SkillVisualPlayback,
    /// Logical time since this effect instance started.
    pub phase_ms: u64,
    /// Duration of each animation frame.
    pub frame_ms: u64,
    /// Number of frames in this clip.
    pub frame_count: usize,
    /// Frame selected from logical time.
    pub requested_frame: usize,
    /// Frame actually submitted to the painter.
    pub displayed_frame: Option<usize>,
    /// Loader state for the requested asset.
    pub requested_asset_state: xlqy_core::AssetLoadState,
    /// Explicit fallback decision, if any.
    pub fallback: Option<xlqy_core::AssetFallback>,
}

/// Typed state carried by a component trace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ComponentState {
    /// Local-player presentation state.
    Player(PlayerTrace),
    /// One transient combat effect.
    Effect(EffectTrace),
    /// A component whose detailed state has not migrated yet.
    Marker,
}

/// One semantic component in a frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComponentTrace {
    /// Stable component identity.
    pub id: ComponentId,
    /// Broad component kind.
    pub kind: ComponentKind,
    /// Whether the render plan selected this component as visible.
    pub visible: bool,
    /// Typed component state.
    pub state: ComponentState,
}

impl ComponentTrace {
    /// Constructs the local-player component.
    pub fn local_player(visible: bool, player: PlayerTrace) -> Self {
        Self {
            id: ComponentId::local_player(),
            kind: ComponentKind::Player,
            visible,
            state: ComponentState::Player(player),
        }
    }

    /// Constructs one transient skill effect.
    pub fn effect(visible: bool, effect: EffectTrace) -> Result<Self, TraceError> {
        Ok(Self {
            id: ComponentId::effect(&effect.skill_id)?,
            kind: ComponentKind::Effect,
            visible,
            state: ComponentState::Effect(effect),
        })
    }

    /// Constructs one concrete server-authored skill VFX stage.
    pub fn effect_instance(visible: bool, effect: EffectTrace) -> Result<Self, TraceError> {
        Ok(Self {
            id: ComponentId::effect_instance(&effect.cast_id, effect.geometry_phase, effect.stage)?,
            kind: ComponentKind::Effect,
            visible,
            state: ComponentState::Effect(effect),
        })
    }
}

/// One named semantic event observed alongside a frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TraceEvent {
    /// Stable event kind.
    pub kind: String,
    /// Optional ordered protocol/application sequence.
    pub sequence: Option<u64>,
}

/// One complete controlled semantic observation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SemanticFrame {
    schema_version: u32,
    scenario_id: String,
    logical_time: LogicalTime,
    render_frame: u64,
    clock_segment: u32,
    provenance: StateProvenance,
    components: Vec<ComponentTrace>,
    events: Vec<TraceEvent>,
    ui_tree: Option<crate::UiRenderTree>,
}

impl SemanticFrame {
    /// Current compile-only semantic trace schema version.
    pub const SCHEMA_VERSION: u32 = 1;

    /// Starts one semantic frame.
    pub fn new(
        scenario_id: impl Into<String>,
        logical_time: LogicalTime,
        render_frame: u64,
    ) -> Self {
        Self {
            schema_version: Self::SCHEMA_VERSION,
            scenario_id: scenario_id.into(),
            logical_time,
            render_frame,
            clock_segment: 0,
            provenance: StateProvenance::default(),
            components: Vec::new(),
            events: Vec::new(),
            ui_tree: None,
        }
    }

    /// Sets the clock segment, which changes after an explicit reconnect.
    pub const fn with_clock_segment(mut self, clock_segment: u32) -> Self {
        self.clock_segment = clock_segment;
        self
    }

    /// Sets state provenance.
    pub const fn with_provenance(mut self, provenance: StateProvenance) -> Self {
        self.provenance = provenance;
        self
    }

    /// Adds one semantic component.
    pub fn with_component(mut self, component: ComponentTrace) -> Self {
        self.components.push(component);
        self
    }

    /// Adds one semantic event.
    pub fn with_event(mut self, event: TraceEvent) -> Self {
        self.events.push(event);
        self
    }

    /// Attaches Bevy's resolved semantic UI tree to this logical frame.
    pub fn with_ui_tree(mut self, tree: crate::UiRenderTree) -> Self {
        self.ui_tree = Some(tree);
        self
    }

    /// Returns the trace schema version.
    pub const fn schema_version(&self) -> u32 {
        self.schema_version
    }

    /// Returns the stable scenario identity.
    pub fn scenario_id(&self) -> &str {
        &self.scenario_id
    }

    /// Returns the frame's exact logical timestamp.
    pub const fn logical_time(&self) -> LogicalTime {
        self.logical_time
    }

    /// Returns the monotonically increasing render-frame number.
    pub const fn render_frame(&self) -> u64 {
        self.render_frame
    }

    /// Returns the reconnect clock segment.
    pub const fn clock_segment(&self) -> u32 {
        self.clock_segment
    }

    /// Returns the state provenance.
    pub const fn provenance(&self) -> StateProvenance {
        self.provenance
    }

    /// Returns all components in painter-independent semantic order.
    pub fn components(&self) -> &[ComponentTrace] {
        &self.components
    }

    /// Returns all semantic events associated with the frame.
    pub fn events(&self) -> &[TraceEvent] {
        &self.events
    }

    /// Returns Bevy's resolved semantic UI tree, when this frame observes UI.
    pub fn ui_tree(&self) -> Option<&crate::UiRenderTree> {
        self.ui_tree.as_ref()
    }

    /// Finds a component by exact stable identity.
    pub fn component(&self, id: &ComponentId) -> Option<&ComponentTrace> {
        self.components.iter().find(|component| &component.id == id)
    }

    /// Validates ordering and identity invariants for a trace sequence.
    pub fn validate_sequence(frames: &[Self]) -> Result<(), TraceError> {
        let Some(first) = frames.first() else {
            return Err(TraceError::EmptyTrace);
        };
        let scenario = first.scenario_id();
        let mut previous_time = first.logical_time();
        let mut previous_render_frame = first.render_frame();
        let mut previous_segment = first.clock_segment();
        for (index, frame) in frames.iter().enumerate() {
            if frame.schema_version != Self::SCHEMA_VERSION {
                return Err(TraceError::UnsupportedSchema(frame.schema_version));
            }
            if frame.scenario_id() != scenario {
                return Err(TraceError::ScenarioMismatch {
                    expected: scenario.into(),
                    actual: frame.scenario_id().into(),
                });
            }
            let mut ids = std::collections::HashSet::new();
            for component in frame.components() {
                if !ids.insert(component.id.as_str()) {
                    return Err(TraceError::DuplicateComponent(component.id.to_string()));
                }
                let state_matches_kind = matches!(
                    (&component.kind, &component.state),
                    (ComponentKind::Player, ComponentState::Player(_))
                        | (ComponentKind::Effect, ComponentState::Effect(_))
                        | (
                            ComponentKind::Entity | ComponentKind::Window,
                            ComponentState::Marker
                        )
                );
                if !state_matches_kind {
                    return Err(TraceError::ComponentKindStateMismatch(
                        component.id.to_string(),
                    ));
                }
            }
            if index > 0 {
                if frame.clock_segment() < previous_segment
                    || (frame.clock_segment() == previous_segment
                        && frame.logical_time() < previous_time)
                {
                    return Err(TraceError::NonMonotonicLogicalTime);
                }
                if frame.render_frame() <= previous_render_frame {
                    return Err(TraceError::NonMonotonicRenderFrame);
                }
            }
            previous_time = frame.logical_time();
            previous_render_frame = frame.render_frame();
            previous_segment = frame.clock_segment();
        }
        Ok(())
    }
}

/// Semantic trace construction/validation failures.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TraceError {
    /// A component identity was empty or malformed.
    InvalidComponentId(String),
    /// No frames were supplied.
    EmptyTrace,
    /// A frame uses an unknown schema version.
    UnsupportedSchema(u32),
    /// Frames from different scenarios were mixed.
    ScenarioMismatch {
        /// Scenario established by the first frame.
        expected: String,
        /// Scenario found in a later frame.
        actual: String,
    },
    /// One frame contains the same component identity twice.
    DuplicateComponent(String),
    /// Component kind and its typed state variant disagree.
    ComponentKindStateMismatch(String),
    /// Logical time moved backwards inside a clock segment.
    NonMonotonicLogicalTime,
    /// Render-frame identity did not strictly increase.
    NonMonotonicRenderFrame,
}

impl fmt::Display for TraceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for TraceError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logical_time_ms;

    fn frame(time: u64, render_frame: u64) -> SemanticFrame {
        SemanticFrame::new("movement/test", logical_time_ms(time), render_frame)
    }

    #[test]
    fn trace_sequence_requires_time_and_render_frame_order() {
        assert!(SemanticFrame::validate_sequence(&[frame(0, 1), frame(80, 2)]).is_ok());
        assert_eq!(
            SemanticFrame::validate_sequence(&[frame(80, 1), frame(0, 2)]),
            Err(TraceError::NonMonotonicLogicalTime)
        );
        assert_eq!(
            SemanticFrame::validate_sequence(&[frame(0, 2), frame(80, 2)]),
            Err(TraceError::NonMonotonicRenderFrame)
        );
    }

    #[test]
    fn reconnect_segment_may_restart_logical_time_explicitly() {
        let before = frame(800, 1);
        let after = frame(0, 2).with_clock_segment(1);
        assert!(SemanticFrame::validate_sequence(&[before, after]).is_ok());
    }

    #[test]
    fn duplicate_component_identity_fails_closed() {
        let player = ComponentTrace::local_player(
            true,
            PlayerTrace {
                world_x: 0,
                world_y: 0,
                action: PlayerAction::Stand,
                animation: None,
            },
        );
        let trace = frame(0, 1)
            .with_component(player.clone())
            .with_component(player);
        assert_eq!(
            SemanticFrame::validate_sequence(&[trace]),
            Err(TraceError::DuplicateComponent("world/player/self".into()))
        );
    }

    #[test]
    fn component_kind_and_state_must_agree() {
        let invalid = ComponentTrace {
            id: ComponentId::new("window/inventory").unwrap(),
            kind: ComponentKind::Window,
            visible: true,
            state: ComponentState::Player(PlayerTrace {
                world_x: 0,
                world_y: 0,
                action: PlayerAction::Stand,
                animation: None,
            }),
        };
        assert_eq!(
            SemanticFrame::validate_sequence(&[frame(0, 1).with_component(invalid)]),
            Err(TraceError::ComponentKindStateMismatch(
                "window/inventory".into()
            ))
        );
    }
}
