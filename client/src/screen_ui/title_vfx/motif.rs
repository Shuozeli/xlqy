//! Motif classification and multi-stop Xianxia color palettes for XLQY 3.0
//! titles across all 5 tiers (`0 凡 .. 4 神`).

use bevy_egui::egui::Color32;

/// Distinct visual school driving crest geometry, wing silhouette, aura color,
/// and rising particle style.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TitleMotif {
    /// 御剑凌霄（通天剑圣 / 凌霄尊者）— imperial gold Bagua + crossed flying swords + gold sword-gleam sparks.
    SwordSovereign,
    /// 炎龙镇世（五神镇压者 / 魔尊克星 / 绝世神匠）— molten crimson-gold dragon flame wings + volcanic embers.
    DragonFlame,
    /// 万兽星轨（万兽至尊 / 神兽之主 / 御风仙尊 / 灵兽知己）— cosmic indigo-gold dual starlight orbits + spirit pearls.
    CelestialBeast,
    /// 紫霄仙箓（四飞登仙 / 登峰造极 / 天命打宝人）— royal violet-gold auspicious cloud wings + lavender stardust.
    ImmortalCloud,
    /// 莲华金身（神仙眷侣 / 金身护体）— blooming lotus halo + drifting luminous petals.
    JadeLotus,
    /// 富甲九州（富甲九州 / 江南巨贾 / 点石成金）— obsidian-jade imperial treasury seal + gleaming coin glints.
    ImperialWealth,
    /// 沧澜宝印（三飞问道 / 破界者 / 摘星问道）— sapphire crystal finials + frost-azure light sweep.
    AzureCrystal,
    /// 素云翠灵（初入仙途 / 华中试炼者 / 登云客）— restrained mist-jade / emerald scroll crest.
    CloudJade,
}

impl TitleMotif {
    /// Localized Chinese label for the motif chip inside `称号图鉴`.
    pub fn school_label(self) -> &'static str {
        match self {
            Self::SwordSovereign => xlqy_core::tr!("御剑凌霄"),
            Self::DragonFlame => xlqy_core::tr!("炎龙镇世"),
            Self::CelestialBeast => xlqy_core::tr!("万兽星轨"),
            Self::ImmortalCloud => xlqy_core::tr!("紫霄仙箓"),
            Self::JadeLotus => xlqy_core::tr!("莲华金身"),
            Self::ImperialWealth => xlqy_core::tr!("瑞金宝玺"),
            Self::AzureCrystal => xlqy_core::tr!("沧澜玉印"),
            Self::CloudJade => xlqy_core::tr!("素云清韵"),
        }
    }

    /// Concise description of the visual effects shown for this motif.
    pub fn vfx_summary(self, tier: u8) -> &'static str {
        match (self, tier) {
            (Self::SwordSovereign, 4..) => {
                xlqy_core::tr!("御剑八卦金阵 · 凤羽金翼 · 三维流光彗星 · 脚底剑阵")
            }
            (Self::SwordSovereign, _) => {
                xlqy_core::tr!("飞剑仙芒 · 紫金祥云翼 · 流光环绕 · 脚底灵环")
            }
            (Self::DragonFlame, 4..) => {
                xlqy_core::tr!("炎龙烈焰双翼 · 熔金龙纹冠 · 星火迸溅 · 脚底炎阵")
            }
            (Self::DragonFlame, _) => {
                xlqy_core::tr!("赤焰流光翼 · 烈火灵尘 · 暗金龙印 · 脚底赤环")
            }
            (Self::CelestialBeast, 4..) => {
                xlqy_core::tr!("双星轨神兽环 · 紫金羽翼 · 灵珠巡游 · 脚底星阵")
            }
            (Self::CelestialBeast, _) => {
                xlqy_core::tr!("星轨仙光 · 青紫灵珠 · 流光云纹")
            }
            (Self::ImmortalCloud, _) => {
                xlqy_core::tr!("紫霄祥云双翼 · 仙莲星芒 · 虹彩扫光 · 脚底仙环")
            }
            (Self::JadeLotus, _) => {
                xlqy_core::tr!("盛放莲华光轮 · 霓霞花瓣飘落 · 金粉星辉")
            }
            (Self::ImperialWealth, _) => {
                xlqy_core::tr!("鎏金玉玺纹 · 瑞金扫光 · 星辰金芒")
            }
            (Self::AzureCrystal, _) => {
                xlqy_core::tr!("沧澜冰晶双锋 · 碧蓝流光扫影 · 星屑飘散")
            }
            (Self::CloudJade, 1..) => xlqy_core::tr!("翠玉云纹牌 · 青灵微尘"),
            (Self::CloudJade, _) => xlqy_core::tr!("素玉云印 · 典雅银边"),
        }
    }
}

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

/// Infer a title's dedicated VFX motif from its title ID / Chinese name and
/// tier. Works identically for local & remote players even when only the
/// active title name and tier are carried on the wire.
pub fn classify_motif(id_or_name: &str, tier: u8) -> TitleMotif {
    let s = id_or_name.trim();
    if s.contains("tower_weekly_rank1")
        || s.contains("tower_weekly_top3")
        || s.contains(xlqy_core::tr!("剑圣"))
        || s.contains(xlqy_core::tr!("凌霄"))
    {
        return TitleMotif::SwordSovereign;
    }
    if s.contains("boss_slayer")
        || s.contains("triple_gold")
        || s.contains(xlqy_core::tr!("镇压"))
        || s.contains(xlqy_core::tr!("魔尊"))
        || s.contains(xlqy_core::tr!("神匠"))
    {
        return TitleMotif::DragonFlame;
    }
    if s.contains("mythic_pet")
        || s.contains("rare_pet")
        || s.contains("affix_mount")
        || s.contains(xlqy_core::tr!("万兽"))
        || s.contains(xlqy_core::tr!("神兽"))
        || s.contains(xlqy_core::tr!("灵兽"))
        || s.contains(xlqy_core::tr!("御风"))
    {
        return TitleMotif::CelestialBeast;
    }
    if s.contains("eternal_bond")
        || s.contains("immortal_pill")
        || s.contains(xlqy_core::tr!("眷侣"))
        || s.contains(xlqy_core::tr!("金身"))
    {
        return TitleMotif::JadeLotus;
    }
    if s.contains("wealth")
        || s.contains("stall")
        || s.contains("recycle")
        || s.contains(xlqy_core::tr!("富甲"))
        || s.contains(xlqy_core::tr!("巨贾"))
        || s.contains(xlqy_core::tr!("成金"))
    {
        return TitleMotif::ImperialWealth;
    }
    if s.contains("ascension_4")
        || s.contains("tower_floor_30")
        || s.contains("first_divine")
        || s.contains(xlqy_core::tr!("登仙"))
        || s.contains(xlqy_core::tr!("登峰"))
        || s.contains(xlqy_core::tr!("天命"))
    {
        return TitleMotif::ImmortalCloud;
    }
    match tier {
        4.. => TitleMotif::SwordSovereign,
        3 => TitleMotif::ImmortalCloud,
        2 => TitleMotif::AzureCrystal,
        _ => TitleMotif::CloudJade,
    }
}

/// Build the rich Xianxia color palette for `(motif, tier)`.
pub fn palette_for(motif: TitleMotif, tier: u8) -> TitlePalette {
    match motif {
        TitleMotif::SwordSovereign => TitlePalette {
            plaque_bg: Color32::from_rgba_unmultiplied(24, 16, 10, 232),
            plaque_band: Color32::from_rgba_unmultiplied(112, 74, 18, 128),
            border_outer: Color32::from_rgb(255, 206, 76),
            border_inner: Color32::from_rgb(255, 245, 198),
            aura_rgb: [255, 196, 56],
            accent_rgb: [255, 128, 42],
            text_fg: Color32::from_rgb(255, 228, 126),
            text_hot: Color32::from_rgb(255, 252, 224),
            text_shadow: Color32::from_rgb(44, 18, 4),
            sheen_rgb: [255, 250, 214],
        },
        TitleMotif::DragonFlame => TitlePalette {
            plaque_bg: Color32::from_rgba_unmultiplied(34, 10, 12, 236),
            plaque_band: Color32::from_rgba_unmultiplied(146, 36, 22, 134),
            border_outer: Color32::from_rgb(255, 146, 52),
            border_inner: Color32::from_rgb(255, 228, 136),
            aura_rgb: [255, 86, 34],
            accent_rgb: [255, 204, 68],
            text_fg: Color32::from_rgb(255, 218, 122),
            text_hot: Color32::from_rgb(255, 248, 212),
            text_shadow: Color32::from_rgb(48, 6, 4),
            sheen_rgb: [255, 234, 168],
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
            aura_rgb: if tier >= 4 { [248, 182, 82] } else { [152, 108, 255] },
            accent_rgb: [84, 232, 255],
            text_fg: if tier >= 4 {
                Color32::from_rgb(255, 230, 146)
            } else {
                Color32::from_rgb(226, 198, 255)
            },
            text_hot: Color32::from_rgb(232, 252, 255),
            text_shadow: Color32::from_rgb(18, 10, 42),
            sheen_rgb: [198, 248, 255],
        },
        TitleMotif::ImmortalCloud => TitlePalette {
            plaque_bg: Color32::from_rgba_unmultiplied(28, 14, 44, 232),
            plaque_band: Color32::from_rgba_unmultiplied(112, 56, 164, 124),
            border_outer: Color32::from_rgb(214, 146, 255),
            border_inner: Color32::from_rgb(255, 224, 168),
            aura_rgb: [194, 112, 255],
            accent_rgb: [255, 196, 118],
            text_fg: Color32::from_rgb(242, 208, 255),
            text_hot: Color32::from_rgb(255, 246, 255),
            text_shadow: Color32::from_rgb(32, 8, 48),
            sheen_rgb: [248, 218, 255],
        },
        TitleMotif::JadeLotus => {
            if tier >= 3 {
                TitlePalette {
                    plaque_bg: Color32::from_rgba_unmultiplied(38, 14, 28, 232),
                    plaque_band: Color32::from_rgba_unmultiplied(154, 58, 108, 124),
                    border_outer: Color32::from_rgb(255, 164, 206),
                    border_inner: Color32::from_rgb(255, 236, 196),
                    aura_rgb: [255, 126, 186],
                    accent_rgb: [255, 212, 132],
                    text_fg: Color32::from_rgb(255, 222, 236),
                    text_hot: Color32::from_rgb(255, 250, 252),
                    text_shadow: Color32::from_rgb(46, 10, 24),
                    sheen_rgb: [255, 232, 244],
                }
            } else {
                TitlePalette {
                    plaque_bg: Color32::from_rgba_unmultiplied(26, 22, 12, 230),
                    plaque_band: Color32::from_rgba_unmultiplied(120, 94, 34, 118),
                    border_outer: Color32::from_rgb(248, 206, 98),
                    border_inner: Color32::from_rgb(255, 244, 192),
                    aura_rgb: [248, 198, 86],
                    accent_rgb: [120, 238, 198],
                    text_fg: Color32::from_rgb(255, 232, 152),
                    text_hot: Color32::from_rgb(255, 252, 228),
                    text_shadow: Color32::from_rgb(36, 22, 4),
                    sheen_rgb: [255, 246, 198],
                }
            }
        }
        TitleMotif::ImperialWealth => TitlePalette {
            plaque_bg: Color32::from_rgba_unmultiplied(14, 28, 24, 232),
            plaque_band: Color32::from_rgba_unmultiplied(54, 112, 86, 122),
            border_outer: Color32::from_rgb(246, 202, 88),
            border_inner: Color32::from_rgb(164, 255, 214),
            aura_rgb: [242, 194, 72],
            accent_rgb: [94, 238, 178],
            text_fg: Color32::from_rgb(255, 232, 144),
            text_hot: Color32::from_rgb(255, 252, 220),
            text_shadow: Color32::from_rgb(10, 28, 20),
            sheen_rgb: [255, 246, 196],
        },
        TitleMotif::AzureCrystal => TitlePalette {
            plaque_bg: Color32::from_rgba_unmultiplied(12, 24, 42, 228),
            plaque_band: Color32::from_rgba_unmultiplied(44, 102, 168, 118),
            border_outer: Color32::from_rgb(104, 198, 255),
            border_inner: Color32::from_rgb(212, 244, 255),
            aura_rgb: [76, 178, 255],
            accent_rgb: [164, 238, 255],
            text_fg: Color32::from_rgb(198, 236, 255),
            text_hot: Color32::from_rgb(240, 252, 255),
            text_shadow: Color32::from_rgb(8, 20, 42),
            sheen_rgb: [216, 246, 255],
        },
        TitleMotif::CloudJade => {
            if tier >= 1 {
                TitlePalette {
                    plaque_bg: Color32::from_rgba_unmultiplied(14, 30, 24, 220),
                    plaque_band: Color32::from_rgba_unmultiplied(42, 112, 78, 106),
                    border_outer: Color32::from_rgb(98, 226, 148),
                    border_inner: Color32::from_rgb(206, 255, 224),
                    aura_rgb: [82, 214, 134],
                    accent_rgb: [168, 248, 196],
                    text_fg: Color32::from_rgb(176, 248, 198),
                    text_hot: Color32::from_rgb(232, 255, 240),
                    text_shadow: Color32::from_rgb(8, 26, 16),
                    sheen_rgb: [204, 255, 224],
                }
            } else {
                TitlePalette {
                    plaque_bg: Color32::from_rgba_unmultiplied(20, 24, 28, 208),
                    plaque_band: Color32::from_rgba_unmultiplied(64, 72, 82, 86),
                    border_outer: Color32::from_rgb(196, 202, 210),
                    border_inner: Color32::from_rgb(236, 240, 244),
                    aura_rgb: [196, 208, 220],
                    accent_rgb: [224, 230, 238],
                    text_fg: Color32::from_rgb(244, 242, 236),
                    text_hot: Color32::from_rgb(255, 255, 252),
                    text_shadow: Color32::from_rgb(16, 18, 22),
                    sheen_rgb: [240, 244, 250],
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

/// Deterministic lightweight hash (`0.0..1.0`) for zero-alloc particle seeds.
pub(crate) fn seed_f32(seed: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9E37_79B9);
    x ^= x >> 16;
    x = x.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 13;
    (x & 0x00FF_FFFF) as f32 / 16_777_216.0
}

pub(crate) fn rgba(rgb: [u8; 3], alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        rgb[0],
        rgb[1],
        rgb[2],
        (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

pub(crate) fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()), mix(a.a(), b.a()))
}
