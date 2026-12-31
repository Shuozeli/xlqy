//! Multi-stop Xianxia color palettes per motif for XLQY 3.0
//! titles across all 5 tiers (`0 凡 .. 4 神`).

use bevy_egui::egui::Color32;

use crate::overhead_titles::effects::{effect_colors, EffectColors};
pub(crate) use crate::overhead_titles::effects::seed_f32;
pub use crate::overhead_titles::{classify_motif, TitleMotif};

/// Multi-stop palette driving every visual layer of a title crest.
#[derive(Clone, Copy, Debug)]
pub struct TitlePalette {
    /// Deep plaque interior fill (high contrast behind calligraphy).
    #[allow(dead_code)]
    pub plaque_bg: Color32,
    /// Secondary inner gradient highlight along upper plaque.
    #[allow(dead_code)]
    pub plaque_band: Color32,
    /// Outer metallic rim & wing primary color.
    pub border_outer: Color32,
    /// Inner bright specular filigree & glint color.
    pub border_inner: Color32,
    /// Ambient volumetric aura glow color (RGB used with layered alphas).
    pub aura_rgb: [u8; 3],
    /// Secondary accent color (wings / orbiting trail / mandala contrast).
    pub accent_rgb: [u8; 3],
    /// Main luminous text color.
    pub text_fg: Color32,
    /// Peak breathing highlight text color (for Tier 3/4 pulse).
    pub text_hot: Color32,
    /// Crisp calligraphy outline shadow color.
    pub text_shadow: Color32,
    /// Diagonal metallic sheen ribbon RGB.
    pub sheen_rgb: [u8; 3],
}

/// Build the rich Xianxia color palette for `(motif, tier)`.
pub fn palette_for(motif: TitleMotif, tier: u8) -> TitlePalette {
    let EffectColors { aura: aura_rgb, accent: accent_rgb, sheen: sheen_rgb } =
        effect_colors(motif, tier);
    match motif {
        TitleMotif::SwordSovereign => TitlePalette {
            plaque_bg: Color32::from_rgba_unmultiplied(24, 16, 10, 232),
            plaque_band: Color32::from_rgba_unmultiplied(112, 74, 18, 128),
            border_outer: Color32::from_rgb(255, 206, 76),
            border_inner: Color32::from_rgb(255, 245, 198),
            aura_rgb,
            accent_rgb,
            text_fg: Color32::from_rgb(255, 228, 126),
            text_hot: Color32::from_rgb(255, 252, 224),
            text_shadow: Color32::from_rgb(44, 18, 4),
            sheen_rgb,
        },
        TitleMotif::DragonFlame => TitlePalette {
            plaque_bg: Color32::from_rgba_unmultiplied(34, 10, 12, 236),
            plaque_band: Color32::from_rgba_unmultiplied(146, 36, 22, 134),
            border_outer: Color32::from_rgb(255, 146, 52),
            border_inner: Color32::from_rgb(255, 228, 136),
            aura_rgb,
            accent_rgb,
            text_fg: Color32::from_rgb(255, 218, 122),
            text_hot: Color32::from_rgb(255, 248, 212),
            text_shadow: Color32::from_rgb(48, 6, 4),
            sheen_rgb,
        },
        TitleMotif::CelestialBeast => TitlePalette {
            plaque_bg: Color32::from_rgba_unmultiplied(18, 16, 42, 234),
            plaque_band: Color32::from_rgba_unmultiplied(74, 54, 152, 130),
            border_outer: if tier >= 4 {
                Color32::from_rgb(255, 204, 92)
            } else {
                Color32::from_rgb(188, 132, 255)
            },
            border_inner: Color32::from_rgb(138, 242, 255),
            aura_rgb,
            accent_rgb,
            text_fg: if tier >= 4 {
                Color32::from_rgb(255, 230, 146)
            } else {
                Color32::from_rgb(226, 198, 255)
            },
            text_hot: Color32::from_rgb(232, 252, 255),
            text_shadow: Color32::from_rgb(18, 10, 42),
            sheen_rgb,
        },
        TitleMotif::ImmortalCloud => TitlePalette {
            plaque_bg: Color32::from_rgba_unmultiplied(28, 14, 44, 232),
            plaque_band: Color32::from_rgba_unmultiplied(112, 56, 164, 124),
            border_outer: Color32::from_rgb(214, 146, 255),
            border_inner: Color32::from_rgb(255, 224, 168),
            aura_rgb,
            accent_rgb,
            text_fg: Color32::from_rgb(242, 208, 255),
            text_hot: Color32::from_rgb(255, 246, 255),
            text_shadow: Color32::from_rgb(32, 8, 48),
            sheen_rgb,
        },
        TitleMotif::JadeLotus => {
            if tier >= 3 {
                TitlePalette {
                    plaque_bg: Color32::from_rgba_unmultiplied(38, 14, 28, 232),
                    plaque_band: Color32::from_rgba_unmultiplied(154, 58, 108, 124),
                    border_outer: Color32::from_rgb(255, 164, 206),
                    border_inner: Color32::from_rgb(255, 236, 196),
                    aura_rgb,
                    accent_rgb,
                    text_fg: Color32::from_rgb(255, 222, 236),
                    text_hot: Color32::from_rgb(255, 250, 252),
                    text_shadow: Color32::from_rgb(46, 10, 24),
                    sheen_rgb,
                }
            } else {
                TitlePalette {
                    plaque_bg: Color32::from_rgba_unmultiplied(26, 22, 12, 230),
                    plaque_band: Color32::from_rgba_unmultiplied(120, 94, 34, 118),
                    border_outer: Color32::from_rgb(248, 206, 98),
                    border_inner: Color32::from_rgb(255, 244, 192),
                    aura_rgb,
                    accent_rgb,
                    text_fg: Color32::from_rgb(255, 232, 152),
                    text_hot: Color32::from_rgb(255, 252, 228),
                    text_shadow: Color32::from_rgb(36, 22, 4),
                    sheen_rgb,
                }
            }
        }
        TitleMotif::ImperialWealth => TitlePalette {
            plaque_bg: Color32::from_rgba_unmultiplied(14, 28, 24, 232),
            plaque_band: Color32::from_rgba_unmultiplied(54, 112, 86, 122),
            border_outer: Color32::from_rgb(246, 202, 88),
            border_inner: Color32::from_rgb(164, 255, 214),
            aura_rgb,
            accent_rgb,
            text_fg: Color32::from_rgb(255, 232, 144),
            text_hot: Color32::from_rgb(255, 252, 220),
            text_shadow: Color32::from_rgb(10, 28, 20),
            sheen_rgb,
        },
        TitleMotif::AzureCrystal => TitlePalette {
            plaque_bg: Color32::from_rgba_unmultiplied(12, 24, 42, 228),
            plaque_band: Color32::from_rgba_unmultiplied(44, 102, 168, 118),
            border_outer: Color32::from_rgb(104, 198, 255),
            border_inner: Color32::from_rgb(212, 244, 255),
            aura_rgb,
            accent_rgb,
            text_fg: Color32::from_rgb(198, 236, 255),
            text_hot: Color32::from_rgb(240, 252, 255),
            text_shadow: Color32::from_rgb(8, 20, 42),
            sheen_rgb,
        },
        TitleMotif::CloudJade => {
            if tier >= 1 {
                TitlePalette {
                    plaque_bg: Color32::from_rgba_unmultiplied(14, 30, 24, 220),
                    plaque_band: Color32::from_rgba_unmultiplied(42, 112, 78, 106),
                    border_outer: Color32::from_rgb(98, 226, 148),
                    border_inner: Color32::from_rgb(206, 255, 224),
                    aura_rgb,
                    accent_rgb,
                    text_fg: Color32::from_rgb(176, 248, 198),
                    text_hot: Color32::from_rgb(232, 255, 240),
                    text_shadow: Color32::from_rgb(8, 26, 16),
                    sheen_rgb,
                }
            } else {
                TitlePalette {
                    plaque_bg: Color32::from_rgba_unmultiplied(20, 24, 28, 208),
                    plaque_band: Color32::from_rgba_unmultiplied(64, 72, 82, 86),
                    border_outer: Color32::from_rgb(196, 202, 210),
                    border_inner: Color32::from_rgb(236, 240, 244),
                    aura_rgb,
                    accent_rgb,
                    text_fg: Color32::from_rgb(244, 242, 236),
                    text_hot: Color32::from_rgb(255, 255, 252),
                    text_shadow: Color32::from_rgb(16, 18, 22),
                    sheen_rgb,
                }
            }
        }
    }
}

/// Tier short label (`凡 / 法 / 宝 / 仙 / 神`) and highlight color.
pub fn tier_badge(tier: u8) -> (&'static str, Color32, Color32) {
    match tier {
        0 => (
            xlqy_core::tr!("凡"),
            Color32::from_rgb(212, 218, 224),
            Color32::from_rgba_unmultiplied(92, 102, 114, 96),
        ),
        1 => (
            xlqy_core::tr!("法"),
            Color32::from_rgb(102, 232, 152),
            Color32::from_rgba_unmultiplied(36, 122, 74, 112),
        ),
        2 => (
            xlqy_core::tr!("宝"),
            Color32::from_rgb(108, 202, 255),
            Color32::from_rgba_unmultiplied(34, 96, 162, 120),
        ),
        3 => (
            xlqy_core::tr!("仙"),
            Color32::from_rgb(218, 148, 255),
            Color32::from_rgba_unmultiplied(108, 48, 158, 132),
        ),
        _ => (
            xlqy_core::tr!("神"),
            Color32::from_rgb(255, 212, 88),
            Color32::from_rgba_unmultiplied(166, 94, 18, 148),
        ),
    }
}

pub(crate) fn color32([r, g, b, a]: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

pub(crate) fn rgba(rgb: [u8; 3], alpha: f32) -> Color32 {
    color32(crate::overhead_titles::effects::rgba(rgb, alpha))
}

pub(crate) fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()), mix(a.a(), b.a()))
}
