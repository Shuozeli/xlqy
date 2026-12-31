//! Which visual school a title belongs to.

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

/// Infer a title's dedicated VFX motif from its title ID / Chinese name and
/// tier. Works identically for local & remote players even when only the
/// active title name and tier are carried on the wire.
pub fn classify_motif(id_or_name: &str, tier: u8) -> TitleMotif {
    let s = id_or_name.trim();
    if s.contains("tower_weekly_rank1")
        || s.contains("tower_weekly_top3")
        || s.contains("剑圣")
        || s.contains("凌霄")
    {
        return TitleMotif::SwordSovereign;
    }
    if s.contains("boss_slayer")
        || s.contains("triple_gold")
        || s.contains("镇压")
        || s.contains("魔尊")
        || s.contains("神匠")
    {
        return TitleMotif::DragonFlame;
    }
    if s.contains("mythic_pet")
        || s.contains("rare_pet")
        || s.contains("affix_mount")
        || s.contains("万兽")
        || s.contains("神兽")
        || s.contains("灵兽")
        || s.contains("御风")
    {
        return TitleMotif::CelestialBeast;
    }
    if s.contains("eternal_bond")
        || s.contains("immortal_pill")
        || s.contains("眷侣")
        || s.contains("金身")
    {
        return TitleMotif::JadeLotus;
    }
    if s.contains("wealth")
        || s.contains("stall")
        || s.contains("recycle")
        || s.contains("富甲")
        || s.contains("巨贾")
        || s.contains("成金")
    {
        return TitleMotif::ImperialWealth;
    }
    if s.contains("ascension_4")
        || s.contains("tower_floor_30")
        || s.contains("first_divine")
        || s.contains("登仙")
        || s.contains("登峰")
        || s.contains("天命")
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
