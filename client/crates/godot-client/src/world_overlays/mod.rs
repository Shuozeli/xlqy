//! Source-accurate world rendering rules shared with the Web/Desktop (`game_render`)
//! client: `KmObj::DrawName` nameplates & 5-tier `MonsterGrade` / PK colors,
//! `KmMpc::DrawMenpai` guild titles, `overlay_frame_top` per-sprite head anchors,
//! `remote_action` + `OneShotClips` + `PoseClock` animation state machines,
//! `CorpseFadeTracker` (`尸体=0`), `KmMapDraw::InsertObj` (`KmQuad::Compare`)
//! painter ordering, `KmHurtEffect` bitmap hurt/EXP digits, `KmMpc::DrawChat`
//! overhead speech bubbles, and `SkillVisualDeclaration` parsing.

mod bubbles;
mod corpse;
mod hurt;
mod labels;
mod map_plan;
mod one_shot;
mod painter;
mod pose;
mod skill_art;
mod stages;

pub use bubbles::{bubble_world_y, OverheadChatState, BUBBLE_DURATION_SECONDS};
pub use corpse::{CorpseFadeTracker, CorpsePresentation};
pub use hurt::{
    all_hurt_digit_paths, damage_kind, glyph_path, hurt_layout, hurt_motion, magnify, HurtFloater,
    HurtGlyph, HurtOwner, HurtState, ABOVE_FRAME_TOP, ACTOR_DAMAGE, DAMAGE_MAGNIFY, DIGIT_SIZE,
    DIGIT_SPACING, EXPERIENCE, EXP_LABEL_SIZE, EXP_MAGNIFY, HURT_LIFETIME_SECONDS, LOCAL_DAMAGE,
    MIN_EXPERIENCE, ONE_POINT,
};
pub use labels::{
    actor_name_visible, actor_overlay_visibility, class_color, entity_label, guild_label,
    name_color, pet_transmog_tag, player_color, player_label, rgb8, source_life_color,
    transmog_tag_color,
};
pub use map_plan::{plan_map_presentation, MapPresentationPlan};
pub use one_shot::{attack_clip, OneShotClips};
pub use painter::{
    layer_effects_into_order, scene_object_quad, source_painter_order, source_quad_at,
    source_quad_compare, DrawableKind, EffectOwnerLayer, OrderedItem, SourceQuad, WorldDrawable,
};
pub use pose::{
    clip_timing, first_frame_offset_y, is_looping_locomotion, local_action, loop_frame,
    overlay_frame_top, remote_action_select, remote_pose, source_actor_action_frame,
    source_actor_action_frame_held, ActorStateClock, LocalPoseInput, PoseClock, PoseSource,
    MAGIC_ACTION,
};
pub use skill_art::{SkillArt, SkillArtManifest, SkillArtStage};
pub use stages::{
    attached_effect, cast_gather_effect, effect_quad, skill_stage_name, skill_visual_declaration,
    stage_rows_with_direction,
};

#[cfg(test)]
mod tests;
