//! Bevy-native world renderer: maps, actors, overlays, motion, and VFX.

mod action_frame;
mod actor_frame_intent;
pub mod actors;
mod assistant_observation;
mod frame_fallback;
mod frame_schedule;
pub mod hurt_numbers;
pub(crate) mod local_swing;
pub mod selection_highlight;
mod server_prompt_observation;
mod sprite_crop_observation;
pub(crate) use frame_schedule::WorldFrameSet;
use action_frame::*;
pub mod input;
pub mod map;
mod preload;
pub(crate) mod scene_order;
pub mod sprite;
pub mod title_shader;
pub mod vfx;
pub(crate) mod weather;
pub(crate) mod world_sync;

/// Convert one exported skill stage declaration into its typed geometry.
pub(crate) fn skill_stage_geometry(stage: &serde_json::Value) -> vfx::StageGeometry {
    let quad_offsets = stage["quad_offsets"]
        .as_array()
        .filter(|offsets| offsets.len() == 4)
        .and_then(|offsets| {
            let mut out = [[0i64; 2]; 4];
            for (slot, offset) in out.iter_mut().zip(offsets) {
                *slot = [offset[0].as_i64()?, offset[1].as_i64()?];
            }
            Some(out)
        });
    vfx::StageGeometry {
        width: stage["w"].as_f64(),
        height: stage["h"].as_f64(),
        center_x: stage["cx"].as_f64(),
        center_y: stage["cy"].as_f64(),
        directions: stage["directions"].as_u64(),
        frames_per_direction: stage["frames_per_direction"].as_u64(),
        quad_offsets,
    }
}

use bevy::{prelude::*, ui::ComputedStackIndex};
use std::collections::{HashMap, HashSet, VecDeque};
use xlqy_testkit::{
    LogicalRect, UiComponentObservation, UiImageMode, UiNodeKind, UiRenderNode, UiRenderTree,
    UiTraceCoverage, UiTraceCoverageGap, UiTraceOwnershipIssue,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PreparationActorFrame {
    pub action_name: String,
    pub frame: usize,
    pub phase: &'static str,
}

#[derive(serde::Serialize)]
struct TeamMemberObservation<'a> {
    name: &'a str,
    is_leader: bool,
}

pub(super) fn preparation_actor_frame(
    sprite: Option<&crate::ui::Sprite>,
    preparation: &mut crate::preparation_lifecycle::CastPreparation,
    now_ms: u64,
) -> Option<PreparationActorFrame> {
    let sprite = sprite?;
    let desired = preparation.actor_animation.action_name();
    let cast_action = desired
        .and_then(|name| sprite.actions.iter().find(|action| action.name == name))
        .or_else(|| sprite.actions.iter().find(|action| action.name == "法术"));
    if let Some(action) = cast_action {
        if let Some(frame) = preparation.actor_animation.frame(
            now_ms,
            action.frames.max(1) as usize,
            action.frame_ms.max(40) as u64,
        ) {
            return Some(PreparationActorFrame {
                action_name: action.name.clone(),
                frame: frame.frame,
                phase: frame.phase,
            });
        }
    }

    let active = preparation.active.as_ref()?;
    let action_name = active.actor_action.clone();
    let started_at_ms = active.started_at_ms;
    let action = sprite
        .actions
        .iter()
        .find(|action| action.name == action_name)?;
    let elapsed_ms = now_ms.saturating_sub(started_at_ms);
    let selected = xlqy_core::select_frame(
        elapsed_ms,
        action.frames.max(1) as usize,
        action.frame_ms.max(40) as u64,
        xlqy_core::Playback::Loop,
    );
    let xlqy_core::FrameSelection::Active { frame, .. } = selected else {
        return None;
    };
    Some(PreparationActorFrame {
        action_name,
        frame,
        phase: "resource-loop",
    })
}

pub struct GameRenderPlugin;

#[derive(bevy::ecs::system::SystemParam)]
struct UiComponentObservationParams<'w, 's> {
    ui_nodes: Query<'w, 's, &'static Node>,
    texts: Query<
        'w,
        's,
        (
            &'static Text,
            Option<&'static TextFont>,
            Option<&'static TextColor>,
            Option<&'static bevy::text::TextLayoutInfo>,
        ),
    >,
    image_nodes: Query<'w, 's, &'static ImageNode>,
    backgrounds: Query<'w, 's, &'static BackgroundColor>,
    borders: Query<'w, 's, &'static BorderColor>,
    buttons: Query<'w, 's, (), With<Button>>,
    interactions: Query<'w, 's, &'static Interaction>,
    pickables: Query<'w, 's, &'static Pickable>,
    disabled_interactions: Query<'w, 's, (), With<bevy::ui::InteractionDisabled>>,
    asset_server: Res<'w, AssetServer>,
    image_assets: Res<'w, Assets<Image>>,
    input_focus: Option<Res<'w, bevy::input_focus::InputFocus>>,
    vending_sign_hover: Res<'w, input::VendingSignHover>,
    screen_fade: Res<'w, crate::screen_ui::fade::ScreenFadeState>,
}

impl Plugin for GameRenderPlugin {
    fn build(&self, app: &mut App) {
        frame_schedule::configure(app);
        app.init_resource::<WorldVisualRegistry>()
            .init_resource::<world_sync::SceneObjectIndex>()
            .init_resource::<input::VendingSignHover>()
            .init_resource::<input::GameplayKeys>();
        app.init_resource::<input::HeldRun>().add_plugins((
            preload::PreloadPlugin,
            weather::WeatherPlugin,
            sprite::compositing::CompositingPlugin,
            title_shader::TitleShaderPlugin,
        ));
        app.init_resource::<vfx::ClickMarker>()
            .init_resource::<map::MapObjectAnimation>();
        app.add_systems(
            Update,
            (
                input::keyboard_actions,
                input::vending_sign_hover,
                input::world_pointer,
                input::follow_held_pointer,
                vfx::retire_click_markers,
                advance_actor_action.in_set(WorldFrameSet::ActorAction),
                vfx::advance_vfx,
                map::advance_object_animation,
                world_sync::sync_world_visuals.in_set(WorldFrameSet::Projection),
            )
                .chain(),
        );
        // A rendering observation: it runs after text, layout, clipping and
        // stacking resolve (unordered it reported 0×0 rectangles after a
        // screen-tree rebuild), and only on pages that read it.
        app.add_systems(
            PostUpdate,
            publish_render_report
                .run_if(crate::runtime::inbox::render_report_requested)
                .after(bevy::ui::UiSystems::PostLayout)
                .after(bevy::ui::UiSystems::Stack),
        );
    }
}

fn publish_render_report(
    world_visuals: Query<&WorldVisualKey, With<WorldVisual>>,
    world_sprites: Query<
        (
            &WorldVisualKey,
            &Sprite,
            Option<&actor_frame_intent::ActorFrameIntent>,
        ),
        With<WorldVisual>,
    >,
    semantics: Query<(
        Entity,
        &crate::game_ui::semantics::SemanticId,
        Option<&ComputedNode>,
        Option<&UiGlobalTransform>,
        Option<&CalculatedClip>,
        Option<&ComputedStackIndex>,
        Option<&ChildOf>,
        Option<&InheritedVisibility>,
        Option<&Visibility>,
        Option<&crate::game_ui::semantics::UiLayer>,
        Option<&ZIndex>,
        Option<&crate::game_ui::trace::UiTraceMetadata>,
    )>,
    all_ui_nodes: Query<
        (
            Entity,
            Option<&crate::game_ui::semantics::SemanticId>,
            Option<&Text>,
            Option<&ImageNode>,
            Option<&Button>,
            Option<&BackgroundColor>,
            Option<&BorderColor>,
            Option<&crate::game_ui::trace::TraceOwnedBy>,
            Option<&ChildOf>,
        ),
        With<Node>,
    >,
    observed: UiComponentObservationParams,
    parents: Query<&ChildOf>,
    layers: Query<&crate::game_ui::semantics::UiLayer>,
    walker: Res<crate::Walker>,
    vfx: Res<crate::Vfx>,
    preparation: Res<crate::preparation_lifecycle::CastPreparation>,
    overlay_debug: Res<crate::ActorOverlayDebug>,
    timeline: Res<crate::clock::RenderTimeline>,
    grid: Res<crate::MapGrid>,
    ui_model: Res<crate::ui::UiRes>,
    screen_trace: Res<crate::screen_ui::ScreenUiTrace>,
    dialogue_state: Res<crate::screen_ui::dialogue::DialogueState>,
) {
    let ui_nodes = &observed.ui_nodes;
    let texts = &observed.texts;
    let image_nodes = &observed.image_nodes;
    let backgrounds = &observed.backgrounds;
    let borders = &observed.borders;
    let buttons = &observed.buttons;
    let interactions = &observed.interactions;
    let pickables = &observed.pickables;
    let disabled_interactions = &observed.disabled_interactions;
    let asset_server = &observed.asset_server;
    let image_assets = &observed.image_assets;
    let input_focus = &observed.input_focus;
    let vending_sign_hover = &observed.vending_sign_hover;
    let screen_fade = &observed.screen_fade;
    let world = crate::FBS_WORLD.lock().unwrap().clone().unwrap_or_default();
    let mut semantic_ids = semantics
        .iter()
        .map(|(_, id, ..)| id.0.as_str())
        .collect::<Vec<_>>();
    semantic_ids.sort_unstable();
    let mut ui_layers = layers.iter().map(|layer| layer.0).collect::<Vec<_>>();
    ui_layers.sort_unstable();
    let mut ui_layout = semantics
        .iter()
        .filter_map(|(_, id, node, _, _, _, _, visibility, _, _, _, _)| {
            let node = node?;
            Some(serde_json::json!({
                "id": id.0,
                "size": [node.size().x, node.size().y],
                "visible": visibility.is_none_or(|value| value.get()),
            }))
        })
        .collect::<Vec<_>>();
    ui_layout.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    let semantic_by_entity = semantics
        .iter()
        .map(|(entity, id, ..)| (entity, id.0.clone()))
        .collect::<HashMap<_, _>>();
    let semantic_id_set = semantic_by_entity
        .values()
        .map(String::as_str)
        .collect::<HashSet<_>>();
    let semantic_parent = |parent: Option<&ChildOf>| {
        let mut current = parent.map(ChildOf::parent);
        while let Some(entity) = current {
            if let Some(id) = semantic_by_entity.get(&entity) {
                return Some(id.clone());
            }
            current = parents.get(entity).ok().map(ChildOf::parent);
        }
        None
    };
    let mut coverage_gaps =
        std::collections::BTreeMap::<Option<String>, (usize, usize, usize)>::new();
    let mut ownership_issues =
        std::collections::BTreeMap::<(String, Option<String>, String, String), usize>::new();
    let mut coverage = UiTraceCoverage {
        total_ui_nodes: all_ui_nodes.iter().count(),
        semantic_nodes: semantics.iter().count(),
        metadata_nodes: semantics
            .iter()
            .filter(|(_, _, _, _, _, _, _, _, _, _, _, metadata)| metadata.is_some())
            .count(),
        ..default()
    };
    for (_, semantic_id, text, image, button, background, border, ownership, parent) in
        &all_ui_nodes
    {
        if semantic_id.is_some() {
            if let Some(ownership) = ownership {
                *ownership_issues
                    .entry((
                        ownership.owner_id.clone(),
                        semantic_parent(parent),
                        ownership.role.as_str().into(),
                        "owned node must not carry its own SemanticId".into(),
                    ))
                    .or_default() += 1;
            }
            continue;
        }
        let ancestor = semantic_parent(parent);
        let paints = text.is_some() || image.is_some() || background.is_some() || border.is_some();
        let paint_nodes = usize::from(paints);
        let interaction_nodes = usize::from(button.is_some());
        if let Some(ownership) = ownership {
            let role = ownership.role.as_str();
            let reason = if !semantic_id_set.contains(ownership.owner_id.as_str()) {
                Some("owner semantic id does not exist")
            } else if ancestor.as_deref() != Some(ownership.owner_id.as_str()) {
                Some("owner is not the nearest semantic ancestor")
            } else if button.is_some() {
                Some("interactive node requires its own SemanticId")
            } else {
                match ownership.role {
                    crate::game_ui::trace::TraceOwnedRole::Label
                        if text.is_none() || image.is_some() =>
                    {
                        Some("label role requires Text and forbids ImageNode")
                    }
                    crate::game_ui::trace::TraceOwnedRole::Icon
                        if image.is_none() || text.is_some() =>
                    {
                        Some("icon role requires ImageNode and forbids Text")
                    }
                    _ => None,
                }
            };
            if let Some(reason) = reason {
                *ownership_issues
                    .entry((
                        ownership.owner_id.clone(),
                        ancestor.clone(),
                        role.into(),
                        reason.into(),
                    ))
                    .or_default() += 1;
            } else {
                coverage.owned_nodes += 1;
                coverage.owned_layout_nodes += 1;
                coverage.owned_paint_nodes += paint_nodes;
                continue;
            }
        }
        coverage.unobserved_layout_nodes += 1;
        coverage.unobserved_paint_nodes += paint_nodes;
        coverage.unobserved_interaction_nodes += interaction_nodes;
        let gap = coverage_gaps.entry(ancestor).or_default();
        gap.0 += 1;
        gap.1 += paint_nodes;
        gap.2 += interaction_nodes;
    }
    coverage.gaps = coverage_gaps
        .into_iter()
        .map(
            |(nearest_semantic_ancestor, (layout_nodes, paint_nodes, interaction_nodes))| {
                UiTraceCoverageGap {
                    nearest_semantic_ancestor,
                    layout_nodes,
                    paint_nodes,
                    interaction_nodes,
                }
            },
        )
        .collect();
    coverage.ownership_issues = ownership_issues
        .into_iter()
        .map(
            |((owner_id, nearest_semantic_ancestor, role, reason), count)| UiTraceOwnershipIssue {
                owner_id,
                nearest_semantic_ancestor,
                role,
                reason,
                count,
            },
        )
        .collect();
    let root_geometry =
        semantics
            .iter()
            .find_map(|(_, id, node, transform, _, _, _, _, _, _, _, _)| {
                if id.0 != "ui.root" {
                    return None;
                }
                let node = node?;
                let transform = transform?;
                let (scale, _, center) = transform.to_scale_angle_translation();
                let logical_size = node.size() * node.inverse_scale_factor;
                let scale = scale.x.abs().max(0.01);
                Some((center - logical_size * scale * 0.5, scale))
            });
    let (root_origin, root_scale) = root_geometry.unwrap_or((Vec2::ZERO, 1.0));
    let logical_rect = |node: &ComputedNode, transform: &UiGlobalTransform| {
        let (_, _, center) = transform.to_scale_angle_translation();
        let size = node.size() * node.inverse_scale_factor;
        let logical_center = (center - root_origin) / root_scale;
        let min = logical_center - size * 0.5;
        LogicalRect::from_f32(min.x, min.y, size.x, size.y)
    };
    let clip_rect = |clip: &CalculatedClip| {
        let min = (clip.clip.min - root_origin) / root_scale;
        let size = clip.clip.size() / root_scale;
        LogicalRect::from_f32(min.x, min.y, size.x, size.y)
    };
    let color = |value: Color| {
        let value = value.to_srgba();
        let byte = |channel: f32| (channel.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!(
            "#{:02x}{:02x}{:02x}{:02x}",
            byte(value.red),
            byte(value.green),
            byte(value.blue),
            byte(value.alpha)
        )
    };
    let font_source = |font: &bevy::text::FontSource| match font {
        bevy::text::FontSource::Handle(handle) => asset_server
            .get_path(handle.id())
            .map(|path| path.to_string())
            .unwrap_or_else(|| "embedded-handle".into()),
        bevy::text::FontSource::Family(value) => format!("family:{value}"),
        value => format!("{value:?}"),
    };
    let font_size = |size: FontSize| match size {
        FontSize::Px(value) => format!("px:{:.2}", value),
        FontSize::Vw(value) => format!("vw:{:.2}", value),
        FontSize::Vh(value) => format!("vh:{:.2}", value),
        FontSize::VMin(value) => format!("vmin:{:.2}", value),
        FontSize::VMax(value) => format!("vmax:{:.2}", value),
        FontSize::Rem(value) => format!("rem:{:.2}", value),
    };
    let owned_labels = all_ui_nodes
        .iter()
        .filter_map(|(entity, _, text, _, _, _, _, ownership, _)| {
            let ownership = ownership?;
            (text.is_some() && ownership.role == crate::game_ui::trace::TraceOwnedRole::Label)
                .then(|| (ownership.owner_id.clone(), entity))
        })
        .collect::<HashMap<_, _>>();
    let component_observation = |entity: Entity| {
        let mut observation = UiComponentObservation::default();
        let val = |value: Val| format!("{value:?}");
        let ui_rect = |value: UiRect| {
            [
                val(value.top),
                val(value.right),
                val(value.bottom),
                val(value.left),
            ]
        };
        if let Ok(node) = ui_nodes.get(entity) {
            observation.node_present = true;
            observation.display = Some(format!("{:?}", node.display));
            observation.position_type = Some(format!("{:?}", node.position_type));
            observation.overflow_x = Some(format!("{:?}", node.overflow.x));
            observation.overflow_y = Some(format!("{:?}", node.overflow.y));
            observation.flex_direction = Some(format!("{:?}", node.flex_direction));
            observation.flex_wrap = Some(format!("{:?}", node.flex_wrap));
            observation.align_items = Some(format!("{:?}", node.align_items));
            observation.justify_content = Some(format!("{:?}", node.justify_content));
            observation.width = Some(val(node.width));
            observation.height = Some(val(node.height));
            observation.min_width = Some(val(node.min_width));
            observation.min_height = Some(val(node.min_height));
            observation.max_width = Some(val(node.max_width));
            observation.max_height = Some(val(node.max_height));
            observation.margin = Some(ui_rect(node.margin));
            observation.padding = Some(ui_rect(node.padding));
            observation.border_width = Some(ui_rect(node.border));
            observation.row_gap = Some(val(node.row_gap));
            observation.column_gap = Some(val(node.column_gap));
        }
        let text_entity = texts.contains(entity).then_some(entity).or_else(|| {
            semantic_by_entity
                .get(&entity)
                .and_then(|id| owned_labels.get(id))
                .copied()
        });
        if let Some((text, font, text_color, layout)) =
            text_entity.and_then(|entity| texts.get(entity).ok())
        {
            observation.text_present = true;
            observation.text_value = Some(text.0.clone());
            if let Some(font) = font {
                observation.font_source = Some(font_source(&font.font));
                observation.font_size = Some(font_size(font.font_size));
            }
            observation.text_layout_size = layout.map(|value| {
                [
                    (value.size.x / value.scale_factor * 100.0).round() as i32,
                    (value.size.y / value.scale_factor * 100.0).round() as i32,
                ]
            });
            observation.text_color = text_color.map(|value| color(value.0));
        }
        if let Ok(image) = image_nodes.get(entity) {
            observation.image_present = true;
            observation.image_path = asset_server
                .get_path(image.image.id())
                .map(|path| path.to_string());
            observation.image_mode = Some(match image.image_mode {
                NodeImageMode::Auto => UiImageMode::Exact,
                NodeImageMode::Stretch => UiImageMode::Stretch,
                NodeImageMode::Sliced(_) => UiImageMode::NineSlice,
                NodeImageMode::Tiled { .. } => UiImageMode::Tiled,
            });
            observation.image_tint = Some(color(image.color));
            observation.image_source_rect = image.rect.map(|rect| {
                LogicalRect::from_f32(rect.min.x, rect.min.y, rect.width(), rect.height())
            });
            observation.image_flip_x = Some(image.flip_x);
            observation.image_flip_y = Some(image.flip_y);
            observation.image_asset_state =
                Some(format!("{:?}", asset_server.load_state(image.image.id())));
            if let Some(asset) = image_assets.get(&image.image) {
                let size = asset.size();
                observation.image_decoded_size = Some([size.x, size.y]);
                observation.image_sampler = Some(format!("{:?}", asset.sampler));
            }
            observation.image_atlas_index = image.texture_atlas.as_ref().map(|atlas| atlas.index);
        }
        if let Ok(value) = backgrounds.get(entity) {
            observation.background_present = true;
            observation.background_color = Some(color(value.0));
        }
        if let Ok(value) = borders.get(entity) {
            observation.border_present = true;
            observation.border_colors = Some([
                color(value.top),
                color(value.right),
                color(value.bottom),
                color(value.left),
            ]);
        }
        observation.button_present = buttons.contains(entity);
        observation.interaction_state = interactions
            .get(entity)
            .ok()
            .map(|value| format!("{value:?}"));
        // Absence means Bevy's documented picking defaults. Keep explicit
        // presence separate from the effective behavior used by contracts.
        observation.pickable_blocks_lower = Some(true);
        observation.pickable_hoverable = Some(true);
        if let Ok(value) = pickables.get(entity) {
            observation.pickable_present = true;
            observation.pickable_blocks_lower = Some(value.should_block_lower);
            observation.pickable_hoverable = Some(value.is_hoverable);
        }
        observation.interaction_disabled = disabled_interactions.contains(entity);
        observation.focused = input_focus
            .as_deref()
            .and_then(bevy::input_focus::InputFocus::get)
            == Some(entity);
        observation
    };
    let mut ui_trace = UiRenderTree {
        logical_size: [800, 600],
        nodes: semantics
            .iter()
            .map(
                |(
                    entity,
                    id,
                    node,
                    transform,
                    clip,
                    stack,
                    parent,
                    view_visibility,
                    visibility,
                    layer,
                    z_index,
                    metadata,
                )| UiRenderNode {
                    id: id.0.clone(),
                    parent_id: semantic_parent(parent),
                    kind: metadata.map_or(UiNodeKind::Container, |value| value.kind),
                    rect: node
                        .zip(transform)
                        .map(|(node, transform)| logical_rect(node, transform)),
                    clip_rect: clip.map(clip_rect),
                    declared_z: layer
                        .map(|value| value.0)
                        .or_else(|| z_index.map(|value| value.0)),
                    computed_order: stack.map(|value| value.0),
                    trace_metadata_present: metadata.is_some(),
                    visible: visibility.is_none_or(|value| *value != Visibility::Hidden)
                        && view_visibility.is_none_or(|value| value.get()),
                    paint: metadata.map_or_else(Vec::new, |value| value.paint.clone()),
                    interaction: metadata.and_then(|value| value.interaction.clone()),
                    components: component_observation(entity),
                },
            )
            .collect(),
        coverage,
    };
    // Screen-space egui and the transitional Bevy window tree publish into one
    // renderer-neutral semantic trace. Their scopes must not overlap; the HUD
    // Bevy owner is removed before these nodes are appended.
    ui_trace.nodes.extend(screen_trace.0.nodes.iter().cloned());
    ui_trace.nodes.sort_by(|left, right| left.id.cmp(&right.id));
    semantic_ids.extend(screen_trace.0.nodes.iter().map(|node| node.id.as_str()));
    semantic_ids.sort_unstable();
    semantic_ids.dedup();
    let mut world_visual_keys = world_visuals
        .iter()
        .map(|key| key.0.as_str())
        .collect::<Vec<_>>();
    world_visual_keys.sort_unstable();
    let view = crate::ui::build_view(&ui_model.0, &world);
    let inventory_view = ui_trace
        .nodes
        .iter()
        .any(|node| node.id == "window.Inventory")
        .then(|| view.inventory.clone())
        .flatten();
    let inventory_diff = inventory_view.as_ref().map(|inventory| {
        xlqy_testkit::compare_ui_tree(
            &crate::game_ui::screens::inventory::reference_contract_for(inventory),
            &ui_trace.source_layout(),
            100,
        )
    });
    let inventory_declaration_coverage = inventory_view
        .as_ref()
        .map(|inventory| crate::game_ui::screens::inventory::declaration_coverage_for(inventory));
    let hud_diff = xlqy_testkit::compare_ui_tree(
        &crate::game_ui::screens::hud::reference_contract_for(&world),
        &ui_trace.source_layout(),
        100,
    );
    let character_geometry_diff = ui_trace
        .nodes
        .iter()
        .any(|node| node.id == "window.Character")
        .then(|| {
            xlqy_testkit::compare_source_geometry(
                &crate::screen_ui::character::source_geometry_contract(),
                &ui_trace.source_layout(),
                100,
            )
        });
    let actor_sprite_states = world_sprites
        .iter()
        .filter(|(key, _, _)| key.0.starts_with("actor.") && key.0.ends_with(".sprite"))
        .fold([0_u32; 4], |mut counts, (_, sprite, _)| {
            let index = match asset_server.load_state(sprite.image.id()) {
                bevy::asset::LoadState::Loaded => 0,
                bevy::asset::LoadState::Loading => 1,
                bevy::asset::LoadState::Failed(_) => 2,
                bevy::asset::LoadState::NotLoaded => 3,
            };
            counts[index] += 1;
            counts
        });
    let map_sprite_states = world_sprites
        .iter()
        .filter(|(key, _, _)| {
            key.0 == "map.full"
                || key.0.starts_with("map.tile.")
                || key.0.starts_with("map.ground.")
                || key.0.starts_with("map.scene.")
        })
        .fold([0_u32; 4], |mut counts, (_, sprite, _)| {
            let index = match asset_server.load_state(sprite.image.id()) {
                bevy::asset::LoadState::Loaded => 0,
                bevy::asset::LoadState::Loading => 1,
                bevy::asset::LoadState::Failed(_) => 2,
                bevy::asset::LoadState::NotLoaded => 3,
            };
            counts[index] += 1;
            counts
        });
    let map_background_states = world_sprites
        .iter()
        .filter(|(key, _, _)| key.0 == "map.full" || key.0.starts_with("map.tile."))
        .fold([0_u32; 4], |mut counts, (_, sprite, _)| {
            let index = match asset_server.load_state(sprite.image.id()) {
                bevy::asset::LoadState::Loaded => 0,
                bevy::asset::LoadState::Loading => 1,
                bevy::asset::LoadState::Failed(_) => 2,
                bevy::asset::LoadState::NotLoaded => 3,
            };
            counts[index] += 1;
            counts
        });
    let visible_map_objects = world_sprites
        .iter()
        .fold([0_u32; 2], |mut counts, (key, _, _)| {
            if key.0.starts_with("map.ground.") {
                counts[0] += 1;
            } else if key.0.starts_with("map.scene.") {
                counts[1] += 1;
            }
            counts
        });
    let sprite_observation = |key: &str| {
        world_sprites
            .iter()
            .find(|(candidate, _, _)| candidate.0 == key)
            .map(|(_, sprite, _)| {
                let path = asset_server
                    .get_path(sprite.image.id())
                    .map(|path| path.path().to_string_lossy().into_owned());
                let loaded = matches!(
                    asset_server.load_state(sprite.image.id()),
                    bevy::asset::LoadState::Loaded
                );
                (path, loaded)
            })
            .unwrap_or((None, false))
    };
    let entities = world
        .entities
        .iter()
        .map(|entity| {
            let (frame_url, loaded) =
                sprite_observation(&format!("actor.{}.sprite", entity.id));
            let observed_sprite = world_sprites.iter().find(|(key, _, _)|
                key.0 == format!("actor.{}.sprite", entity.id));
            let intent = observed_sprite.and_then(|(_, _, intent)| intent);
            let sprite_crop = observed_sprite
                .map(|(_, sprite, _)| sprite_crop_observation::observe(sprite, image_assets));
            let has_visual = entity.sprite.is_some() || !entity.item_icon.is_empty();
            let action = actors::remote_entity_action(entity);
            let displayed_life = overlay_debug.life(Some(&entity.id), entity.hp, entity.hp_max);
            let maximum = entity.hp_max.max(1);
            let overlay_top = actors::overlay_frame_top(
                Vec2::new(entity.x as f32, entity.y as f32),
                entity.sprite.as_ref(),
                entity.direction,
                // The drawn action (骑站/骑行 for a mounted rider, 打坐 while
                // vending): labels anchor to that action's rider frame.
                action,
            );
            let life_color = if displayed_life > entity.hp_max * 2 / 3 {
                "green"
            } else if displayed_life < entity.hp_max / 3 {
                "red"
            } else {
                "yellow"
            };
            serde_json::json!({
                "id": entity.id,
                "name": entity.name,
                "kind": entity.kind,
                "chr_file": entity.chr_file,
                "declared_frame_base": entity.sprite.as_ref().map(|sprite| sprite.frame_base.as_str()),
                "actor_class": if entity.boss_kind.is_boss() { "boss" } else if entity.kind == "enemy" { "monster" } else { entity.kind.as_str() },
                "interaction": match entity.interaction {
                    crate::ui::EntityInteraction::Talk => "talk",
                    crate::ui::EntityInteraction::PassiveAttack => "passive_attack",
                    crate::ui::EntityInteraction::ActiveAttack => "active_attack",
                    crate::ui::EntityInteraction::Item => "item",
                    crate::ui::EntityInteraction::Dig => "dig",
                    crate::ui::EntityInteraction::Gather => "gather",
                    crate::ui::EntityInteraction::Unspecified => "unspecified",
                },
                "monster_grade": format!("{:?}", entity.monster_grade).to_lowercase(),
                "boss_kind": if entity.boss_kind.is_boss() { "boss" } else { "not_boss" },
                "has_sprite": has_visual,
                "rendered_as": if has_visual && loaded { "sprite" } else { "dot" },
                "frame_url": intent
                    .and_then(|intent| intent.requested_url.as_ref())
                    .map(|url| url.trim_start_matches("http://").to_owned())
                    .or(frame_url.clone()),
                "texture_url": frame_url,
                "sprite_crop": sprite_crop,
                "render_intent": intent,
                "declared_action_frame_base": entity.sprite.as_ref().and_then(|sprite| {
                    sprite.actions.iter().find(|entry| Some(entry.name.as_str()) == action)
                        .map(|entry| entry.frame_base.as_str())
                }),
                "appearance_action": entity.appearance_action,
                "action": action,
                "state": entity.state,
                "item_definition_id": entity.item_definition_id,
                "item_icon": entity.item_icon,
                "name_label": actors::name_label_text(entity),
                "world_x": entity.x,
                "world_y": entity.y,
                "authoritative_world_x": entity.x,
                "authoritative_world_y": entity.y,
                "screen_x": entity.x as f32 - walker.camera.x,
                "screen_y": entity.y as f32 - walker.camera.y,
                "overlay_name_y": overlay_top - 20.0,
                "overlay_life_y": overlay_top - 8.0,
                "overlay_name_logical_y": 300.0 + overlay_top - 20.0 - walker.camera.y,
                "overlay_guild_logical_y": 300.0 + overlay_top - 32.0 - walker.camera.y,
                "overlay_life_logical_y": 300.0 + overlay_top - 8.0 - walker.camera.y,
                "overlay_life_rect": {
                    "x": 400.0 + entity.x as f32 - 24.0 - walker.camera.x,
                    "y": 300.0 + overlay_top - 8.0 - walker.camera.y,
                    "width": 48,
                    "height": 4,
                    "fill_height": 2,
                    "color": life_color,
                },
                "overlay_anchor": if has_visual { "source_first_frame" } else { "source_fallback_80" },
                "hp": displayed_life,
                "source_hp": entity.hp,
                "hp_max": entity.hp_max,
                "hp_frac": displayed_life as f64 / maximum as f64,
            })
        })
        .collect::<Vec<_>>();
    let vending_signs = world
        .entities
        .iter()
        .filter(|entity| entity.kind == "player" && entity.on_sale)
        .map(|entity| {
            let rect = actors::vending_sign_world_rect(
                Vec2::new(entity.x as f32, entity.y as f32),
                entity.sprite.as_ref(),
                entity.direction,
                Some("打坐"),
                actors::vending_sign_has_badge(
                    &entity.guild_name,
                    &entity.school,
                    &entity.active_title,
                ),
            );
            serde_json::json!({
                "entity_id": entity.id,
                "name": entity.name,
                "advertisement": entity.sale_ad,
                "hovered": vending_sign_hover.entity_id.as_deref() == Some(entity.id.as_str()),
                "text_color": if vending_sign_hover.entity_id.as_deref() == Some(entity.id.as_str()) { "yellow" } else { "green" },
                "logical_rect": {
                    "x": 400.0 + rect.min.x - walker.camera.x,
                    "y": 300.0 + rect.min.y - walker.camera.y,
                    "width": rect.width(),
                    "height": rect.height(),
                },
                "background_visible": world_visual_keys.contains(&format!("actor.{}.vending_sign", entity.id).as_str()),
                "text_visible": world_visual_keys.contains(&format!("actor.{}.vending_text", entity.id).as_str()),
            })
        })
        .collect::<Vec<_>>();
    let local_vending_sign = world.on_sale.then(|| {
        let direction = ((walker.facing.x.atan2(walker.facing.y) * -1.0
            / std::f32::consts::FRAC_PI_4)
            .round() as i64)
            .rem_euclid(8);
        let rect = actors::vending_sign_world_rect(
            walker.pos,
            world.char.sprite.as_ref(),
            direction,
            Some("打坐"),
            actors::vending_sign_has_badge(
                &world.char.guild_name,
                "",
                &world.char.active_title,
            ),
        );
        serde_json::json!({
            "entity_id": "player.local",
            "name": world.char.name,
            "advertisement": world.sale_ad,
            "hovered": false,
            "text_color": "green",
            "logical_rect": {
                "x": 400.0 + rect.min.x - walker.camera.x,
                "y": 300.0 + rect.min.y - walker.camera.y,
                "width": rect.width(),
                "height": rect.height(),
            },
            "background_visible": world_visual_keys.contains(&"actor.player.local.vending_sign"),
            "text_visible": world_visual_keys.contains(&"actor.player.local.vending_text"),
        })
    });
    let (player_frame_url, player_sprite_loaded) = sprite_observation("actor.player.local.sprite");
    let mounted = world.char.mount && world.char.mount_sprite.is_some();
    let player_descriptor = if mounted {
        world.char.mount_sprite.as_ref()
    } else {
        world.char.sprite.as_ref()
    };
    let now_ms = (timeline.now_seconds() * 1_000.0).round().max(0.0) as u64;
    let mut observed_preparation = preparation.as_ref().clone();
    let preparation_frame = preparation_actor_frame(
        world.char.sprite.as_ref(),
        &mut observed_preparation,
        now_ms,
    );
    let (player_action, player_pose_source) =
        actors::pose_clock::local_action(actors::pose_clock::LocalPoseInput {
            dead: world.char.dead,
            on_sale: world.on_sale,
            mounted,
            moving: walker.moving,
            preparation_action: preparation_frame
                .as_ref()
                .map(|frame| frame.action_name.as_str()),
            act: &walker.act,
        });
    let action_frame = match player_pose_source {
        actors::pose_clock::PoseSource::Preparation => {
            preparation_frame.as_ref().map(|frame| frame.frame)
        }
        actors::pose_clock::PoseSource::Act => {
            active_actor_action_frame(player_descriptor, &walker, timeline.now_seconds())
        }
        _ => None,
    };
    let player_direction = ((walker.facing.x.atan2(walker.facing.y) * -1.0
        / std::f32::consts::FRAC_PI_4)
        .round() as i64)
        .rem_euclid(8);
    let displayed_player_life = overlay_debug.life(None, world.char.life[0], world.char.life[1]);
    let player_overlay_top =
        actors::overlay_frame_top(walker.pos, player_descriptor, player_direction, Some(player_action));
    let motion = walker.server_motion.as_ref().map(|track| {
        serde_json::json!({
            "movement_id": track.movement_id(),
            "actor_id": track.actor_id(),
            "map_id": track.map_id(),
            "source": match track.source() {
                xlqy_core::MotionPlanSource::Manual => "manual",
                xlqy_core::MotionPlanSource::Assistant => "assistant",
                xlqy_core::MotionPlanSource::Scripted => "scripted",
            },
            "run_id": track.run_id(),
        })
    });
    let inventory_report = view.inventory.as_ref().map(|inventory| serde_json::json!({
        "bag_page": inventory.bag_page,
        "bag_pages": inventory.bag_pages,
        "gold": inventory.gold,
        "attributes": inventory.attributes,
        "equip": inventory.equip.iter().map(|cell| cell.item.as_ref().map(|item| serde_json::json!({
            "name": item.name, "icon": item.icon, "quantity": item.qty, "enchant": item.enchant,
        }))).collect::<Vec<_>>(),
        "bag": inventory.bag.iter().map(|cell| serde_json::json!({
            "index": cell.index,
            "item": cell.item.as_ref().map(|item| serde_json::json!({
                "name": item.name, "icon": item.icon, "quantity": item.qty, "enchant": item.enchant,
            })),
        })).collect::<Vec<_>>(),
    }));
    let storage_report = view.storage.as_ref().map(|storage| serde_json::json!({
        "player_gold": storage.player_gold,
        "store_gold": storage.store_gold,
        "slots": storage.slots.iter().map(|cell| serde_json::json!({
            "index": cell.index,
            "item": cell.item.as_ref().map(|item| serde_json::json!({
                "name": item.name, "icon": item.icon, "quantity": item.qty, "enchant": item.enchant,
            })),
        })).collect::<Vec<_>>(),
    }));
    let shop_report = view.shop.as_ref().map(|shop| {
        serde_json::json!({
            "shop_id": shop.shop_id,
            "kind": format!("{:?}", shop.kind),
            "npc_id": shop.npc_id,
            "npc_name": shop.npc_name,
            "item_gold": world.item_gold,
            "service": shop.service.map(|service| format!("{service:?}")),
            "items": shop.items.iter().map(|item| serde_json::json!({
                "item_id": item.item_id,
                "item_name": item.item_name,
                "icon": item.item.icon,
                "item_kind": format!("{:?}", item.item_kind),
                "unit_price": item.unit_price,
                "currency": format!("{:?}", item.currency),
                "stock": item.stock,
                "available": item.available,
                "hud_x": item.hud_x,
                "hud_y": item.hud_y,
            })).collect::<Vec<_>>(),
            "last_result": shop.last_result.as_ref().map(|result| serde_json::json!({
                "ok": result.ok,
                "reason": result.reason,
                "item_name": result.item_name,
                "quantity": result.quantity,
                "total_price": result.total_price,
                "item_gold": result.item_gold,
            })),
        })
    });
    let npc_search_report = ui_model
        .0
        .is_open(crate::ui::WindowId::NpcSearch)
        .then(|| crate::ui::project_npc_search(&ui_model.0, &grid.npc_placements))
        .map(|search| {
            serde_json::json!({
                "selected": search.selected,
                "scroll_start": search.scroll_start,
                "rows": search.rows.iter().map(|row| serde_json::json!({
                    "name": row.name,
                    "x": row.x,
                    "y": row.y,
                    "source_x": row.source_x,
                    "source_y": row.source_y,
                    "selected": row.selected,
                })).collect::<Vec<_>>(),
            })
        });
    let skill_report = |panel: &crate::ui::SkillPanelView| {
        serde_json::json!({
            "page": panel.page, "profession": panel.prof,
            "tabs": panel.tabs,
            "tab_points": panel.tab_points,
            "fight_points": panel.fight_pts,
            "life_points": panel.live_pts,
            "skills": panel.skills.iter().map(|skill| serde_json::json!({
                "skill_id": skill.skill_id,
                "name": skill.name,
                "level": skill.level,
                "max_level": skill.max_level,
                "learned": skill.learned,
                "is_life": skill.is_life,
                "can_advance": skill.can_advance,
                "cast_mana": skill.cast_mana,
                "cast_thew": skill.cast_thew,
                "cooldown": skill.cooldown,
            })).collect::<Vec<_>>(),
        })
    };
    let life_skill_report = |panel: &crate::ui::LifeSkillView| {
        serde_json::json!({
            "selected_operation": panel.selected_operation,
            "selected_recipe": panel.selected_recipe,
            "scroll_starts": panel.scroll_starts,
            "operations": panel.operations.iter().map(|operation| serde_json::json!({
                "action": operation.action,
                "label": operation.label,
                "selected": operation.selected,
            })).collect::<Vec<_>>(),
            "recipes": panel.recipes.iter().map(|recipe| serde_json::json!({
                "recipe": recipe.recipe,
                "output": recipe.output_item_name,
                "required_skill": recipe.required_skill,
                "required_skill_level": recipe.required_skill_level,
                "learned_skill_level": recipe.learned_skill_level,
                "available": recipe.available,
                "selected": recipe.selected,
                "requirements": recipe.requirements.iter().map(|requirement| serde_json::json!({
                    "item": requirement.item_name,
                    "required": requirement.required,
                    "owned": requirement.owned,
                })).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "slots": panel.slots.iter().map(|item| item.as_ref().map(|item| serde_json::json!({
                "name": item.name,
                "quantity": item.qty,
            }))).collect::<Vec<_>>(),
            "phase": panel.result.as_ref().map(|result| match result.phase {
                crate::ui::CraftPhase::Unspecified => "unspecified",
                crate::ui::CraftPhase::Pending => "pending",
                crate::ui::CraftPhase::Completed => "completed",
                crate::ui::CraftPhase::Confirm => "confirm",
            }),
            "result": panel.result.as_ref().map(|result| serde_json::json!({
                "ok": result.ok,
                "action": result.action,
                "recipe": result.recipe,
                "output": result.output_item,
                "quantity": result.quantity,
                "remaining": result.remaining,
                "consumed": result.consumed,
                "reason": result.reason,
                "delay_seconds": result.delay_seconds,
                "skill_name": result.skill_name,
                "skill_level": result.skill_level,
                "skill_exp": result.skill_exp,
            })),
        })
    };
    let trade_report = view.trade.as_ref().map(|trade| serde_json::json!({
        "partner": trade.partner,
        "reason": trade.reason,
        "mine": {
            "gold": trade.mine.gold,
            "locked": trade.mine.locked,
            "confirmed": trade.mine.confirmed,
            "items": trade.mine.items.iter().map(|item| item.as_ref().map(|item| item.name.as_str())).collect::<Vec<_>>(),
        },
        "theirs": {
            "gold": trade.theirs.gold,
            "locked": trade.theirs.locked,
            "confirmed": trade.theirs.confirmed,
            "items": trade.theirs.items.iter().map(|item| item.as_ref().map(|item| item.name.as_str())).collect::<Vec<_>>(),
        },
    }));
    let nearby_report = view.nearby.as_ref().map(|nearby| {
        serde_json::json!({
            "selected": nearby.selected,
            "players": nearby.players.iter().map(|player| serde_json::json!({
                "name": player.name,
                "level": player.level,
                "profession": player.prof,
                "selected": player.selected,
            })).collect::<Vec<_>>(),
            "actions": nearby.actions,
        })
    });
    let team_report = view.team.as_ref().map(|team| {
        serde_json::json!({
            "is_leader": team.is_leader,
            "exp_mode": team.exp_mode.label(),
            "item_mode": team.item_mode.label(),
            "selected": team.selected,
            "selected_nearby": team.selected_nearby,
            "nearby": team.nearby.iter().map(|player| serde_json::json!({
                "name": player.name,
                "level": player.level,
                "profession": player.prof,
                "selected": player.selected,
            })).collect::<Vec<_>>(),
            "members": team.members.iter().map(|member| serde_json::json!({
                "name": member.name,
                "level": member.level,
                "profession": member.prof,
                "life": member.hp[0],
                "life_max": member.hp[1],
                "is_leader": member.is_leader,
                "selected": member.selected,
            })).collect::<Vec<_>>(),
            "actions": team.actions,
        })
    });
    let friend_report = view.friend.as_ref().map(|friend| {
        serde_json::json!({
            "tab": format!("{:?}", friend.tab),
            "selected": friend.selected,
            "scroll_start": friend.scroll_start,
            "total_entries": friend.total_entries,
            "favor": friend.favor,
            "entries": friend.entries.iter().map(|entry| serde_json::json!({
                "source_index": entry.source_index,
                "name": entry.name,
                "level": entry.level,
                "online": entry.online,
                "favor": entry.favor,
                "other_favor": entry.other_favor,
                "unread": entry.unread,
                "selected": entry.selected,
            })).collect::<Vec<_>>(),
        })
    });
    let user_data_report = view.user_data.as_ref().map(|user| {
        serde_json::json!({
            "inspection_kind": format!("{:?}", user.inspection_kind),
            "name": user.name,
            "favor": user.favor,
            "level": user.level,
            "fame": user.fame,
            "partner": user.partner,
            "profession": user.prof,
            "guild": user.guild,
            "relation": user.relation,
            "map": user.location,
            "x": user.x,
            "y": user.y,
            "portrait": user.source.portrait,
            "gender": format!("{:?}", user.source.gender),
            "married": user.source.married,
            "equipment": user.equip.iter().enumerate().filter_map(|(index, item)| item.as_ref().map(|item| serde_json::json!({"slot": index, "name": item.name, "icon": item.icon}))).collect::<Vec<_>>(),
            "bag": user.bag.iter().enumerate().filter_map(|(index, item)| item.as_ref().map(|item| serde_json::json!({"slot": index, "name": item.name, "icon": item.icon}))).collect::<Vec<_>>(),
        })
    });
    let guild_report = view.guild.as_ref().map(|guild| {
        serde_json::json!({
            "joined": guild.joined,
            "name": guild.name,
            "master": guild.master,
            "level": guild.level,
            "exp": guild.exp,
            "fame": guild.fame,
            "money": guild.money,
            "member_count": guild.member_count,
            "revision": guild.revision,
            "selected_member": guild.selected_member,
            "selected_notice": guild.selected_notice,
            "members": guild.members.iter().map(|member| serde_json::json!({
                "name": member.name,
                "rank": member.rank,
                "title": member.title,
                "level": member.level,
                "online": member.online,
                "contribution": member.contribution,
            })).collect::<Vec<_>>(),
            "notices": guild.notices.iter().map(|notice| serde_json::json!({
                "id": notice.id,
                "author": notice.author,
                "text": notice.text,
            })).collect::<Vec<_>>(),
            "pending_invitation": guild.pending_invitation.as_ref().map(|invitation| serde_json::json!({
                "guild_name": invitation.guild_name,
                "inviter": invitation.inviter,
                "guild_revision": invitation.guild_revision,
            })),
            "pending_applications": guild.pending_applications.iter().map(|application| serde_json::json!({
                "applicant": application.applicant,
                "level": application.applicant_level,
            })).collect::<Vec<_>>(),
            "last_command_result": guild.last_command_result.as_ref().map(|result| serde_json::json!({
                "client_request_id": result.client_request_id,
                "operation": format!("{:?}", result.operation),
                "ok": result.ok,
                "reason": result.reason,
                "guild_revision": result.guild_revision,
            })),
        })
    });
    let server_prompt_report = view
        .server_prompt
        .as_ref()
        .map(server_prompt_observation::report);
    let item_state = |item: &crate::ui::ItemInstance| {
        // Observability must report the same identity resolution as the slot
        // renderer, not manufacture a successful icon through a name fallback.
        let icon = crate::ui::ItemView::from_instance(item, &world.item_defs).icon;
        serde_json::json!({
            "index": item.i,
            "name": item.name,
            "quantity": item.qty,
            "enchant": item.enchant,
            "definition_id": item.definition_id,
            "item_class": item.item_class,
            "quality": item.quality,
            "icon": icon,
            "pet_name": item.pet_name,
            "pet_level": item.pet_level,
            "pet_life": item.pet_life,
            "pet_faith": item.pet_faith,
        })
    };
    let character_state = serde_json::json!({
        "name": world.char.name,
        "profession": world.char.prof,
        "level": world.char.level,
        "asc_class": world.char.asc_class.source_level(),
        "mounted": world.char.mount,
        "exp": world.char.exp,
        "gold": world.char.gold,
        "item_gold": world.item_gold,
        "numen": world.char.numen,
        "fame": world.char.fame,
    });
    let inventory_state = serde_json::json!({
        "bag": world.bag.iter().map(item_state).collect::<Vec<_>>(),
        "equip": world.equip.iter().map(item_state).collect::<Vec<_>>(),
        "craft": world.craft.iter().map(item_state).collect::<Vec<_>>(),
        "sale": world.sale.iter().map(item_state).collect::<Vec<_>>(),
        "cursor": world.cursor.as_ref().map(item_state),
    });
    let vending_state = serde_json::json!({
        "on_sale": world.on_sale,
        "advertisement": world.sale_ad,
        "messages": world.vending_words.as_ref().map(|messages| serde_json::json!({
            "seller_id": messages.seller_id,
            "seller_name": messages.seller_name,
            "words": messages.words.iter().map(|word| serde_json::json!({
                "author": word.author,
                "word": word.word,
            })).collect::<Vec<_>>(),
        })),
        "seller": world.vending.as_ref().map(|vending| serde_json::json!({
            "id": vending.seller_id,
            "name": vending.seller_name,
            "advertisement": vending.advertisement,
            "listings": vending.listings.iter().map(|listing| serde_json::json!({
                "slot": listing.slot,
                "name": listing.item.name,
                "quantity": listing.item.qty,
                "unit_price": listing.unit_price,
            })).collect::<Vec<_>>(),
            "last_result": vending.last_result.as_ref().map(|result| serde_json::json!({
                "ok": result.ok,
                "reason": result.reason,
                "item_name": result.item_name,
                "quantity": result.quantity,
                "unit_price": result.unit_price,
                "total_price": result.total_price,
            })),
        })),
    });
    let assistant = crate::ASSISTANT_SERVER_VIEW.lock().unwrap().clone();
    let target_name = world
        .entities
        .iter()
        .find(|entity| entity.id == assistant.target_entity_id)
        .map(|entity| entity.name.as_str());
    let activity_name = |kind| match kind {
        0 => "pickup",
        1 => "skin",
        2 => "gather",
        3 => "mine",
        4 => "combat",
        _ => "unknown",
    };
    let activity_report = |activities: &[xlqy_wire::AssistantActivityConfigState]| {
        activities
            .iter()
            .map(|activity| {
                serde_json::json!({
                    "kind": activity_name(activity.kind),
                    "enabled": activity.enabled,
                    "name_filter_enabled": activity.filter.name_filter_enabled,
                    "include_template_ids": activity.filter.include_template_ids,
                    "exclude_template_ids": activity.filter.exclude_template_ids,
                    "include_exact_names": activity.filter.include_exact_names,
                    "exclude_exact_names": activity.filter.exclude_exact_names,
                    "excluded_monster_grades": activity.filter.excluded_monster_grades,
                    "boss_policy": activity.filter.boss_policy,
                    "preferences": activity.filter.preferences.iter().map(|preference| serde_json::json!({
                        "template_id": preference.template_id,
                        "exact_name": preference.exact_name,
                        "monster_grade": preference.monster_grade,
                        "boss_kind": preference.boss_kind,
                        "priority": preference.priority,
                    })).collect::<Vec<_>>(),
                })
            })
            .collect::<Vec<_>>()
    };
    let assistant_skill_report = |skills: &[xlqy_wire::AssistantSkillSlotState]| {
        skills
            .iter()
            .map(|skill| {
                serde_json::json!({
                    "skill_id": skill.skill_id,
                    "quick_slot": skill.quick_slot,
                    "min_interval_ms": skill.min_interval_ms,
                    "disabled": skill.disabled,
                })
            })
            .collect::<Vec<_>>()
    };
    let assistant_status_ui = serde_json::json!({
        "synchronized": assistant.synchronized,
        "can_start": assistant.can_start(),
        "can_stop": assistant.can_stop(),
        "running": assistant.phase.is_running(),
        "run_checkbox_checked": assistant.run_checkbox_checked,
        "phase": format!("{:?}", assistant.phase).to_lowercase(),
        "phase_label": assistant.phase.label(),
        "run_id": assistant.run_id,
        "runtime_revision": assistant.runtime_revision,
        "started_at_server_ms": assistant.started_at_server_ms,
        "config_revision": assistant.config_revision,
        "target_entity_id": assistant.target_entity_id,
        "target_name": assistant.target_label(target_name),
        "current_skill_id": assistant.current_skill_id,
        "stop_reason": assistant.stop_reason,
        "stop_reason_label": assistant.stop_reason.label(),
        "last_control_kind": assistant.last_control_kind,
        "last_control_reason": assistant.last_control_reason,
        "statistics": assistant.statistics,
    });
    let editor = &assistant.config_editor;
    let assistant_config_ui = serde_json::json!({
        "config_version": editor.config_version,
        "initialized": editor.initialized,
        "base_revision": editor.base_revision,
        "server_revision": editor.server_revision,
        "dirty": editor.dirty,
        "can_save": editor.can_save(),
        "saving": editor.saving,
        "conflict": editor.conflict,
        "feedback": editor.feedback,
        "saved_activities": activity_report(&editor.saved.activities),
        "draft_activities": activity_report(&editor.draft.activities),
        "saved_attack_skills": assistant_skill_report(&editor.saved.attack_skills),
        "draft_attack_skills": assistant_skill_report(&editor.draft.attack_skills),
        "saved_support_skills": assistant_skill_report(&editor.saved.support_skills),
        "draft_support_skills": assistant_skill_report(&editor.draft.support_skills),
        "saved_medicine": assistant_observation::medicine_config_report(&editor.saved.medicine),
        "draft_medicine": assistant_observation::medicine_config_report(&editor.draft.medicine),
        "saved_meditation": assistant_observation::meditation_config_report(&editor.saved.meditation),
        "draft_meditation": assistant_observation::meditation_config_report(&editor.draft.meditation),
        "saved_escape": assistant_observation::escape_config_report(&editor.saved.escape),
        "draft_escape": assistant_observation::escape_config_report(&editor.draft.escape),
        "saved_auto_mount": editor.saved.auto_mount,
        "draft_auto_mount": editor.draft.auto_mount,
        "saved_chat": assistant_observation::chat_config_report(&editor.saved.chat),
        "draft_chat": assistant_observation::chat_config_report(&editor.draft.chat),
        // Scalar source controls stay observable so browser E2E can prove the
        // authoritative save/broadcast result instead of trusting a checkbox.
        "saved_auto_team": editor.saved.auto_team,
        "draft_auto_team": editor.draft.auto_team,
        "saved_auto_repair": editor.saved.auto_repair,
        "draft_auto_repair": editor.draft.auto_repair,
        "saved_auto_identify": editor.saved.auto_identify,
        "draft_auto_identify": editor.draft.auto_identify,
        "saved_auto_open_package": editor.saved.auto_open_package,
        "draft_auto_open_package": editor.draft.auto_open_package,
        "saved_efficiency": assistant_observation::efficiency_config_report(
            &editor.saved.efficiency,
        ),
        "draft_efficiency": assistant_observation::efficiency_config_report(
            &editor.draft.efficiency,
        ),
        "filter_popup_open": editor.filter_popup.is_some(),
        "skill_picker_open": editor.skill_picker.is_some(),
        "filter_popup": editor.filter_popup.as_ref().map(|popup| serde_json::json!({
            "kind": activity_name(popup.kind),
            "include_names_input": popup.include_names_input,
            "exclude_names_input": popup.exclude_names_input,
            "priority_names_input": popup.priority_names_input,
            "excluded_monster_grades": popup.filter.excluded_monster_grades,
            "boss_policy": popup.filter.boss_policy,
        })),
        "skill_picker": editor.skill_picker.as_ref().map(|picker| serde_json::json!({
            "support": picker.support,
            "index": picker.index,
            "query": picker.query,
        })),
    });
    let map_identity_ready = !world.char.map.is_empty() && grid.loaded_for == world.char.map;
    *crate::RENDER.lock().unwrap() = serde_json::json!({
        "frame_rendered": true,
        "renderer": "bevy-native",
        "legacy_renderer": false,
        "timeline": { "seconds": timeline.now_seconds(), "paused": timeline.paused },
        "shop_projection_trace": {
            "model_open": ui_model.0.is_open(crate::ui::WindowId::Shop),
            "view_open": view.windows_open.contains(&crate::ui::WindowId::Shop),
            "world_shop_id": world.shop.as_ref().map(|shop| shop.shop_id.as_str()),
            "projected": view.shop.is_some(),
        },
        "screen_fade": screen_fade.snapshot().map(|fade| serde_json::json!({
            "active": true,
            "interaction_id": fade.interaction_id,
            "fade_id": fade.fade_id,
            "sequence": fade.sequence,
            "level": fade.level,
            "target_level": fade.target_level,
            "step_ms": fade.step_ms,
            "requires_completion": fade.requires_completion,
        })),
        "map_name": world.char.map,
        "map": {
            "name": world.char.map,
            "ready": map_identity_ready
                && map_sprite_states[0] > 0
                && map_sprite_states[1] == 0
                && map_sprite_states[2] == 0
                && map_sprite_states[3] == 0,
            "cells_drawn": grid.obj_scene.len() + grid.obj_ground.len(),
            "background": {
                "ready": map_identity_ready
                    && map_background_states[0] > 0
                    && map_background_states[1] == 0
                    && map_background_states[2] == 0
                    && map_background_states[3] == 0,
                "expected": map_background_states.iter().sum::<u32>(),
                "loaded": map_background_states[0],
                "loading": map_background_states[1],
                "failed": map_background_states[2],
                "not_loaded": map_background_states[3],
            },
            "terrain_cells": grid.blocked.len(),
            "scene_objects": grid.obj_scene.len(),
            "ground_objects": grid.obj_ground.len(),
            "visible_ground_objects": visible_map_objects[0],
            "visible_scene_objects": visible_map_objects[1],
            "tile_scene_sprites": map::tile_scene_observation(
                world_sprites.iter().map(|(key, sprite, _)| (key, sprite)), &asset_server),
            "textures": {
                "loaded": map_sprite_states[0],
                "loading": map_sprite_states[1],
                "failed": map_sprite_states[2],
                "not_loaded": map_sprite_states[3],
            },
        },
        "camera": { "scale": 1.0, "ui_scale": ui_model.0.settings.ui_scale.factor(), "world_zoom": walker.view.zoom(), "x": walker.camera.x, "y": walker.camera.y, "player_x": walker.pos.x, "player_y": walker.pos.y },
        "combat_skill_ids": crate::combat_skill_ids(&world),
        "combat": world.combat.as_ref().map(|combat| serde_json::json!({
            "name": combat.name,
            "hp": combat.hp,
        })),
        "last_action": crate::LAST_ACTION_OUTCOME.lock().unwrap().as_ref().map(crate::action_observation::action_view),
        "last_action_seq": crate::LAST_ACTION_OUTCOME_SEQ
            .load(std::sync::atomic::Ordering::Relaxed),
        "test_character": {
            "profession": world.char.prof,
            "level": world.char.level,
            "asc_class": world.char.asc_class.source_level(),
            "equipped": world.equip.iter().map(|item| item.name.as_str()).collect::<Vec<_>>(),
            "skill_ids": world.skills.iter().map(|skill| skill.skill_id.as_str()).collect::<Vec<_>>(),
            "skill_levels": world.skills.iter().map(|skill| (skill.skill_id.as_str(), skill.level)).collect::<Vec<_>>(),
        },
        "player": {
            "name": world.char.name,
            "direction": player_direction,
            "sprite_drawn": player_descriptor.is_some() && player_sprite_loaded,
            "mount_sprite_drawn": mounted && player_sprite_loaded,
            "frame_url": player_frame_url,
            "action": player_action,
            "action_frame": action_frame,
            "action_phase_ms": preparation.active.as_ref().map(|active|
                now_ms.saturating_sub(active.started_at_ms)).or_else(|| (!walker.act.is_empty()).then(||
                    ((timeline.now_seconds() - walker.act_started_at).max(0.0) * 1_000.0).round() as u64)),
            "action_phase": preparation_frame.as_ref().map(|frame| frame.phase),
            "predicted": [walker.pos.x, walker.pos.y],
            "confirmed": [walker.last_server.x, walker.last_server.y],
            "prediction_gap": walker.pos.distance(walker.last_server),
            "moving": walker.moving,
            "run_active": walker.run_active,
            "path_waiting": walker.path_waiting,
            "waypoints_remaining": walker.waypoints.len() + usize::from(walker.target.is_some()),
            "route_destination": walker.route_destination.map(|point| [point.x, point.y]),
            "last_navigation_request": walker.last_navigation_request.map(|point| [point.x, point.y]),
            "server_motion": motion,
            "name_label": actors::local_name_label_text(&world.char.name, world.char.pk_mode),
            "source_life": world.char.life[0],
            "life": displayed_player_life,
            "life_max": world.char.life[1],
            "guild_name": &world.char.guild_name,
            "guild_title": &world.char.guild_title,
            // KmObj::DrawName / KmMpc::DrawMenpai logical (800x600) rows;
            // a mounted rider must keep them inside the viewport.
            "overlay_name_logical_y": 300.0 + player_overlay_top - 20.0 - walker.camera.y,
            "overlay_guild_logical_y": 300.0 + player_overlay_top - 32.0 - walker.camera.y,
        },
        "world_visual_count": world_visual_keys.len(),
        "world_visual_keys": &world_visual_keys,
        "system_effects": {
            "minimap_visible": semantic_ids.contains(&"hud.minimap"),
            "minimap_entity_count": semantic_ids.iter()
                .filter(|id| id.starts_with("hud.minimap.entity.")).count(),
            "local_name_visible": world_visual_keys.contains(&"actor.player.local.name"),
            "local_life_visible": world_visual_keys.contains(&"actor.player.local.hp.value"),
            "local_life_number_visible": world_visual_keys.contains(&"actor.player.local.hp.number"),
            "local_guild_label_visible": world_visual_keys.contains(&"actor.player.local.guild"),
            "local_guild_label_text": actors::guild_label(&world.char.guild_name, &world.char.guild_title),
            "remote_player_names_visible": world.entities.iter()
                .filter(|entity| entity.kind == "player")
                .filter(|entity| world_visual_keys.contains(&format!("actor.{}.name", entity.id).as_str()))
                .count(),
            "remote_player_sprites_visible": world.entities.iter()
                .filter(|entity| entity.kind == "player")
                .filter(|entity| world_visual_keys.contains(&format!("actor.{}.sprite", entity.id).as_str()))
                .count(),
        },
        "actor_count": world.entities.len() + usize::from(!world.char.name.is_empty()),
        "actor_sprites": { "loaded": actor_sprite_states[0], "loading": actor_sprite_states[1], "failed": actor_sprite_states[2], "not_loaded": actor_sprite_states[3] },
        "sprites_ready": actor_sprite_states[0],
        "asset_stream": crate::net::asset_stream_report(),
        "entities": entities,
        "vending_signs": vending_signs,
        "local_vending_sign": local_vending_sign,
        "vfx_active": vfx.machine.active().len(),
        "effects": vfx.machine.active().iter().map(|effect| serde_json::json!({
            "cast_id": effect.cast_id,
            "skill_id": effect.skill_id,
            "stage": effect.stage.to_string(),
            "playback": effect.playback.to_string(),
            "geometry_phase": effect.geometry_phase,
            "started_at_ms": effect.started_at_ms,
            "duration_ms": effect.duration_ms,
        })).collect::<Vec<_>>(),
        "skill_presentation_events": vfx.applied_events.iter().map(|event| serde_json::json!({
            "kind": match event.kind {
                xlqy_core::SkillPresentationKind::Unspecified => "unspecified",
                xlqy_core::SkillPresentationKind::Released => "released",
                xlqy_core::SkillPresentationKind::Retired => "retired",
                xlqy_core::SkillPresentationKind::ActorEffect => "actor-effect",
                xlqy_core::SkillPresentationKind::Preparing => "preparing",
                xlqy_core::SkillPresentationKind::Cancelled => "cancelled",
            },
            "cast_id": event.cast_id,
            "skill_id": event.skill_id,
            "geometry_phase": event.geometry_phase,
            "actor": [event.actor_x, event.actor_y],
            "target": [event.target_x, event.target_y],
            "retire": [event.retire_x, event.retire_y],
            "explode": event.explode,
            "map_id": event.map_id,
            "duration_ms": event.duration_ms,
        })).collect::<Vec<_>>(),
        "status_effects": { "effects": world.status_effects.iter().map(|effect| serde_json::json!({
            "kind": effect.kind.source_name(),
            "effect_id": effect.effect_id,
            "level": effect.level,
            "remaining_seconds": effect.remaining_seconds,
        })).collect::<Vec<_>>() },
        "cast_preparation": preparation.active.as_ref().map(|active| serde_json::json!({
            "cast_id": active.cast_id,
            "skill_id": active.skill_id,
            "skill_name": active.skill_name,
            "actor_action": active.actor_action,
            "started_at_ms": active.started_at_ms,
            "duration_ms": active.duration_ms,
            "elapsed_ms": now_ms.saturating_sub(active.started_at_ms),
            "fraction": if active.duration_ms == 0 { 1.0 } else {
                (now_ms.saturating_sub(active.started_at_ms) as f64 / f64::from(active.duration_ms)).clamp(0.0, 1.0)
            },
        })),
        "dialogue": world.convo.as_ref().map(|dialogue| serde_json::json!({
            "interaction_id": dialogue.interaction_id,
            "node_id": dialogue.node_id,
            "speaker": dialogue.speaker,
            "text": dialogue.text,
            "options": dialogue.choices.iter().map(|choice| choice.display_text()).collect::<Vec<_>>(),
            "requires_response": dialogue.requires_response,
            "allow_cancel": dialogue.allow_cancel,
            "kind": dialogue.kind as u8,
            "portrait": dialogue.portrait,
            "portrait_kind": dialogue.presentation.portrait_kind as u8,
            "resolved_portrait": dialogue.presentation.resolved_portrait,
            "portrait_loaded": dialogue.presentation.portrait_loaded,
            "page_count": dialogue.presentation.pages.len(),
            "page": dialogue_state.page,
            "response_pending": dialogue_state.response_pending(),
        })),
        "tasks": world.quests.iter().map(|task| serde_json::json!({
            "title": task.title,
            "status": task.status,
            "step_index": task.step,
            "text": task.text,
            "objectives": task.objectives.iter().map(|objective| serde_json::json!({
                "kind": objective.kind,
                "target": objective.target,
                "progress": objective.progress,
                "required": objective.required,
                "complete": objective.complete,
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "task_variables": world.task_variables,
        "chat": world.chat_log.iter().map(|line| serde_json::json!({
            "channel": line.channel,
            "from": line.from,
            "to": line.to,
            "text": line.text,
        })).collect::<Vec<_>>(),
        "character_state": character_state,
        "inventory_state": inventory_state,
        "vending_state": vending_state,
        "assistant_server": assistant,
        "assistant_status_ui": assistant_status_ui,
        "assistant_config_ui": assistant_config_ui,
        // Connection-owned team state is observable even while the Team
        // window is closed. This lets multiplayer E2E distinguish automatic
        // acceptance from a prompt that merely happened to be hidden.
        "team_state": {
            "leader": world.team.leader,
            "is_leader": world.team.is_leader,
            "members": world.team.members.iter().map(|member| TeamMemberObservation {
                name: member.name.as_str(),
                is_leader: member.is_leader,
            }).collect::<Vec<_>>(),
            "pending_invitation": world.pending_team_invitation.as_ref().map(|invitation| invitation.leader.as_str()),
            "pending_application": world.pending_team_application.as_ref().map(|application| application.applicant.as_str()),
        },
        "hud": {
            "level": world.char.level,
            "name": world.char.name,
            "profession": world.char.prof,
            "life": world.char.life[0],
            "life_max": world.char.life[1],
            "mana": world.char.mana[0],
            "mana_max": world.char.mana[1],
            "thew": world.char.thew[0],
            "thew_max": world.char.thew[1],
            "dander": world.char.dander[0],
            "dander_max": world.char.dander[1],
            "gold": world.char.gold,
            "map": world.char.map,
            "quick_skill_ids": world.quick_skill_ids,
            "autoplay": world.autoplay,
            "mounted": world.char.mount,
        },
        "window": {
            "open": ui_model.0.z_order.iter().map(|id| id.name()).collect::<Vec<_>>(),
            "manifest_loaded": true,
            "character": view.character.as_ref().map(|character| serde_json::json!({
                "name": character.name,
                "profession": character.prof,
                "level": character.level,
                "asc_class": character.asc_class.source_level(),
                "stats": character.stats.iter().map(|stat| stat.value).collect::<Vec<_>>(),
                "pending": character.stats.iter().map(|stat| stat.pending).collect::<Vec<_>>(),
                "potential": character.potential,
                "confirm_visible": character.confirm_visible,
                "portrait": character.portrait,
                "portrait_gender": match character.gender {
                    crate::ui::Gender::Male => "male",
                    crate::ui::Gender::Female => "female",
                },
            })),
            "inventory": inventory_report,
            "storage": storage_report,
            "shop": shop_report,
            "npc_search": npc_search_report,
            "skill": view.skill.as_ref().map(skill_report),
            "life_skill": view.life_skill.as_ref().map(life_skill_report),
            "nearby": nearby_report,
            "team": team_report,
            "friend": friend_report,
            "user_data": user_data_report,
            "trade": trade_report,
            "guild": guild_report,
            "message_tip": server_prompt_report,
        },
        "semantic_ids": semantic_ids,
        "ui_layout": ui_layout,
        "ui_trace": ui_trace,
        "ui_contract_diffs": { "inventory": inventory_diff, "hud": hud_diff },
        "ui_source_geometry_diffs": { "character": character_geometry_diff },
        "ui_declaration_coverage": { "inventory": inventory_declaration_coverage },
        "ui_layers": ui_layers,
    }).to_string();
}

#[derive(Component)]
pub struct WorldVisual;

mod actor_tracking;
mod prepared_images;
mod registry_census;
pub(crate) use registry_census::RegistryCensus;
mod same_visual;
#[cfg(test)]
mod registry_tests;

#[derive(Component, Clone, Debug, PartialEq, Eq, Hash)]
pub struct WorldVisualKey(pub String);

#[derive(Resource, Default)]
pub struct WorldVisualRegistry {
    entities: HashMap<String, Entity>,
    live: HashSet<String>,
    /// The bundle last inserted per visual: an equal bundle is not
    /// re-inserted, so it does not mark its components changed (text
    /// relayout, transform propagation, sprite re-extraction).
    signatures: HashMap<String, Box<dyn std::any::Any + Send + Sync>>,
    // Keep runtime HTTP image handles strong across animation frames. Without
    // this cache, a generated `/sprite?...` handle is dropped before its fetch
    // completes when the next 80 ms frame replaces it, so actors remain in
    // `Loading` forever.
    images: HashMap<String, Handle<Image>>,
    image_order: VecDeque<String>,
    prepared_images:
        prepared_images::PreparedImages<Handle<Image>, { prepared_images::MAX_LOCAL_IMAGES }>,
    prepared_map_images: prepared_images::PreparedImages<Handle<Image>, 512>,
    prepared_remote_images: prepared_images::PreparedImages<Handle<Image>, 1024>,
    prepared_remote_sheets: prepared_images::PreparedImages<Handle<Image>, 64>,
    // Animation URLs advance faster than a first-time HTTP frame can always be
    // fetched and decoded. Keep the last loaded living-actor image assigned to
    // each visual across frame/action/direction changes with the same source,
    // geometry and equipment. Death bypasses this fallback below; a different
    // actor body must never masquerade as the requested image.
    // The texture and its atlas crop are one display decision. Retaining only
    // the handle can pair an old action sheet with the new action's rectangle,
    // while retaining only the requested rectangle exposes a dot until the
    // replacement sheet finishes decoding.
    displayed_images: frame_fallback::FrameFallback<(
        Handle<Image>,
        Option<Rect>,
        Option<sprite::FrameGeometry>,
    )>,
    actor_states: HashMap<String, (i64, u64)>,
    local_death: actors::local_death::Playback,
    pose_clock: actors::pose_clock::PoseClock,
    one_shot_clips: actors::remote_action::OneShotClips,
    corpse_fade: actors::corpse_fade::Tracker,
    overhead_chat: actors::chat_bubble::OverheadChatState,
    pub(crate) overhead_titles: Vec<crate::screen_ui::title_vfx::OverheadTitleAnchor>,
    last_halo_key: Option<(String, i32, i32, u8, usize)>,
    cached_halo_urls: Vec<String>,
    halo_tick: u32,
    remote_prefetch_tick: u32,
}

impl WorldVisualRegistry {
    pub fn prepare_remote_images(&mut self, assets: &AssetServer, urls: Vec<String>) {
        prepared_images::advance(&mut self.prepared_remote_images, assets, urls);
    }
    pub fn prepare_remote_sheets(&mut self, assets: &AssetServer, urls: Vec<String>) {
        prepared_images::advance_serial(&mut self.prepared_remote_sheets, assets, urls);
    }
    pub fn prepare_map_images(&mut self, assets: &AssetServer, urls: Vec<String>) {
        prepared_images::advance(&mut self.prepared_map_images, assets, urls);
    }
    pub fn refresh_map_halo(
        &mut self,
        assets: &AssetServer,
        key: (String, i32, i32, u8, usize),
        compute: impl FnOnce() -> Vec<String>,
    ) {
        if self.last_halo_key.as_ref() != Some(&key) {
            self.last_halo_key = Some(key);
            self.cached_halo_urls = compute();
            self.halo_tick = 0;
            let urls = self.cached_halo_urls.clone();
            self.prepare_map_images(assets, urls);
            return;
        }
        self.halo_tick = self.halo_tick.wrapping_add(1);
        if self.halo_tick % 6 == 0 && !self.prepared_map_images.has_all(&self.cached_halo_urls) {
            let urls = self.cached_halo_urls.clone();
            self.prepare_map_images(assets, urls);
        }
    }
    pub fn should_advance_remote_prefetch(&mut self) -> bool {
        let run = self.remote_prefetch_tick % 6 == 0;
        self.remote_prefetch_tick = self.remote_prefetch_tick.wrapping_add(1);
        run
    }
    pub fn prepare_local_images(&mut self, assets: &AssetServer, urls: Vec<String>) {
        prepared_images::advance(&mut self.prepared_images, assets, urls);
    }
    pub fn begin(&mut self) {
        self.live.clear();
    }

    pub fn image(&mut self, assets: &AssetServer, url: impl Into<String>) -> Handle<Image> {
        let url = url.into();
        if let Some(handle) = self.prepared_images.get(&url) {
            return handle.clone();
        }
        if let Some(handle) = self.prepared_map_images.get(&url) {
            return handle.clone();
        }
        if let Some(handle) = self.prepared_remote_images.get(&url) {
            return handle.clone();
        }
        if let Some(handle) = self.prepared_remote_sheets.get(&url) {
            return handle.clone();
        }
        if let Some(handle) = self.images.get(&url) {
            return handle.clone();
        }
        let handle = crate::load_runtime_image(assets, url.clone());
        self.images.insert(url.clone(), handle.clone());
        self.image_order.push_back(url);
        while self.image_order.len() > 512 {
            if let Some(stale) = self.image_order.pop_front() {
                self.images.remove(&stale);
            }
        }
        handle
    }

    pub fn displayed_image(
        &mut self,
        assets: &AssetServer,
        visual_key: &str,
        url: impl Into<String>,
    ) -> Handle<Image> {
        let url = url.into();
        let requested = self.image(assets, url.clone());
        let loaded = matches!(
            assets.load_state(requested.id()),
            bevy::asset::LoadState::Loaded
        );
        self.displayed_images
            .select(visual_key, &url, (requested, None, None), loaded)
            .0
    }

    #[allow(clippy::too_many_arguments)]
    pub fn displayed_actor_image(
        &mut self,
        assets: &AssetServer,
        visual_key: &str,
        identity: impl AsRef<str>,
        url: impl Into<String>,
        rect: Option<Rect>,
        geometry: sprite::FrameGeometry,
        compatible_urls: &[String],
    ) -> (Handle<Image>, Option<Rect>, sprite::FrameGeometry) {
        let url = url.into();
        let requested = self.image(assets, url);
        let loaded = matches!(
            assets.load_state(requested.id()),
            bevy::asset::LoadState::Loaded
        );
        if !loaded {
            if let Some(compatible) = compatible_urls.iter().find_map(|url| {
                self.prepared_images
                    .get(url)
                    .or_else(|| self.prepared_remote_images.get(url))
                    .or_else(|| self.images.get(url))
                    .and_then(|handle| {
                        matches!(
                            assets.load_state(handle.id()),
                            bevy::asset::LoadState::Loaded
                        )
                        .then(|| handle.clone())
                    })
            }) {
                self.displayed_images.select(
                    visual_key,
                    identity.as_ref(),
                    (compatible, None, Some(geometry)),
                    true,
                );
            }
        }
        let (handle, rect, displayed_geometry) = self.displayed_images.select(
            visual_key,
            identity.as_ref(),
            (requested, rect, Some(geometry)),
            loaded,
        );
        (handle, rect, displayed_geometry.unwrap_or(geometry))
    }

    pub fn actor_state_phase_ms(&mut self, id: &str, state: i64, now_ms: u64) -> u64 {
        let started_at_ms = match self.actor_states.entry(id.to_owned()) {
            std::collections::hash_map::Entry::Occupied(mut entry) => {
                if entry.get().0 != state {
                    entry.insert((state, now_ms));
                }
                entry.get().1
            }
            std::collections::hash_map::Entry::Vacant(entry) => entry.insert((state, now_ms)).1,
        };
        now_ms.saturating_sub(started_at_ms)
    }

    /// A visual changed outside `upsert` (the selection highlight tint):
    /// its next upsert re-inserts the bundle even when unchanged.
    pub fn invalidate(&mut self, key: &str) {
        self.signatures.remove(key);
    }

    pub fn upsert<B: Bundle + same_visual::SameVisual>(
        &mut self,
        commands: &mut Commands,
        key: impl Into<String>,
        bundle: B,
    ) {
        let key = key.into();
        if let Some(entity) = self.entities.get(&key).copied() {
            let unchanged = self
                .signatures
                .get(&key)
                .and_then(|previous| previous.downcast_ref::<B>())
                .is_some_and(|previous| previous.same_visual(&bundle));
            if !unchanged {
                self.signatures.insert(key.clone(), Box::new(bundle.clone()));
                commands
                    .entity(entity)
                    .insert((Visibility::Visible, bundle));
            }
            self.live.insert(key);
        } else {
            self.live.insert(key.clone());
            self.signatures.insert(key.clone(), Box::new(bundle.clone()));
            let entity = commands
                .spawn((
                    WorldVisual,
                    WorldVisualKey(key.clone()),
                    Visibility::Visible,
                    bundle,
                ))
                .id();
            self.entities.insert(key, entity);
        }
    }

    pub fn upsert_text2d(
        &mut self,
        commands: &mut Commands,
        key: impl Into<String>,
        text: String,
        font: TextFont,
        color: TextColor,
        transform: Transform,
    ) {
        use same_visual::SameVisual;
        let key = key.into();
        let style = (Text2d::new(text), font, color);
        if let Some(entity) = self.entities.get(&key).copied() {
            let prev = self
                .signatures
                .get(&key)
                .and_then(|p| p.downcast_ref::<((Text2d, TextFont, TextColor), Transform)>());
            match prev {
                Some((prev_style, prev_transform))
                    if prev_style.same_visual(&style) && prev_transform.same_visual(&transform) => {}
                Some((prev_style, _)) if prev_style.same_visual(&style) => {
                    self.signatures
                        .insert(key.clone(), Box::new((style, transform)));
                    commands.entity(entity).insert(transform);
                }
                _ => {
                    self.signatures
                        .insert(key.clone(), Box::new((style.clone(), transform)));
                    let (t, f, c) = style;
                    commands
                        .entity(entity)
                        .insert((Visibility::Visible, t, f, c, transform));
                }
            }
            self.live.insert(key);
        } else {
            self.live.insert(key.clone());
            self.signatures
                .insert(key.clone(), Box::new((style.clone(), transform)));
            let (t, f, c) = style;
            let entity = commands
                .spawn((
                    WorldVisual,
                    WorldVisualKey(key.clone()),
                    Visibility::Visible,
                    t,
                    f,
                    c,
                    transform,
                ))
                .id();
            self.entities.insert(key, entity);
        }
    }

    pub fn finish(&mut self, commands: &mut Commands) {
        let stale = self
            .entities
            .keys()
            .filter(|key| !self.live.contains(*key))
            .cloned()
            .collect::<Vec<_>>();
        for key in stale {
            if let Some(entity) = self.entities.remove(&key) {
                commands.entity(entity).despawn();
            }
            self.signatures.remove(&key);
            self.displayed_images.remove(&key);
        }
    }
}

fn advance_actor_action(mut walker: ResMut<crate::Walker>, timeline: Res<crate::clock::RenderTimeline>) {
    local_swing::advance(&mut walker, timeline.now_seconds());
}

#[cfg(test)]
#[path = "action_timing_tests.rs"]
mod action_timing_tests;
