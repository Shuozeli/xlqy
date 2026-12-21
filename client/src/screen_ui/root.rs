use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};

use super::pregame_capture::pregame_capture;
#[cfg(test)]
pub(super) use super::window_stack::window_layer_id;
use super::{ScreenInputCapture, ScreenUiTrace};

pub const SOURCE_WIDTH: f32 = 800.0;
pub const SOURCE_HEIGHT: f32 = 600.0;

pub mod sampling;
mod source_plane;
pub use source_plane::{SourcePlane, SourceRect};

#[derive(Resource, Default)]
pub struct ScreenUiRuntime {
    fonts_installed: bool,
    pregame_images_may_be_loaded: bool,
    pub source_plane: Option<SourcePlane>,
    /// Populated by screen views with their real interactive bounds and
    /// consumed at the end of the egui frame.
    pub interactive_rects: Vec<egui::Rect>,
    /// Source `KmGame::m_SelObj`: the entity id the cursor hovers, which the
    /// world renderer draws with the source selection highlight.
    pub selected_object: Option<String>,
    craft_effect: super::life_skill::window::CraftEffectClock,
    fireworks: xlqy_core::fireworks::FireworksPlayer, // 过关特效 show on the HUD clock
    mobile_bridge: crate::mobile_bridge::MobileBridgeRuntime,
    pub v3_hud: super::v3_panels::V3HudState,
    /// The source cursor image is drawn this frame, so the OS cursor must be
    /// hidden (`cursor::system_cursor`).
    pub hide_system_cursor: bool,
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct ScreenWorldBridge<'w> {
    pub model: ResMut<'w, crate::ui::UiRes>,
    pub walker: ResMut<'w, crate::Walker>,
    pub actions: ResMut<'w, crate::Actions>,
    pub world_visuals: Option<Res<'w, crate::game_render::WorldVisualRegistry>>,
    pub gpu_titles: Option<Res<'w, crate::game_render::title_shader::V3GpuTitleLayerActive>>,
}

impl ScreenUiRuntime {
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
    if !runtime.fonts_installed && !crate::runtime_config::is_mobile_hud() {
        context.set_fonts(super::fonts::definitions());
        egui_extras::install_image_loaders(context);
        super::local_images::install(context);
        super::image_locale::install(context);
        crate::net::install_package_egui_loader(context)
            .expect("failed to start packaged image loader");
        runtime.fonts_installed = true;
    }

    if runtime.entered_game_after_pregame(is_game) {
        // Character creation eagerly decodes every frame of the selected hero
        // animation. Egui keeps the HTTP bytes, decoded ColorImage and GPU
        // texture until explicitly forgotten, even though the Game screen no
        // longer references them. Release that whole pre-game cache exactly on
        // the transition; in-game images load below on demand in this frame.
        context.forget_all_images();
    }
    if crate::runtime_config::is_mobile_hud() {
        runtime.interactive_rects.clear();
        if !is_game {
            runtime.selected_object = None;
            let empty_world = crate::ui::WorldSnapshot::default();
            crate::mobile_bridge::sync_frame(
                &mut runtime.mobile_bridge,
                false,
                timeline.now_seconds(),
                &session.0,
                &mut session_events.0,
                &empty_world,
                &mut bridge.model.0,
                &mut bridge.walker,
                &grid,
                None,
                &preparation,
                &mut bridge.actions,
                &mut events.0,
                &mut dialogue_state,
            );
            *capture = crate::mobile_bridge::screen_input_capture(context, false, false);
            return Ok(());
        }

        let empty_world = crate::ui::WorldSnapshot::default();
        let (has_char, location) = {
            let world_guard = crate::runtime::inbox::FBS_WORLD.lock().unwrap();
            let world_ref = world_guard.as_ref().unwrap_or(&empty_world);
            let loc = (!world_ref.char.name.is_empty()).then(|| {
                let mut loc = super::hud::location::project(
                    world_ref,
                    &bridge.walker,
                    crate::FBS_PLACEMENT_REVISION.load(std::sync::atomic::Ordering::Relaxed),
                );
                let route = super::hud::minimap::search::RouteOwnership::of(&bridge.walker);
                minimap_search.settle(route);
                loc.search = minimap_search.visible(route).map(|point| (point.x, point.y));
                loc
            });
            crate::mobile_bridge::sync_frame(
                &mut runtime.mobile_bridge,
                true,
                timeline.now_seconds(),
                &session.0,
                &mut session_events.0,
                world_ref,
                &mut bridge.model.0,
                &mut bridge.walker,
                &grid,
                loc.as_ref(),
                &preparation,
                &mut bridge.actions,
                &mut events.0,
                &mut dialogue_state,
            );
            (!world_ref.char.name.is_empty(), loc)
        };
        if has_char && location.is_some() {
            let runtime_ref = &mut *runtime;
            super::hud::fireworks::play(
                context,
                source_plane,
                &mut runtime_ref.fireworks,
                timeline.now_seconds(),
                &mut trace.0,
            );
        }
        runtime.selected_object = bridge.model.0.locked_target_id.clone();
        fade.paint(context, source_plane);
        *capture = crate::mobile_bridge::screen_input_capture(context, true, fade.level() > 0);
        return Ok(());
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
    let connection = crate::net::conn_display();
    // A dropped link keeps the world and HUD usable under a small banner.
    let banner = super::standby::banner(connection, session.0.reconnect_message(), !world.char.name.is_empty());
    if (connection == crate::ConnStatus::Live || banner.is_some()) && !world.char.name.is_empty() {
        let view = crate::ui::build_view(&bridge.model.0, &world);
        let npc_search = view
            .windows_open
            .contains(&crate::ui::WindowId::NpcSearch)
            .then(|| crate::ui::project_npc_search(&bridge.model.0, &grid.npc_placements));
        let mut location = super::hud::location::project(
            &world,
            &bridge.walker,
            crate::FBS_PLACEMENT_REVISION.load(std::sync::atomic::Ordering::Relaxed),
        );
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
        if let Some(visuals) = bridge.world_visuals.as_deref() {
            let gpu_titles_on = bridge.gpu_titles.as_deref().is_some_and(|g| g.0);
            super::title_vfx::draw_world_titles_with_mode(
                context,
                source_plane,
                &visuals.overhead_titles,
                &mut runtime.v3_hud.title_vfx,
                timeline.now_seconds(),
                gpu_titles_on,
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
            match window {
                crate::ui::WindowId::Character => {
                    if let Some(character) = &view.character {
                        let rt = &mut *runtime;
                        super::character::draw_with_v3(
                            context,
                            source_plane,
                            character,
                            Some(&mut rt.v3_hud),
                            &mut rt.interactive_rects,
                            &mut events.0,
                            &mut trace.0,
                        );
                    }
                }
                crate::ui::WindowId::Inventory => {
                    if let Some(inventory) = &view.inventory {
                        let rt = &mut *runtime;
                        super::inventory::draw(
                            context,
                            source_plane,
                            assets.as_ref(),
                            &world,
                            inventory,
                            view.item_menu.is_some(),
                            view.cursor.is_some(),
                            &mut rt.v3_hud,
                            &mut rt.interactive_rects,
                            &mut events.0,
                            &mut trace.0,
                        );
                    }
                }
                crate::ui::WindowId::Skill => {
                    if let Some(skill) = view.skill.as_ref() {
                        super::skills::draw(
                            context,
                            source_plane,
                            assets.as_ref(),
                            skill,
                            timeline.now_seconds(),
                            &mut runtime.interactive_rects,
                            &mut events.0,
                            &mut trace.0,
                        );
                    }
                }
                crate::ui::WindowId::LifeSkill => {
                    if let Some(life_skill) = view.life_skill.as_ref() {
                        let runtime = &mut *runtime;
                        super::life_skill::window::draw_with_v3(
                            context,
                            source_plane,
                            assets.as_ref(),
                            &world,
                            life_skill,
                            &mut runtime.craft_effect,
                            timeline.now_seconds(),
                            Some(&mut runtime.v3_hud),
                            &mut runtime.interactive_rects,
                            &mut events.0,
                            &mut trace.0,
                        );
                    }
                }
                crate::ui::WindowId::Task | crate::ui::WindowId::TaskQuery => {
                    super::tasks::draw(
                        context,
                        source_plane,
                        assets.as_ref(),
                        window,
                        (window == crate::ui::WindowId::Task)
                            .then_some(view.task.as_ref())
                            .flatten(),
                        (window == crate::ui::WindowId::TaskQuery)
                            .then_some(view.task_query.as_ref())
                            .flatten(),
                        &grid.npc_placements,
                        &mut runtime.interactive_rects,
                        &mut events.0,
                        &mut trace.0,
                    );
                }
                crate::ui::WindowId::Trade => {
                    if let Some(trade) = &view.trade {
                        super::trade::draw(
                            context,
                            source_plane,
                            assets.as_ref(),
                            &world,
                            trade,
                            &mut runtime.interactive_rects,
                            &mut events.0,
                            &mut trace.0,
                        );
                    }
                }
                crate::ui::WindowId::Nearby
                | crate::ui::WindowId::UserData
                | crate::ui::WindowId::Team
                | crate::ui::WindowId::Friend => super::social::draw(
                    context,
                    source_plane,
                    assets.as_ref(),
                    window,
                    &view,
                    &world,
                    &mut runtime.interactive_rects,
                    &mut events.0,
                    &mut trace.0,
                ),
                crate::ui::WindowId::Guild => super::guild::draw(
                    context,
                    source_plane,
                    view.guild.as_ref(),
                    None,
                    None,
                    &mut runtime.interactive_rects,
                    &mut events.0,
                    &mut trace.0,
                ),
                crate::ui::WindowId::Assistant => {
                    if let Some(assistant) = &view.assistant {
                        super::assistant::draw(
                            context,
                            source_plane,
                            &world,
                            assistant,
                            &mut runtime.interactive_rects,
                            &mut events.0,
                            &mut trace.0,
                        );
                    }
                }
                crate::ui::WindowId::TopTen => {
                    if let Some(ranking) = &view.ranking {
                        super::ranking::draw(
                            context,
                            source_plane,
                            assets.as_ref(),
                            ranking,
                            &mut runtime.interactive_rects,
                            &mut events.0,
                            &mut trace.0,
                        );
                    }
                }
                crate::ui::WindowId::PlayerLog => super::player_log::draw(
                    context,
                    source_plane,
                    assets.as_ref(),
                    view.player_log.as_ref(),
                    &mut runtime.interactive_rects,
                    &mut events.0,
                    &mut trace.0,
                ),
                crate::ui::WindowId::Mailbox => super::mailbox::draw(
                    context,
                    source_plane,
                    view.mailbox.as_ref(),
                    &mut runtime.interactive_rects,
                    &mut events.0,
                    &mut trace.0,
                ),
                crate::ui::WindowId::System => {
                    if let Some(system) = view.system.as_ref() {
                        super::system::draw(
                            context,
                            source_plane,
                            system,
                            &mut runtime.interactive_rects,
                            &mut events.0,
                            &mut trace.0,
                        );
                    }
                }
                crate::ui::WindowId::Storage => {
                    if let Some(storage) = view.storage.as_ref() {
                        super::storage::draw(
                            context,
                            source_plane,
                            assets.as_ref(),
                            &world,
                            storage,
                            &mut runtime.interactive_rects,
                            &mut events.0,
                            &mut trace.0,
                        );
                    }
                }
                crate::ui::WindowId::NpcSearch => {
                    if let Some(npc_search) = npc_search.as_ref() {
                        super::npc_search::draw(
                            context,
                            source_plane,
                            assets.as_ref(),
                            npc_search,
                            &mut runtime.interactive_rects,
                            &mut events.0,
                            &mut trace.0,
                        );
                    }
                }
                crate::ui::WindowId::Shop => {
                    if let Some(shop) = view.shop.as_ref() {
                        super::shop::draw(
                            context,
                            source_plane,
                            assets.as_ref(),
                            shop,
                            &mut runtime.interactive_rects,
                            &mut events.0,
                            &mut trace.0,
                        );
                    }
                }
                crate::ui::WindowId::VendingSeller => {
                    if let Some(vending) = view.vending_seller.as_ref() {
                        super::vending::draw_seller(
                            context,
                            source_plane,
                            assets.as_ref(),
                            &world,
                            vending,
                            &mut runtime.interactive_rects,
                            &mut events.0,
                            &mut trace.0,
                        );
                    }
                }
                crate::ui::WindowId::VendingBuyer => {
                    if let Some(vending) = view.vending_buyer.as_ref() {
                        super::vending::draw_buyer(
                            context,
                            source_plane,
                            assets.as_ref(),
                            &world,
                            vending,
                            &mut runtime.interactive_rects,
                            &mut events.0,
                            &mut trace.0,
                        );
                    }
                }
                crate::ui::WindowId::VendingMessages => {
                    if let Some(messages) = view.vending_messages.as_ref() {
                        super::vending::draw_messages(
                            context,
                            source_plane,
                            assets.as_ref(),
                            messages,
                            &mut runtime.interactive_rects,
                            &mut events.0,
                            &mut trace.0,
                        );
                    }
                }
                crate::ui::WindowId::ActivityHub => {
                    if let Some(hub) = view.activity_hub.as_ref() {
                        let rt = &mut *runtime;
                        super::activity_hub::draw_with_v3(
                            context,
                            source_plane,
                            hub,
                            timeline.now_seconds(),
                            Some(&mut rt.v3_hud),
                            &mut rt.interactive_rects,
                            &mut events.0,
                            &mut trace.0,
                        );
                    }
                }
            }
        }
        super::window_stack::apply(context, &view.windows_open);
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
            if !left_occluded && !v3_modal_open && v3_live.is_some() {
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
        if let Some(inspected) = world.inspected_guild.as_ref() {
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
        runtime.selected_object = super::cursor::selection::next_selection(previous, &world, camera, spot);
        runtime.hide_system_cursor = if crate::runtime_config::is_mobile_hud() {
            false
        } else {
            super::cursor::draw_source(
                context,
                source_plane,
                assets.as_ref(),
                &world,
                (bridge.walker.display_camera(), bridge.walker.view.zoom()),
                (timeline.now_seconds() * 1_000.0).round().max(0.0) as u64,
                &runtime.interactive_rects,
                shop_service,
                view.cursor.is_some() || view.skill_cursor.is_some(),
                &mut trace.0,
            )
        };
        if let Some(cursor) = &view.cursor {
            super::cursor::draw(
                context,
                source_plane,
                cursor,
                &mut runtime.interactive_rects,
                &mut events.0,
                &mut trace.0,
            );
        }
        if let Some(cursor) = &view.skill_cursor {
            super::cursor::draw_skill(
                context,
                source_plane,
                cursor,
                &mut runtime.interactive_rects,
                &mut events.0,
                &mut trace.0,
            );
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
        let fade_rect = if crate::runtime_config::is_mobile_hud() {
            context.viewport_rect()
        } else {
            source_plane.rect
        };
        runtime.interactive_rects.push(fade_rect);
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
