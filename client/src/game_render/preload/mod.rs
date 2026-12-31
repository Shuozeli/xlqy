//! Up-front loading of visuals that otherwise load on first use: the
//! ground-click marker, the local character's common clips in every
//! direction, and whole skill-effect sets. The egui sets (HUD, cursors,
//! cooldown sweep, dialogue, skill icons) are warmed by
//! `screen_ui::texture_warm`.

mod effect_lru;
pub(crate) mod player_frames;
pub(crate) mod skill_effects;

use bevy::prelude::*;

/// Strong handles for small Bevy image sets used by every map.
#[derive(Resource, Default)]
pub(crate) struct StaticWarm {
    handles: Vec<Handle<Image>>,
    art: Option<crate::runtime_config::art_set::Look>,
}

/// The nine ground-click marker frames (9 x 300 x 300 RGBA = 3.1 MiB) and
/// the 41 small KmHurtEffect digit/label images.
pub(crate) fn static_urls() -> Vec<String> {
    (0..super::vfx::click_marker::FRAME_COUNT)
        .map(|frame| super::vfx::click_marker::frame_path(frame))
        .chain(super::hurt_numbers::all_paths())
        .map(|path| crate::runtime_config::asset_urls::static_asset_url(&path))
        .map(crate::runtime_config::art_set::address)
        .collect()
}

/// Loads them at the start and again when the player picks other pictures.
fn warm_static_images(assets: Res<AssetServer>, mut warm: ResMut<StaticWarm>) {
    let art = crate::runtime_config::art_set::look();
    if warm.art == Some(art) {
        return;
    }
    warm.art = Some(art);
    warm.handles = static_urls()
        .into_iter()
        .map(|url| crate::runtime_config::asset_urls::load_runtime_image(&assets, url))
        .collect();
}

pub(crate) struct PreloadPlugin;

impl Plugin for PreloadPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<StaticWarm>()
            .init_resource::<player_frames::PlayerWarm>()
            .init_resource::<skill_effects::SkillEffectSets>()
            .add_systems(Startup, warm_static_images)
            .add_systems(
                Update,
                (
                    warm_static_images,
                    player_frames::warm_player_frames,
                    skill_effects::preload_skill_effects
                        .after(super::vfx::advance_vfx)
                        .before(super::WorldFrameSet::Projection),
                )
                    .run_if(crate::runtime::window_idle::drawn),
            );
    }
}
