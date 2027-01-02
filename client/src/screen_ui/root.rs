use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};

use super::pregame_capture::pregame_capture;
#[cfg(test)]
pub(super) use super::window_stack::window_layer_id;
use super::{ScreenInputCapture, ScreenUiTrace};
use crate::net;

pub const SOURCE_WIDTH: f32 = 800.0;
pub const SOURCE_HEIGHT: f32 = 600.0;

pub mod sampling;
mod source_plane;
mod windows;
pub use source_plane::{SourcePlane, SourceRect};

#[derive(Resource, Default)]
pub struct ScreenUiRuntime {
    fonts_installed: bool,
    minimap_placement: u64,
    pregame_images_may_be_loaded: bool,
    pub source_plane: Option<SourcePlane>,
    /// Populated by screen views with their real interactive bounds and
    /// consumed at the end of the egui frame.
    pub interactive_rects: Vec<egui::Rect>,
    /// Source `KmGame::m_SelObj`: the entity id the cursor hovers, which the
    /// world renderer draws with the source selection highlight.
    pub selected_object: Option<String>,
    craft_effect: super::life_skill::window::CraftEffectClock,
    pub(super) fireworks: xlqy_core::fireworks::FireworksPlayer, // 过关特效 show on the HUD clock
    pub v3_hud: super::v3_panels::V3HudState,
    /// The source cursor image is drawn this frame, so the OS cursor must be
    /// hidden (`cursor::system_cursor`).
    pub hide_system_cursor: bool,
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct ScreenWorldBridge<'w> {
    pub model: ResMut<'w, crate::ui::UiRes>,
    pub walker: ResMut<'w, crate::Walker>,
    pub actor_frames: Res<'w, crate::object_selection::ActorFrames>,
    pub titles: Option<Res<'w, crate::overhead_titles::OverheadTitles>>,
}

impl ScreenUiRuntime {
    // EnterMap can replace the nearby actors without changing the map name.
    // A right-dragged viewport still points at the old group of actors.
    fn follow_placement(&mut self, revision: u64, model: &mut crate::ui::UiModel) {
        if self.minimap_placement != revision {
            self.minimap_placement = revision;
            model.minimap_pan = None;
        }
    }

    fn entered_game_after_pregame(&mut self, is_game: bool) -> bool {
        if !is_game {
            self.pregame_images_may_be_loaded = true;
            return false;
        }
        std::mem::take(&mut self.pregame_images_may_be_loaded)
    }
}

pub fn screen_frame(
    mut contexts: EguiContexts,
    mut runtime: ResMut<ScreenUiRuntime>,
    mut capture: ResMut<ScreenInputCapture>,
    mut trace: ResMut<ScreenUiTrace>,
    mut bridge: ScreenWorldBridge,
    mut events: ResMut<crate::game_ui::semantics::UiEventQueue>,
    preparation: Res<crate::preparation_lifecycle::CastPreparation>,
    timeline: Res<crate::clock::RenderTimeline>,
    grid: Res<crate::MapGrid>,
    mut minimap_search: ResMut<super::hud::minimap::search::MinimapSearch>,
    assets: Res<super::assets::ScreenAssets>,
    mut dialogue_state: ResMut<super::dialogue::DialogueState>,
    fade: Res<super::fade::ScreenFadeState>,
    session: Res<crate::SessionFlow>,
    mut session_events: ResMut<crate::SessionUiEvents>,
) -> Result {
    let context = contexts.ctx_mut()?;
    let source_plane = SourcePlane::from_viewport(context.viewport_rect());
    debug_assert_eq!(source_plane.rect(0.0, 0.0, SOURCE_WIDTH, SOURCE_HEIGHT), source_plane.rect);
    runtime.source_plane = Some(source_plane);
    runtime.hide_system_cursor = false;
    let is_game = session.0.in_game_world();
    // 界面缩放 (decision 37): in game every view places itself on this plane.
    let source_plane = sampling::begin_frame(
        context,
        source_plane,
        is_game.then(|| bridge.model.0.settings.ui_scale.factor()),
    );
    trace.0.logical_size = [800, 600];
    trace.0.nodes.clear();
    trace.0.coverage = Default::default();
    if !runtime.fonts_installed {
        context.set_fonts(super::fonts::definitions());
        egui_extras::install_image_loaders(context);
        super::local_images::install(context);
        super::image_locale::install(context);
        if let Err(err) = net::install_package_egui_loader(context) {
            bevy::log::error!("failed to start packaged image loader: {err}");
        }
        runtime.fonts_installed = true;
    }

    let other_art = crate::runtime_config::art_set::show(bridge.model.0.settings.art);
    if runtime.entered_game_after_pregame(is_game) | other_art {
        // Character creation eagerly decodes every frame of the selected hero
        // animation. Egui keeps the HTTP bytes, decoded ColorImage and GPU
        // texture until explicitly forgotten, even though the Game screen no
        // longer references them. Release that whole pre-game cache exactly on
        // the transition (or when the other pictures are shown from now on).
        context.forget_all_images();
    }
    if !is_game {
        runtime.selected_object = None;
        super::session::draw(
            context,
            source_plane,
            &session.0,
            &mut runtime.interactive_rects,
            &mut session_events.0,
            &mut trace.0,
        );
        *capture = pregame_capture(
            source_plane,
            context.egui_wants_keyboard_input(),
            &mut runtime.interactive_rects,
        );
        return Ok(());
    }

    let world = crate::runtime::inbox::FBS_WORLD
        .lock()
        .unwrap()
        .clone()
        .unwrap_or_default();
    let connection = net::conn_display();
    // A dropped link keeps the world and HUD usable under a small banner.
    let banner = super::standby::banner(connection, session.0.reconnect_message(), !world.char.name.is_empty());
    if (connection == crate::ConnStatus::Live || banner.is_some()) && !world.char.name.is_empty() {
        let placement = crate::FBS_PLACEMENT_REVISION.load(std::sync::atomic::Ordering::Relaxed);
        if runtime.minimap_placement != placement {
            runtime.follow_placement(placement, &mut bridge.model.0);
        }
        let view = crate::ui::build_view(&bridge.model.0, &world);
        let npc_search = view
            .windows_open
            .contains(&crate::ui::WindowId::NpcSearch)
            .then(|| crate::ui::project_npc_search(&bridge.model.0, &grid.npc_placements));
        let mut location = super::hud::location::project(&world, &bridge.walker, placement);
        let route = super::hud::minimap::search::RouteOwnership::of(&bridge.walker);
        minimap_search.settle(route);
        location.search = minimap_search
            .visible(route)
            .map(|point| (point.x, point.y));
        runtime.v3_hud.title_vfx.observe_local_title(
            &world.char.active_title,
            world.char.active_title_tier,
            timeline.now_seconds(),
        );
        if let Some(titles) = bridge.titles.as_deref() {
            super::title_vfx::draw_world_titles_with_mode(
                context,
                source_plane,
                &titles.anchors,
                &mut runtime.v3_hud.title_vfx,
                timeline.now_seconds(),
                titles.lettering_on_gpu,
                &mut trace.0,
            );
        }
        super::hud::fireworks::play(context, source_plane, &mut runtime.fireworks, timeline.now_seconds(), &mut trace.0);
        {
            let rt = &mut *runtime;
            super::hud::draw_with_v3(
                context,
                source_plane,
                &world,
                &bridge.model.0,
                &preparation,
                timeline.now_seconds(),
                &grid,
                &location,
                &bridge.walker.control,
                Some(&mut rt.v3_hud),
                &mut rt.interactive_rects,
                &mut events.0,
                &mut trace.0,
            );
        }
        // The interaction model is the sole owner of screen-window stacking.
        // Drawing domains in a hard-coded order made windows opened later
        // appear underneath older surfaces (most visibly UserDataLog under
        // Team/Friend text).  The source client draws its UI list back-to-front;
        // `windows_open` provides the equivalent back-to-front order here.
        if !view.windows_open.contains(&crate::ui::WindowId::Inventory) {
            runtime.v3_hud.inventory_sync_open = false;
        }
        for window in view.windows_open.iter().copied() {
            windows::draw_window(
                context,
                source_plane,
                window,
                &view,
                &world,
                &bridge.model.0,
                &grid.npc_placements,
                npc_search.as_ref(),
                assets.as_ref(),
                timeline.now_seconds(),
                &mut runtime,
                &mut events.0,
                &mut trace.0,
            );
        }
        let v3_live = crate::runtime::inbox::v3::latest();
        if let Some(live) = v3_live.as_ref() {
            if let Some(cp) = live.combat_power.as_ref() {
                runtime.v3_hud.cp_surge.observe(
                    cp,
                    &live.map_recommendations,
                    timeline.now_seconds(),
                );
            }
        }
        if !super::hud::is_fullscreen_popup(&bridge.model.0) {
            let rt = &mut *runtime;
            let left_occluded = view.windows_open.iter().any(|w| {
                matches!(
                    w,
                    crate::ui::WindowId::Shop
                        | crate::ui::WindowId::Storage
                        | crate::ui::WindowId::Character
                        | crate::ui::WindowId::VendingSeller
                        | crate::ui::WindowId::VendingBuyer
                        | crate::ui::WindowId::Trade
                        | crate::ui::WindowId::Skill
                        | crate::ui::WindowId::Task
                )
            });
            let v3_modal_open = rt.v3_hud.any_modal_open();
            if !left_occluded && !v3_modal_open {
                if v3_live.is_some() {
                    super::cp_hud::draw_emblem(
                        context,
                        source_plane,
                        v3_live.as_ref(),
                        &mut rt.v3_hud,
                        timeline.now_seconds(),
                        &mut rt.interactive_rects,
                        &mut trace.0,
                    );
                }
                if world.char.body_transformed {
                    super::cp_hud::draw_revert_body_button(
                        context,
                        source_plane,
                        &mut rt.interactive_rects,
                        &mut events.0,
                        &mut trace.0,
                    );
                }
            }
            super::v3_panels::draw_v3_hud_overlay(
                context,
                source_plane,
                &world,
                &mut rt.v3_hud,
                &mut rt.interactive_rects,
                &mut events.0,
                &mut trace.0,
            );
            super::cp_hud::draw_surge_banner(
                context,
                source_plane,
                &mut rt.v3_hud.cp_surge,
                timeline.now_seconds(),
                &mut trace.0,
            );
        }
        runtime.v3_hud.raise_front(context, &view.windows_open);
        // Source dialogue, carried-item cursor, server prompts and modal input
        // are overlays rather than dock windows and therefore remain above the
        // complete window stack.
        if let Some(convo) = &world.convo {
            super::dialogue::draw(
                context,
                source_plane,
                convo,
                &mut dialogue_state,
                &mut runtime.interactive_rects,
                &mut events.0,
                &mut trace.0,
            );
        }
        // Unified 欧冶子「神兵工坊」; standalone 镶嵌 still draws when opened from 生活技能.
        if let Some(workshop) = xlqy_core::equipment_workshop::view(&world) {
            let (rects, out) = (&mut runtime.interactive_rects, &mut events.0);
            super::equipment_workshop::draw(context, source_plane, &world, &workshop, rects, out, &mut trace.0);
        } else {
            if let Some(refine) = xlqy_core::equipment_refine::view(&world.equipment_refine) {
                let (rects, out) = (&mut runtime.interactive_rects, &mut events.0);
                super::equipment_refine::draw(context, source_plane, &refine, rects, out, &mut trace.0);
            }
            if let Some(inlay) = xlqy_core::equipment_inlay::view(&world.equipment_inlay) {
                let (rects, out) = (&mut runtime.interactive_rects, &mut events.0);
                super::equipment_inlay::draw(context, source_plane, &inlay, rects, out, &mut trace.0);
            }
        }
        if let Some(recycle) = xlqy_core::equipment_recycle::view(&world.equipment_recycle) {
            let (rects, out) = (&mut runtime.interactive_rects, &mut events.0);
            super::equipment_recycle::draw(context, source_plane, &recycle, rects, out, &mut trace.0);
        }
        if let Some(item_menu) = &view.item_menu {
            let rt = &mut *runtime;
            super::inventory::draw_menu_with_v3(
                context,
                source_plane,
                item_menu,
                Some(&world),
                Some(&mut rt.v3_hud),
                &mut rt.interactive_rects,
                &mut events.0,
                &mut trace.0,
            );
        }
        super::guild::draw(
            context,
            source_plane,
            None,
            view.server_prompt.as_ref(),
            view.modal.as_ref(),
            &mut runtime.interactive_rects,
            &mut events.0,
            &mut trace.0,
        );
        if let Some(inspected) = xlqy_core::player_sheet::shown_guild(&bridge.model.0, &world) {
            if super::guild::see_group::show(
                context,
                source_plane,
                (inspected, world.guild.name.as_str()),
                &mut runtime.interactive_rects,
                &mut events.0,
                &mut trace.0,
            ) {
                if let Some(live) = crate::FBS_WORLD.lock().unwrap().as_mut() {
                    live.inspected_guild = None;
                }
            }
        }
        super::level_tip::draw(
            context,
            source_plane,
            view.server_prompt.is_some(),
            &mut runtime.interactive_rects,
            &mut events.0,
            &mut trace.0,
        );
        let shop_service = view
            .inventory
            .as_ref()
            .and_then(|inventory| inventory.shop_service.as_ref())
            .map(|context| context.service);
        let spot =
            super::cursor::selection::mouse_spot(context, source_plane, &runtime.interactive_rects);
        let previous = runtime.selected_object.take();
        let (camera, spot) = (
            bridge.walker.display_camera(),
            spot.unzoomed(bridge.walker.view.zoom()),
        );
        runtime.selected_object = super::cursor::selection::next_selection(previous, &world, &bridge.actor_frames, camera, spot);
        runtime.hide_system_cursor = super::cursor::draw_source(
            context,
            source_plane,
            assets.as_ref(),
            (&world, &bridge.actor_frames),
            (bridge.walker.display_camera(), bridge.walker.view.zoom()),
            (timeline.now_seconds() * 1_000.0).round().max(0.0) as u64,
            &runtime.interactive_rects,
            shop_service,
            view.cursor.is_some() || view.skill_cursor.is_some(),
            &mut trace.0,
        );
        if let Some(cursor) = &view.cursor {
            super::cursor::draw(context, source_plane, cursor, &mut runtime.interactive_rects, &mut events.0, &mut trace.0);
        }
        if let Some(cursor) = &view.skill_cursor {
            super::cursor::draw_skill(context, source_plane, cursor, &mut runtime.interactive_rects, &mut events.0, &mut trace.0);
        }
        super::standby::draw_banner(context, source_plane, banner, &mut trace.0);
        trace.0.nodes.sort_by(|left, right| left.id.cmp(&right.id));
    } else {
        let (rects, reconnect) = (&mut runtime.interactive_rects, session.0.reconnect_message());
        let visible = !world.char.name.is_empty();
        super::standby::draw(context, source_plane, connection, reconnect, visible, rects, &mut events.0, &mut trace.0);
    }

    fade.paint(context, source_plane);
    if fade.level() > 0 {
        runtime.interactive_rects.push(source_plane.rect);
    }

    // Publish one capture decision for the complete egui screen tree so screen
    // controls can never leak their click into Bevy click-to-move.
    let mut next_capture = ScreenInputCapture {
        // Individual views claim their exact source-plane rectangles. Treating
        // egui's viewport-sized background as an interactive area blocks every
        // Bevy world click even when no screen surface is visible.
        pointer: false,
        keyboard: context.egui_wants_keyboard_input(),
        wheel: false,
        pointer_rects: Vec::with_capacity(runtime.interactive_rects.len()),
    };
    for rect in runtime.interactive_rects.drain(..) {
        next_capture.claim_pointer_rect(context, rect);
    }
    *capture = next_capture;
    Ok(())
}

#[cfg(test)]
#[path = "root_tests.rs"]
mod tests;
