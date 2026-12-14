//! Names both clients show for a character: 剑侠 … 神仙 by ascension and the
//! flower name (花名).
use crate::{AscensionClass, Gender};

/// 花名 with the source 仙子 (female) / 使者 (male) suffix. The flower
/// name is a glossary identity, shown through the session name table.
pub fn rota_title(rota: &str, gender: Gender) -> String {
    let (flower, suffix) = match (rota.strip_suffix("仙子"), rota.strip_suffix("使者")) {
        (Some(flower), _) => (flower, crate::tr!("仙子")),
        (_, Some(flower)) => (flower, crate::tr!("使者")),
        _ if rota.is_empty() => return String::new(),
        _ if gender == Gender::Female => (rota, crate::tr!("仙子")),
        _ => (rota, crate::tr!("使者")),
    };
    let flower = crate::i18n::display_name(flower);
    let space = if crate::i18n::text::contains_cjk(suffix) { "" } else { " " };
    format!("{flower}{space}{suffix}")
}

/// Source State.cpp:217-227: `Title1` (仙) when `m_Action == 1`, else
/// `Title2` (魔); a player who never chose (path 0) is still 剑侠 at class 0
/// and keeps the 仙 list, as the remake's 看属性 window does.
pub fn ascension_title(class: AscensionClass, path: u8) -> &'static str {
    let demon = path == 2;
    match class {
        AscensionClass::Unspecified | AscensionClass::Mortal => crate::tr!("剑侠"),
        AscensionClass::First if demon => crate::tr!("剑魔"),
        AscensionClass::First => crate::tr!("剑仙"),
        AscensionClass::Second if demon => crate::tr!("地魔"),
        AscensionClass::Second => crate::tr!("地仙"),
        AscensionClass::Third if demon => crate::tr!("天魔"),
        AscensionClass::Third => crate::tr!("天仙"),
        AscensionClass::Fourth | AscensionClass::Fifth if demon => crate::tr!("神魔"),
        AscensionClass::Fourth | AscensionClass::Fifth => crate::tr!("神仙"),
    }
}
