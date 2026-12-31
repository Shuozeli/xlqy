use std::collections::HashSet;
use std::path::Path;

use xlqy_core::skill_presentation::{VfxHaloPreset, VfxRenderLayer, DEFAULT_VFX_HALO_PRESET};

use super::actor::held_pose_stays;
use super::active_vfx_halo_params;

#[test]
fn a_held_pose_goes_when_its_monster_is_out_of_view() {
    // Arrange
    let visible: HashSet<&str> = ["monster/1"].into();
    let held = ["actor.player.local", "monster/1", "monster/2"];

    // Act
    let kept: Vec<&str> = held
        .into_iter()
        .filter(|key| held_pose_stays(key, &visible))
        .collect();

    // Assert
    assert_eq!(kept, ["actor.player.local", "monster/1"]);
}

#[test]
fn active_vfx_halo_params_matches_col5_default_and_skill_vfx_only() {
    let params = active_vfx_halo_params();
    assert_eq!(DEFAULT_VFX_HALO_PRESET, VfxHaloPreset::SoftCut31Pow16);
    assert!((params.alpha_cut - 31.0 / 255.0).abs() < 1e-6);
    assert!((params.alpha_gamma - 1.6).abs() < 1e-6);
    assert!(params.is_active());
    assert!(VfxRenderLayer::SkillVfx.uses_vfx_halo_shader());
    assert!(!VfxRenderLayer::Actor.uses_vfx_halo_shader());
    assert!(!VfxRenderLayer::Terrain.uses_vfx_halo_shader());
    assert!(!VfxRenderLayer::Ui.uses_vfx_halo_shader());
}

#[test]
fn world_stage_wires_vfx_halo_layer_and_shader_modulate() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let world_stage =
        std::fs::read_to_string(root.join("mobile/godot/scripts/WorldStage.gd")).unwrap();
    assert!(world_stage.contains("VfxHalo.material()"));
    assert!(world_stage.contains("draw_world_vfx(_vfx)"));
    assert!(world_stage.contains("vfx_halo_params"));
    assert!(world_stage.contains("VfxHalo.apply_params"));

    let shader =
        std::fs::read_to_string(root.join("mobile/godot/shaders/vfx_halo.gdshader")).unwrap();
    assert!(shader.contains("varying vec4 v_modulate;"));
    assert!(shader.contains("COLOR = vec4(sample_col.rgb, out_alpha) * v_modulate;"));
}
