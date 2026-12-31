//! egui-owned screen-space presentation.
//!
//! Bevy's world renderer remains the sole owner of maps, actors, world
//! overlays, and VFX. This module only adapts the typed UI model to immediate
//! mode screen surfaces.

pub mod activity_hub;
pub mod alchemy_filter;
mod answer_note;
pub mod asset_progress;
pub mod assets;
pub mod assistant;
pub mod camera;
pub mod character;
pub mod chat_popup;
pub mod cp_hud;
pub mod cursor;
pub mod daily_panel;
pub mod dialogue;
pub mod equipment_inlay;
pub mod equipment_recycle;
pub mod equipment_refine;
pub mod equipment_upgrade;
pub mod equipment_workshop;
pub mod fade;
pub mod fonts;
pub mod frame;
pub mod gacha_wheel;
pub(crate) mod glass;
pub(crate) mod guide_link;
pub mod guild;
pub mod hud;
pub mod image_locale;
pub mod ime;
pub mod inventory;
#[cfg(test)]
mod i18n_switch_tests;
#[cfg(test)]
mod item_hint_ratchet_tests;
pub mod level_tip;
pub mod life_skill;
pub mod loading_placeholder;
pub(crate) mod loading_ring;
pub mod local_images;
pub mod feedback;
pub mod mailbox;
pub mod map_guide;
pub mod npc_search;
pub mod player_log;
mod pregame_capture;
pub mod ranking;
pub mod root;
pub mod session;
pub mod shop;
pub mod skills;
pub mod slot_aura;
pub mod social;
pub mod source_label;
pub mod source_list_box;
pub mod source_text;
pub mod standby;
pub mod storage;
pub mod system;
pub mod tasks;
mod texture_census;
mod block_textures;
mod texture_copies;
mod texture_mips;
pub mod texture_warm;
pub mod title_vfx;
pub mod titles_ui;
mod texture_bind_groups;
mod touch;
pub mod trade;
pub mod v3_panels;
pub mod vending;
mod window_stack;

pub use texture_census::{texture_census, TextureCensus};

use bevy::prelude::*;
use bevy_egui::{egui, EguiGlobalSettings, EguiPlugin, EguiPrimaryContextPass};
use xlqy_testkit::UiRenderTree;

#[derive(Resource, Clone, Debug)]
pub struct ScreenUiTrace(pub UiRenderTree);

impl Default for ScreenUiTrace {
    fn default() -> Self {
        Self(UiRenderTree {
            logical_size: [800, 600],
            nodes: Vec::new(),
            coverage: Default::default(),
        })
    }
}

#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct ScreenInputCapture {
    pub pointer: bool,
    pub keyboard: bool,
    pub wheel: bool,
    /// Interactive screen-space rectangles from the latest complete egui
    /// tree. World input tests its current cursor against these rectangles
    /// instead of trusting the position-dependent `pointer` bit from a prior
    /// schedule pass.
    pub pointer_rects: Vec<egui::Rect>,
}

impl ScreenInputCapture {
    /// Screen views claim only their actual interactive rectangle. An empty
    /// egui frame must never capture the world viewport.
    pub fn claim_pointer_rect(&mut self, context: &egui::Context, rect: egui::Rect) {
        self.pointer_rects.push(rect);
        if context
            .pointer_latest_pos()
            .is_some_and(|position| rect.contains(position))
        {
            self.pointer = true;
            self.wheel |= context.input(|input| input.smooth_scroll_delta != egui::Vec2::ZERO);
        }
    }

    pub fn contains_point(&self, x: f32, y: f32) -> bool {
        let position = egui::pos2(x, y);
        self.pointer_rects
            .iter()
            .any(|rect| rect.contains(position))
    }
}

pub struct ScreenUiPlugin;

impl Plugin for ScreenUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(EguiPlugin {
            // WebGL2 has no texture binding arrays: bevy_egui would warn on
            // every start and fall back to one bind group per texture anyway.
            #[cfg(target_arch = "wasm32")]
            bindless_mode_array_size: None,
            ..Default::default()
        })
            // The primary context lives on the dedicated screen-UI camera,
            // never on the world camera (see `camera`).
            .insert_resource(EguiGlobalSettings {
                auto_create_primary_context: false,
                ..Default::default()
            })
            .add_systems(
                PostStartup,
                camera::spawn_ui_camera.in_set(crate::runtime_config::world_compositing::CamerasReady),
            )
            // After EguiPlugin: replaces its per-frame bind group rebuild.
            .add_plugins(texture_bind_groups::TextureBindGroupsPlugin)
            .add_plugins(ime::ImePlugin)
            .add_plugins(touch::TouchPlugin)
            .add_plugins(fonts::outline::TextOutlinePlugin)
            .add_plugins(texture_mips::TextureMipsPlugin)
            .add_plugins(block_textures::BlockTexturesPlugin)
            .init_resource::<ScreenInputCapture>()
            .init_resource::<ScreenUiTrace>()
            .init_resource::<hud::minimap::search::MinimapSearch>()
            .init_resource::<assets::ScreenAssets>()
            .init_resource::<dialogue::DialogueState>()
            .init_resource::<fade::ScreenFadeState>()
            .init_resource::<root::ScreenUiRuntime>()
            .init_resource::<texture_warm::TextureWarm>()
            // 帧率上限 from the 系统设置 window.
            .add_systems(
                Update,
                (
                    crate::runtime::frame_cap::apply_setting,
                    hud::fireworks::keep_time.run_if(crate::runtime::window_idle::undrawn),
                ),
            )
            .add_systems(
                EguiPrimaryContextPass,
                (
                    root::screen_frame,
                    texture_warm::warm_textures.after(root::screen_frame),
                    asset_progress::draw_system.after(root::screen_frame),
                    cursor::system_cursor::sync_system_cursor.after(root::screen_frame),
                ),
            );
    }
}
