//! Parameterized skill-VFX alpha-halo removal configuration (3.0.8).
//!
//! Legacy skill effect sprites carry a low-alpha grey/black fringe ring when
//! drawn with standard alpha blending (see A/B comparison `vfx_halo_ab_highcut`:
//! Col 5 `Cut<=31 + pow1.6` vs Col 6 `Cut<=47 + pow1.8`).
//!
//! This module is the single source of truth shared by:
//! - Desktop/Web Bevy WGSL shader (`client/src/game_render/vfx/vfx_halo.wgsl`)
//! - Mobile Godot shader (`mobile/godot/shaders/vfx_halo.gdshader`)
//!
//! Scope invariant: applied **strictly to skill VFX sprites** — never to
//! actors, monsters, terrain, scene objects, or UI elements.

/// Named presets from the 3.0.8 skill-VFX halo removal A/B comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VfxHaloPreset {
    /// Passthrough (`alpha_cut = 0`, `alpha_gamma = 1.0`) — original blending.
    Off,
    /// A/B Col 5 (`Cut<=31 + pow1.6`): conservative halo cleanup that keeps
    /// faint spell wisps intact.
    #[default]
    SoftCut31Pow16,
    /// A/B Col 6 (`Cut<=47 + pow1.8`): stronger fringe cutoff for crispest
    /// edges against dark terrain.
    SoftCut47Pow18,
}

/// Single-point default switch ready to freeze once the final Col 5 vs Col 6
/// choice is confirmed.
pub const DEFAULT_VFX_HALO_PRESET: VfxHaloPreset = VfxHaloPreset::SoftCut31Pow16;

/// Continuous shader uniforms `(alpha_cut, alpha_gamma)` shared across WGSL
/// and Godot CanvasItem shaders.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VfxHaloParams {
    /// Normalized alpha threshold `[0.0, 0.5]` below which pixels are cut to 0.
    pub alpha_cut: f32,
    /// Power curve exponent applied to the remapped alpha (`>= 0.5`).
    pub alpha_gamma: f32,
}

impl Default for VfxHaloParams {
    fn default() -> Self {
        DEFAULT_VFX_HALO_PRESET.params()
    }
}

impl VfxHaloPreset {
    pub const fn params(self) -> VfxHaloParams {
        match self {
            Self::Off => VfxHaloParams {
                alpha_cut: 0.0,
                alpha_gamma: 1.0,
            },
            Self::SoftCut31Pow16 => VfxHaloParams {
                alpha_cut: 31.0 / 255.0,
                alpha_gamma: 1.6,
            },
            Self::SoftCut47Pow18 => VfxHaloParams {
                alpha_cut: 47.0 / 255.0,
                alpha_gamma: 1.8,
            },
        }
    }
}

impl VfxHaloParams {
    /// Clamp arbitrary runtime/config parameters into a safe shader domain.
    pub fn sanitized(self) -> Self {
        let alpha_cut = if self.alpha_cut.is_finite() {
            self.alpha_cut.clamp(0.0, 0.5)
        } else {
            0.0
        };
        let alpha_gamma = if self.alpha_gamma.is_finite() {
            self.alpha_gamma.clamp(0.5, 4.0)
        } else {
            1.0
        };
        Self {
            alpha_cut,
            alpha_gamma,
        }
    }

    /// True when this config changes alpha output (i.e. not passthrough).
    pub fn is_active(self) -> bool {
        let p = self.sanitized();
        p.alpha_cut > 0.0001 || (p.alpha_gamma - 1.0).abs() > 0.0001
    }

    /// Packed std140 uniform: `[alpha_cut, inv_range, alpha_gamma, discard_epsilon]`.
    pub fn to_uniform_vec4(self) -> [f32; 4] {
        let p = self.sanitized();
        let inv_range = 1.0 / (1.0 - p.alpha_cut).max(0.0001);
        [p.alpha_cut, inv_range, p.alpha_gamma, 0.001]
    }

    /// Exact CPU reference matching both `vfx_halo.wgsl` and `vfx_halo.gdshader`.
    pub fn apply_alpha(self, alpha: f32) -> f32 {
        if !alpha.is_finite() || alpha <= 0.0 {
            return 0.0;
        }
        let p = self.sanitized();
        if alpha <= p.alpha_cut {
            return 0.0;
        }
        let remapped = ((alpha - p.alpha_cut) / (1.0 - p.alpha_cut).max(0.0001)).clamp(0.0, 1.0);
        let out = remapped.powf(p.alpha_gamma);
        if out <= 0.001 {
            0.0
        } else {
            out
        }
    }
}

/// Drawable layer classification ensuring halo removal never leaks onto
/// actors, monsters, terrain, scene objects, or UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VfxRenderLayer {
    SkillVfx,
    Actor,
    Terrain,
    SceneObject,
    Ui,
}

impl VfxRenderLayer {
    /// Only `SkillVfx` may use the alpha-halo removal shader.
    pub const fn uses_vfx_halo_shader(self) -> bool {
        matches!(self, Self::SkillVfx)
    }
}

/// Compute the center position of a scaled unit quad `(width, height)` in
/// Bevy Y-up space so that its anchor `(anchor_x, anchor_y)` sits on `(x, y)`.
/// Matches `Sprite` + `Anchor(Vec2::new(anchor_x, anchor_y))` placement.
pub fn vfx_quad_center(x: f32, y: f32, width: f32, height: f32, anchor: [f32; 2]) -> [f32; 2] {
    [x - anchor[0] * width, y - anchor[1] * height]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_preset_is_passthrough_and_inactive() {
        let p = VfxHaloPreset::Off.params();
        assert!(!p.is_active());
        assert_eq!(p.apply_alpha(0.0), 0.0);
        assert!((p.apply_alpha(0.5) - 0.5).abs() < 1e-6);
        assert!((p.apply_alpha(1.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn col5_and_col6_presets_cut_low_alpha_halo_and_preserve_solid_core() {
        let col5 = VfxHaloPreset::SoftCut31Pow16.params();
        let col6 = VfxHaloPreset::SoftCut47Pow18.params();
        assert!(col5.is_active());
        assert!(col6.is_active());

        // Low-alpha dark halo rings are cleanly eliminated.
        assert_eq!(col5.apply_alpha(31.0 / 255.0), 0.0);
        assert_eq!(col6.apply_alpha(47.0 / 255.0), 0.0);
        // Col 5 preserves mid-low alpha (> 31/255) that Col 6 cuts.
        assert!(col5.apply_alpha(45.0 / 255.0) > 0.0);
        assert_eq!(col6.apply_alpha(45.0 / 255.0), 0.0);
        // Solid bright cores remain untouched at 1.0.
        assert!((col5.apply_alpha(1.0) - 1.0).abs() < 1e-6);
        assert!((col6.apply_alpha(1.0) - 1.0).abs() < 1e-6);

        // Monotonically non-decreasing across the full 0..=255 alpha ramp.
        for params in [col5, col6] {
            let mut prev = 0.0f32;
            for byte in 0..=255u8 {
                let next = params.apply_alpha(f32::from(byte) / 255.0);
                assert!(next >= prev && next <= 1.0);
                prev = next;
            }
        }
    }

    #[test]
    fn halo_shader_applies_strictly_to_skill_vfx_layer() {
        assert!(VfxRenderLayer::SkillVfx.uses_vfx_halo_shader());
        assert!(!VfxRenderLayer::Actor.uses_vfx_halo_shader());
        assert!(!VfxRenderLayer::Terrain.uses_vfx_halo_shader());
        assert!(!VfxRenderLayer::SceneObject.uses_vfx_halo_shader());
        assert!(!VfxRenderLayer::Ui.uses_vfx_halo_shader());
    }

    #[test]
    fn quad_center_matches_bevy_sprite_anchor_semantics() {
        // Center anchor -> unchanged.
        assert_eq!(vfx_quad_center(100.0, 200.0, 320.0, 240.0, [0.0, 0.0]), [100.0, 200.0]);
        // Top-left anchor (-0.5, +0.5) -> quad center shifts (+w/2, -h/2).
        assert_eq!(
            vfx_quad_center(100.0, 200.0, 320.0, 240.0, [-0.5, 0.5]),
            [260.0, 80.0]
        );
    }
}
