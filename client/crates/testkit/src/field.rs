//! Strongly typed semantic field accessors.

use std::{fmt, sync::Arc};

use crate::{ComponentId, ComponentState, FieldPath, PlayerAction, SemanticFrame, TraceLayer};

/// A typed field read failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldReadError {
    /// The selected component is absent.
    MissingComponent(ComponentId),
    /// The selected component does not carry the required field/state.
    MissingField,
}

type Reader<T> = dyn Fn(&SemanticFrame) -> Result<T, FieldReadError> + Send + Sync;

/// One compile-time typed field in a semantic frame.
pub struct Field<T> {
    path: FieldPath,
    layer: TraceLayer,
    component_id: Option<ComponentId>,
    reader: Arc<Reader<T>>,
}

impl<T> Clone for Field<T> {
    fn clone(&self) -> Self {
        Self {
            path: self.path.clone(),
            layer: self.layer,
            component_id: self.component_id.clone(),
            reader: Arc::clone(&self.reader),
        }
    }
}

impl<T> fmt::Debug for Field<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Field")
            .field("path", &self.path)
            .field("layer", &self.layer)
            .field("component_id", &self.component_id)
            .finish_non_exhaustive()
    }
}

impl<T> Field<T> {
    pub(crate) fn new(
        path: impl Into<String>,
        layer: TraceLayer,
        component_id: Option<ComponentId>,
        reader: impl Fn(&SemanticFrame) -> Result<T, FieldReadError> + Send + Sync + 'static,
    ) -> Self {
        Self {
            path: FieldPath::new(path),
            layer,
            component_id,
            reader: Arc::new(reader),
        }
    }

    /// Returns the stable semantic path.
    pub fn path(&self) -> &FieldPath {
        &self.path
    }

    /// Returns the layer which owns the field.
    pub const fn layer(&self) -> TraceLayer {
        self.layer
    }

    /// Returns the selected component identity, if any.
    pub fn component_id(&self) -> Option<&ComponentId> {
        self.component_id.as_ref()
    }

    /// Reads the field from one semantic frame.
    pub fn read(&self, frame: &SemanticFrame) -> Result<T, FieldReadError> {
        (self.reader)(frame)
    }
}

/// Typed local-player field selector.
#[derive(Clone, Debug)]
pub struct PlayerFields {
    id: ComponentId,
}

/// Selects the local player.
pub fn player() -> PlayerFields {
    PlayerFields {
        id: ComponentId::local_player(),
    }
}

/// Typed fields for one semantic node in an attached resolved UI tree.
#[derive(Clone, Debug)]
pub struct UiNodeFields {
    id: String,
}

/// Selects one resolved UI node by its exact `SemanticId`.
pub fn ui_node(id: impl Into<String>) -> UiNodeFields {
    UiNodeFields { id: id.into() }
}

impl UiNodeFields {
    fn field<T>(
        &self,
        suffix: &str,
        read: impl Fn(&crate::UiRenderNode) -> Option<T> + Send + Sync + 'static,
    ) -> Field<T>
    where
        T: 'static,
    {
        let id = self.id.clone();
        Field::new(
            format!("ui.{}.{}", id, suffix),
            TraceLayer::ResolvedPaint,
            None,
            move |frame| {
                let tree = frame.ui_tree().ok_or(FieldReadError::MissingField)?;
                let node = tree
                    .nodes
                    .iter()
                    .find(|node| node.id == id)
                    .ok_or(FieldReadError::MissingField)?;
                read(node).ok_or(FieldReadError::MissingField)
            },
        )
    }

    pub fn visible(&self) -> Field<bool> {
        self.field("visible", |node| Some(node.visible))
    }

    pub fn rect(&self) -> Field<String> {
        self.field("rect", |node| node.rect.map(crate::LogicalRect::display))
    }

    pub fn parent_id(&self) -> Field<String> {
        self.field("parent_id", |node| node.parent_id.clone())
    }

    pub fn paint_signature(&self) -> Field<String> {
        self.field("paint", |node| serde_json::to_string(&node.paint).ok())
    }

    pub fn component_signature(&self) -> Field<String> {
        self.field("components", |node| {
            serde_json::to_string(&node.components).ok()
        })
    }

    pub fn interaction(&self) -> Field<String> {
        self.field("interaction", |node| node.interaction.clone())
    }
}

/// Typed coverage fields for an attached resolved UI tree.
#[derive(Clone, Copy, Debug, Default)]
pub struct UiCoverageFields;

pub const fn ui_coverage() -> UiCoverageFields {
    UiCoverageFields
}

impl UiCoverageFields {
    fn field(
        self,
        suffix: &str,
        read: impl Fn(&crate::UiTraceCoverage) -> usize + Send + Sync + 'static,
    ) -> Field<usize> {
        Field::new(
            format!("ui.coverage.{suffix}"),
            TraceLayer::ResolvedPaint,
            None,
            move |frame| {
                frame
                    .ui_tree()
                    .map(|tree| read(&tree.coverage))
                    .ok_or(FieldReadError::MissingField)
            },
        )
    }

    pub fn unobserved_layout_nodes(self) -> Field<usize> {
        self.field("unobserved_layout_nodes", |value| {
            value.unobserved_layout_nodes
        })
    }

    pub fn unobserved_paint_nodes(self) -> Field<usize> {
        self.field("unobserved_paint_nodes", |value| {
            value.unobserved_paint_nodes
        })
    }

    pub fn unobserved_interaction_nodes(self) -> Field<usize> {
        self.field("unobserved_interaction_nodes", |value| {
            value.unobserved_interaction_nodes
        })
    }

    pub fn ownership_issues(self) -> Field<usize> {
        self.field("ownership_issues", |value| value.ownership_issues.len())
    }
}

impl PlayerFields {
    fn field<T>(
        &self,
        suffix: &str,
        layer: TraceLayer,
        read: impl Fn(&crate::PlayerTrace) -> Option<T> + Send + Sync + 'static,
    ) -> Field<T>
    where
        T: 'static,
    {
        let id = self.id.clone();
        let reader_id = id.clone();
        Field::new(
            format!("{}.{}", id.as_str(), suffix),
            layer,
            Some(id),
            move |frame| {
                let component = frame
                    .component(&reader_id)
                    .ok_or_else(|| FieldReadError::MissingComponent(reader_id.clone()))?;
                let ComponentState::Player(player) = &component.state else {
                    return Err(FieldReadError::MissingField);
                };
                read(player).ok_or(FieldReadError::MissingField)
            },
        )
    }

    /// Whether the player component is visible in the render plan.
    pub fn visible(&self) -> Field<bool> {
        let id = self.id.clone();
        let reader_id = id.clone();
        Field::new(
            format!("{}.visible", id.as_str()),
            TraceLayer::RenderPlan,
            Some(id),
            move |frame| {
                frame
                    .component(&reader_id)
                    .map(|component| component.visible)
                    .ok_or_else(|| FieldReadError::MissingComponent(reader_id.clone()))
            },
        )
    }

    /// Player world X in client domain state.
    pub fn world_x(&self) -> Field<i64> {
        self.field("position.x", TraceLayer::ClientDomain, |player| {
            Some(player.world_x)
        })
    }

    /// Player world Y in client domain state.
    pub fn world_y(&self) -> Field<i64> {
        self.field("position.y", TraceLayer::ClientDomain, |player| {
            Some(player.world_y)
        })
    }

    /// Semantic action chosen by the render plan.
    pub fn action(&self) -> Field<PlayerAction> {
        self.field("animation.action", TraceLayer::RenderPlan, |player| {
            Some(player.action.clone())
        })
    }

    /// Animation frame requested by logical-time selection.
    pub fn requested_frame(&self) -> Field<i64> {
        self.field(
            "animation.requested_frame",
            TraceLayer::RenderPlan,
            |player| {
                player
                    .animation
                    .as_ref()
                    .map(|animation| animation.requested_frame)
            },
        )
    }

    /// Animation frame actually submitted to the painter.
    pub fn displayed_frame(&self) -> Field<i64> {
        self.field(
            "animation.displayed_frame",
            TraceLayer::ResolvedPaint,
            |player| {
                player
                    .animation
                    .as_ref()
                    .and_then(|animation| animation.displayed_frame)
            },
        )
    }
}

/// Typed fields for one transient skill effect.
#[derive(Clone, Debug)]
pub struct EffectFields {
    id: ComponentId,
}

/// Selects a transient effect by its stable skill id.
pub fn effect(skill_id: &str) -> Result<EffectFields, crate::TraceError> {
    Ok(EffectFields {
        id: ComponentId::effect(skill_id)?,
    })
}

/// Selects one concrete server-authored effect stage.
pub fn effect_instance(
    cast_id: &str,
    geometry_phase: u16,
    stage: xlqy_core::SkillVisualStage,
) -> Result<EffectFields, crate::TraceError> {
    Ok(EffectFields {
        id: ComponentId::effect_instance(cast_id, geometry_phase, stage)?,
    })
}

impl EffectFields {
    fn field<T>(
        &self,
        suffix: &str,
        layer: TraceLayer,
        read: impl Fn(&crate::EffectTrace) -> Option<T> + Send + Sync + 'static,
    ) -> Field<T>
    where
        T: 'static,
    {
        let id = self.id.clone();
        let reader_id = id.clone();
        Field::new(
            format!("{}.{}", id.as_str(), suffix),
            layer,
            Some(id),
            move |frame| {
                let component = frame
                    .component(&reader_id)
                    .ok_or_else(|| FieldReadError::MissingComponent(reader_id.clone()))?;
                let ComponentState::Effect(effect) = &component.state else {
                    return Err(FieldReadError::MissingField);
                };
                read(effect).ok_or(FieldReadError::MissingField)
            },
        )
    }

    /// Logical phase relative to effect creation.
    pub fn phase_ms(&self) -> Field<u64> {
        self.field("animation.phase_ms", TraceLayer::RenderPlan, |effect| {
            Some(effect.phase_ms)
        })
    }

    /// Server-authored cast identity.
    pub fn cast_id(&self) -> Field<String> {
        self.field("cast_id", TraceLayer::ClientDomain, |effect| {
            Some(effect.cast_id.clone())
        })
    }

    /// Concrete source geometry phase.
    pub fn geometry_phase(&self) -> Field<u16> {
        self.field("geometry_phase", TraceLayer::ClientDomain, |effect| {
            Some(effect.geometry_phase)
        })
    }

    /// Source cast/fly/explode stage.
    pub fn stage(&self) -> Field<xlqy_core::SkillVisualStage> {
        self.field("stage", TraceLayer::RenderPlan, |effect| Some(effect.stage))
    }

    /// Finite or authoritative-retirement playback rule.
    pub fn playback(&self) -> Field<xlqy_core::SkillVisualPlayback> {
        self.field("playback", TraceLayer::RenderPlan, |effect| {
            Some(effect.playback)
        })
    }

    /// Requested frame chosen by production animation timing.
    pub fn requested_frame(&self) -> Field<usize> {
        self.field(
            "animation.requested_frame",
            TraceLayer::RenderPlan,
            |effect| Some(effect.requested_frame),
        )
    }

    /// Whether the requested frame is exactly the pure clip-time selection.
    pub fn selection_matches_clip_time(&self) -> Field<bool> {
        self.field(
            "animation.selection_matches_clip_time",
            TraceLayer::RenderPlan,
            |effect| {
                Some(matches!(
                    xlqy_core::select_frame(
                        effect.phase_ms,
                        effect.frame_count,
                        effect.frame_ms,
                        match effect.playback {
                            xlqy_core::SkillVisualPlayback::Once => xlqy_core::Playback::Once,
                            xlqy_core::SkillVisualPlayback::LoopUntilRetired
                            | xlqy_core::SkillVisualPlayback::LoopWhileStatusActive
                            | xlqy_core::SkillVisualPlayback::LoopUntilExpired => {
                                xlqy_core::Playback::Loop
                            }
                        },
                    ),
                    xlqy_core::FrameSelection::Active { frame, .. }
                        if frame == effect.requested_frame
                ))
            },
        )
    }

    /// Loader state of the requested image.
    pub fn requested_asset_state(&self) -> Field<xlqy_core::AssetLoadState> {
        self.field(
            "asset.requested_state",
            TraceLayer::ResolvedPaint,
            |effect| Some(effect.requested_asset_state),
        )
    }

    /// Whether displayed frame and fallback agree with the shared asset policy.
    pub fn resolution_matches_policy(&self) -> Field<bool> {
        self.field(
            "asset.resolution_matches_policy",
            TraceLayer::ResolvedPaint,
            |effect| {
                let expected = xlqy_core::resolve_one_shot_frame(
                    effect.requested_frame,
                    effect.requested_asset_state,
                );
                Some(
                    expected.displayed_frame == effect.displayed_frame
                        && expected.fallback == effect.fallback,
                )
            },
        )
    }
}

/// Typed state-provenance fields.
#[derive(Clone, Copy, Debug, Default)]
pub struct ProvenanceFields;

/// Selects state provenance.
pub const fn provenance() -> ProvenanceFields {
    ProvenanceFields
}

impl ProvenanceFields {
    /// Client typed-event application sequence.
    pub fn client_apply_sequence(self) -> Field<u64> {
        Field::new(
            "provenance.client_apply_sequence",
            TraceLayer::ClientDomain,
            None,
            |frame| Ok(frame.provenance().client_apply_sequence),
        )
    }

    /// Presentation-model revision.
    pub fn view_revision(self) -> Field<u64> {
        Field::new(
            "provenance.view_revision",
            TraceLayer::ViewState,
            None,
            |frame| Ok(frame.provenance().view_revision),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{logical_time_ms, AnimationTrace, ComponentTrace, EffectTrace, PlayerTrace};
    use xlqy_core::{AssetFallback, AssetLoadState};

    #[test]
    fn typed_player_fields_read_the_declared_layer() {
        let frame = SemanticFrame::new("movement/test", logical_time_ms(80), 1).with_component(
            ComponentTrace::local_player(
                true,
                PlayerTrace {
                    world_x: 120,
                    world_y: 80,
                    action: PlayerAction::Run,
                    animation: Some(AnimationTrace {
                        requested_frame: 1,
                        displayed_frame: Some(0),
                    }),
                },
            ),
        );
        assert_eq!(player().world_x().read(&frame), Ok(120));
        assert_eq!(player().action().read(&frame), Ok(PlayerAction::Run));
        assert_eq!(player().requested_frame().read(&frame), Ok(1));
        assert_eq!(player().displayed_frame().read(&frame), Ok(0));
        assert_eq!(
            player().displayed_frame().layer(),
            TraceLayer::ResolvedPaint
        );
    }

    #[test]
    fn absent_player_is_a_typed_read_failure() {
        let frame = SemanticFrame::new("movement/test", logical_time_ms(0), 1);
        assert!(matches!(
            player().action().read(&frame),
            Err(FieldReadError::MissingComponent(_))
        ));
    }

    #[test]
    fn effect_fields_validate_the_shared_timing_and_asset_policy() {
        let frame = SemanticFrame::new("combat/cast", logical_time_ms(120), 1).with_component(
            ComponentTrace::effect(
                true,
                EffectTrace {
                    cast_id: "cast-1".into(),
                    skill_id: "道家/符术/001".into(),
                    geometry_phase: 0,
                    stage: xlqy_core::SkillVisualStage::Explode,
                    playback: xlqy_core::SkillVisualPlayback::Once,
                    phase_ms: 120,
                    frame_ms: 120,
                    frame_count: 6,
                    requested_frame: 1,
                    displayed_frame: Some(1),
                    requested_asset_state: AssetLoadState::Ready,
                    fallback: None,
                },
            )
            .unwrap(),
        );
        let fields = effect("道家/符术/001").unwrap();
        assert_eq!(fields.selection_matches_clip_time().read(&frame), Ok(true));
        assert_eq!(fields.resolution_matches_policy().read(&frame), Ok(true));
    }

    #[test]
    fn effect_fields_reject_an_undeclared_pending_resolution() {
        let frame = SemanticFrame::new("combat/cast", logical_time_ms(0), 1).with_component(
            ComponentTrace::effect(
                true,
                EffectTrace {
                    cast_id: "cast-1".into(),
                    skill_id: "道家/符术/001".into(),
                    geometry_phase: 0,
                    stage: xlqy_core::SkillVisualStage::Explode,
                    playback: xlqy_core::SkillVisualPlayback::Once,
                    phase_ms: 0,
                    frame_ms: 120,
                    frame_count: 6,
                    requested_frame: 0,
                    displayed_frame: Some(0),
                    requested_asset_state: AssetLoadState::Pending,
                    fallback: Some(AssetFallback::PendingNoFrame),
                },
            )
            .unwrap(),
        );
        assert_eq!(
            effect("道家/符术/001")
                .unwrap()
                .resolution_matches_policy()
                .read(&frame),
            Ok(false)
        );
    }

    #[test]
    fn concrete_skill_stage_exposes_server_identity_and_looping_policy() {
        let trace = EffectTrace {
            cast_id: "cast-42".into(),
            skill_id: "道家/符术/001".into(),
            geometry_phase: 3,
            stage: xlqy_core::SkillVisualStage::Fly,
            playback: xlqy_core::SkillVisualPlayback::LoopUntilRetired,
            phase_ms: 500,
            frame_ms: 40,
            frame_count: 4,
            requested_frame: 0,
            displayed_frame: Some(0),
            requested_asset_state: AssetLoadState::Ready,
            fallback: None,
        };
        let frame = SemanticFrame::new("combat/lifecycle", logical_time_ms(500), 1)
            .with_component(ComponentTrace::effect_instance(true, trace).unwrap());
        let fields = effect_instance("cast-42", 3, xlqy_core::SkillVisualStage::Fly).unwrap();
        assert_eq!(fields.cast_id().read(&frame), Ok("cast-42".into()));
        assert_eq!(fields.geometry_phase().read(&frame), Ok(3));
        assert_eq!(
            fields.stage().read(&frame),
            Ok(xlqy_core::SkillVisualStage::Fly)
        );
        assert_eq!(
            fields.playback().read(&frame),
            Ok(xlqy_core::SkillVisualPlayback::LoopUntilRetired)
        );
        assert_eq!(fields.selection_matches_clip_time().read(&frame), Ok(true));
    }
}
