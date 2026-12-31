//! The 24-hour enchantments.

/// An enchantment as the server's equipment rules (`data/v3`) have it. The tests
/// compare the two.
#[derive(Clone, Debug)]
pub struct Enchant {
    pub id: &'static str,
    pub title: &'static str,
    /// From a monster, from gathering.
    pub materials: [&'static str; 2],
    /// Its strength for 凡 to 神, in percent.
    pub values: [u8; 5],
}

/// How many of the two materials, and the money, for 凡 to 神.
pub const ENCHANT_COSTS: [([u64; 2], u64); 5] = [
    ([15, 10], 30_000),
    ([15, 10], 30_000),
    ([35, 25], 100_000),
    ([80, 50], 300_000),
    ([160, 100], 800_000),
];

pub fn enchants() -> [Enchant; 5] {
    [
        Enchant {
            id: "breaker",
            title: crate::tr!("破军（攻/暴）"),
            materials: ["妖骨", "一级矿藏"],
            values: [4, 4, 7, 11, 16],
        },
        Enchant {
            id: "leech",
            title: crate::tr!("吸血（续航）"),
            materials: ["血兽皮", "血灵食"],
            values: [2, 2, 3, 4, 6],
        },
        Enchant {
            id: "bulwark",
            title: crate::tr!("固元（气血）"),
            materials: ["厚甲片", "并蒂莲"],
            values: [6, 6, 10, 15, 22],
        },
        Enchant {
            id: "wuxing",
            title: crate::tr!("五行专精"),
            materials: ["五行精华", "三级灵石"],
            values: [8, 8, 14, 22, 32],
        },
        Enchant {
            id: "gale",
            title: crate::tr!("疾风（速/减伤）"),
            materials: ["灵羽", "直原木"],
            values: [3, 3, 5, 8, 12],
        },
    ]
}

/// What the enchantment does at this strength. The second attribute of
/// 破军 and 疾风 is a quarter of the first.
pub fn enchant_effect_text(id: &str, value: u8) -> String {
    let quarter = f32::from(value) / 4.0;
    match id {
        "breaker" => crate::tr!("攻击+{}% · 暴击+{}%", value, quarter),
        "leech" => crate::tr!("吸血+{}%", value),
        "bulwark" => crate::tr!("气血上限+{}%", value),
        "wuxing" => crate::tr!("五行攻防+{}%", value),
        _ => crate::tr!("移速+{}% · 减伤+{}%", value, quarter),
    }
}

#[cfg(test)]
#[path = "enchant_tests.rs"]
mod tests;
