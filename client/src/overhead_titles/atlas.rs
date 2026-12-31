//! The baked title lettering: one distance-field cell per title, made by
//! `tools/bake_v3_art_atlases.py`.

use super::TitleMotif;

const ATLAS_COLS: u32 = 2;
const ATLAS_ROWS: u32 = 12;

pub const TITLES_SDF_PNG: &[u8] = include_bytes!("art/titles_sdf_atlas.png");

/// Return `(u0, v0, u_span, v_span)` into the 2×12 title atlas if `title` is
/// baked. The lettering is Chinese: in another language the title is text.
pub fn title_atlas_cell_uv(title: &str) -> Option<[f32; 4]> {
    if xlqy_core::i18n::ui_locale() != xlqy_core::i18n::Locale::ZhCn {
        return None;
    }
    let trimmed = title.trim();
    let canonical = [
        "初入仙途",
        "三飞问道",
        "四飞登仙",
        "神仙眷侣",
        "华中试炼者",
        "天命打宝人",
        "绝世神匠",
        "魔尊克星",
        "五神镇压者",
        "登云客",
        "破界者",
        "登峰造极",
        "摘星问道",
        "凌霄尊者",
        "通天剑圣",
        "灵兽知己",
        "神兽之主",
        "万兽至尊",
        "御风仙尊",
        "点石成金",
        "金身护体",
        "江南巨贾",
        "富甲九州",
        "仙侣故人",
    ];
    let idx = canonical.iter().position(|&n| n == trimmed)? as u32;
    let col = idx % ATLAS_COLS;
    let row = idx / ATLAS_COLS;
    let du = 1.0 / ATLAS_COLS as f32;
    let dv = 1.0 / ATLAS_ROWS as f32;
    Some([col as f32 * du, row as f32 * dv, du, dv])
}

/// Map a title & motif to one of the 5 WGSL mathematical VFX shader modes:
/// `0` = 龙炎神火 (Domain-Warped FBM Fire)
/// `1` = 九霄神雷 (Voronoi Thunder + Twin Harmonic Bolts)
/// `2` = 御剑仙轮 (Polar God-Rays + Rotating Mandala)
/// `3` = 鸿蒙幻彩 (Inigo Quilez Cosine Rainbow Prism)
/// `4` = 冰魄寒霜 (Voronoi Frost Facets + Jade Mist)
pub fn shader_mode_for_title(title: &str, motif: TitleMotif, tier: u8) -> u32 {
    if title.contains("魔尊") || title.contains("破界") {
        return 1;
    }
    if title.contains("五神") {
        return 0;
    }
    if title.contains("绝世") || title.contains("万兽") {
        return 3;
    }
    match motif {
        TitleMotif::DragonFlame => 0,
        TitleMotif::AzureCrystal => 1,
        TitleMotif::SwordSovereign | TitleMotif::ImperialWealth => 2,
        TitleMotif::CelestialBeast => 3,
        TitleMotif::ImmortalCloud | TitleMotif::JadeLotus | TitleMotif::CloudJade => {
            if tier >= 4 {
                2
            } else {
                4
            }
        }
    }
}
