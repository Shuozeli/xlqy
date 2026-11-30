//! 创建角色 projection: 门派/性别 as text choices with short descriptions
//! (no portraits) and the shared name rules.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;
use xlqy_app::{SessionState, CHARACTER_NAME_MAX_BYTES, CHARACTER_NAME_MIN_BYTES};

/// One radio choice: `value` is the source creation value sent back.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct ChoiceView {
    pub value: u32,
    pub label: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(getter_with_clone))]
pub struct CharacterCreateView {
    pub name: String,
    /// Selected 门派 source value (0 释家, 1 儒家, 2 道家).
    pub profession: u32,
    /// Selected 性别 source value (0 男, 1 女).
    pub gender: u32,
    /// 武士男 / 法师女 / … of the current choice.
    pub archetype: String,
    pub professions: Vec<ChoiceView>,
    pub genders: Vec<ChoiceView>,
    /// Name length limits in GBK bytes (a hanzi counts two).
    pub name_min_bytes: u32,
    pub name_max_bytes: u32,
    /// The current name's GBK byte length.
    pub name_bytes: u32,
}

/// Source creation stats (server `build_source_character`) and skill trees.
const PROFESSIONS: [(&str, &str); 3] = [
    (
        "释家（武士）",
        "近身武道。初始 力量30 敏捷20 体质30 灵力10；技能：武道、禅宗、密宗。",
    ),
    (
        "儒家（法师）",
        "远程法术。初始 力量10 敏捷10 体质10 灵力30；技能：火系、电系、冰系。",
    ),
    (
        "道家（道士）",
        "符咒与剑术。初始 力量10 敏捷15 体质20 灵力20；技能：咒术、符术、剑术。",
    ),
];

const GENDERS: [&str; 2] = ["男", "女"];

fn choices<'a>(rows: impl Iterator<Item = (&'a str, &'a str)>) -> Vec<ChoiceView> {
    rows.enumerate()
        .map(|(value, (label, description))| ChoiceView {
            value: value as u32,
            label: label.into(),
            description: description.into(),
        })
        .collect()
}

pub fn project_character_create(session: &SessionState) -> CharacterCreateView {
    let (gender, profession) = session.archetype.source_values();
    CharacterCreateView {
        name: session.new_character_name.clone(),
        profession: u32::from(profession),
        gender: u32::from(gender),
        archetype: session.archetype.label().into(),
        professions: choices(PROFESSIONS.into_iter()),
        genders: choices(GENDERS.into_iter().map(|label| (label, ""))),
        name_min_bytes: CHARACTER_NAME_MIN_BYTES as u32,
        name_max_bytes: CHARACTER_NAME_MAX_BYTES as u32,
        name_bytes: xlqy_core::source_byte_len(&session.new_character_name) as u32,
    }
}
