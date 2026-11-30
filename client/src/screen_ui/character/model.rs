//! Renderer-neutral projection for the egui character panel.

use crate::ui::{AscensionClass, CharacterView, Gender};

pub struct CharacterRenderPlan {
    pub identity: [String; 13],
    pub primary: [(String, String); 4],
    pub resources: [String; 6],
    pub combat: [String; 7],
    pub portrait_gender: &'static str,
    pub portrait: i64,
    pub available_potential: i64,
}

pub fn project(data: &CharacterView) -> CharacterRenderPlan {
    let teacher = if !data.master.is_empty() {
        (xlqy_core::tr!("师傅"), data.master.clone())
    } else if !data.prentice.is_empty() {
        (xlqy_core::tr!("徒弟"), data.prentice.clone())
    } else {
        (xlqy_core::tr!("师傅"), String::new())
    };
    let rota = rota_title(&data.rota, data.gender);
    let wuxing = |value: u8| {
        [xlqy_core::tr!("无"), xlqy_core::tr!("金"), xlqy_core::tr!("木"), xlqy_core::tr!("水"), xlqy_core::tr!("火"), xlqy_core::tr!("土")]
            .get(value as usize)
            .copied()
            .unwrap_or(xlqy_core::tr!("无"))
    };
    CharacterRenderPlan {
        identity: [
            data.name.clone(),
            // The profession is an identity key (释家/儒家/道家); only its
            // display is translated.
            xlqy_core::i18n::tr_ui(&data.prof).to_owned(),
            format!("{}[{}]", data.level, ascension_title(data.asc_class, data.asc_path)),
            format!(
                "{}/{}",
                data.exp,
                required_experience(data.level, data.asc_class)
            ),
            data.numen.to_string(),
            format!("{}[PK：{}]", data.fame, data.honor),
            if data.rank > 0 {
                xlqy_core::tr!("全区第{}名", data.rank)
            } else {
                xlqy_core::tr!("没有排名").into()
            },
            rota,
            if data.married {
                xlqy_core::tr!("配偶").into()
            } else {
                xlqy_core::tr!("情侣").into()
            },
            data.partner.clone(),
            data.favor.to_string(),
            teacher.0.into(),
            teacher.1,
        ],
        primary: std::array::from_fn(|index| {
            let stat = &data.stats[index];
            (
                stat.value.to_string(),
                (stat.pending > 0)
                    .then(|| format!("+{}", stat.pending))
                    .unwrap_or_default(),
            )
        }),
        resources: [
            data.potential.to_string(),
            data.accuracy.to_string(),
            data.dodge.to_string(),
            pair(data.life),
            pair(data.thew),
            pair(data.mana),
        ],
        combat: [
            format!(
                "{}/{}",
                wuxing(data.attack_wu_xing),
                wuxing(data.defend_wu_xing)
            ),
            pair(data.phys),
            pair(data.magic),
            pair(data.fire),
            pair(data.thunder),
            pair(data.ice),
            pair(data.poison),
        ],
        portrait_gender: match data.gender {
            Gender::Male => "male",
            Gender::Female => "female",
        },
        portrait: data.portrait.rem_euclid(51),
        available_potential: data.potential.max(0),
    }
}

/// 花名 with the source 仙子 (female) / 使者 (male) suffix. The flower
/// name is a glossary identity, shown through the session name table.
pub(crate) fn rota_title(rota: &str, gender: Gender) -> String {
    let (flower, suffix) = match (rota.strip_suffix("仙子"), rota.strip_suffix("使者")) {
        (Some(flower), _) => (flower, xlqy_core::tr!("仙子")),
        (_, Some(flower)) => (flower, xlqy_core::tr!("使者")),
        _ if rota.is_empty() => return String::new(),
        _ if gender == Gender::Female => (rota, xlqy_core::tr!("仙子")),
        _ => (rota, xlqy_core::tr!("使者")),
    };
    let flower = xlqy_core::i18n::display_name(flower);
    let space = if xlqy_core::i18n::text::contains_cjk(suffix) { "" } else { " " };
    format!("{flower}{space}{suffix}")
}

fn pair(value: [i64; 2]) -> String {
    format!("{}/{}", value[0], value[1])
}

/// Source State.cpp:217-227: `Title1` (仙) when `m_Action == 1`, else
/// `Title2` (魔); a player who never chose (path 0) is still 剑侠 at class 0
/// and keeps the 仙 list, as the remake's 看属性 window does.
fn ascension_title(class: AscensionClass, path: u8) -> &'static str {
    let demon = path == 2;
    match class {
        AscensionClass::Unspecified | AscensionClass::Mortal => xlqy_core::tr!("剑侠"),
        AscensionClass::First if demon => xlqy_core::tr!("剑魔"),
        AscensionClass::First => xlqy_core::tr!("剑仙"),
        AscensionClass::Second if demon => xlqy_core::tr!("地魔"),
        AscensionClass::Second => xlqy_core::tr!("地仙"),
        AscensionClass::Third if demon => xlqy_core::tr!("天魔"),
        AscensionClass::Third => xlqy_core::tr!("天仙"),
        AscensionClass::Fourth | AscensionClass::Fifth if demon => xlqy_core::tr!("神魔"),
        AscensionClass::Fourth | AscensionClass::Fifth => xlqy_core::tr!("神仙"),
    }
}

fn required_experience(level: i64, class: AscensionClass) -> i64 {
    xlqy_core::source_level_experience(level, class)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demon_path_players_get_the_source_demon_titles() {
        // Arrange
        let classes = [
            AscensionClass::Mortal,
            AscensionClass::First,
            AscensionClass::Second,
            AscensionClass::Third,
            AscensionClass::Fourth,
        ];

        // Act
        let titles = classes.map(|class| ascension_title(class, 2));

        // Assert
        assert_eq!(titles, ["剑侠", "剑魔", "地魔", "天魔", "神魔"]);
    }

    #[test]
    fn immortal_path_players_keep_the_source_immortal_titles() {
        // Arrange
        let classes = [AscensionClass::First, AscensionClass::Third];

        // Act
        let titles = classes.map(|class| ascension_title(class, 1));

        // Assert
        assert_eq!(titles, ["剑仙", "天仙"]);
    }

    #[test]
    fn source_experience_formula_covers_third_and_high_ascension() {
        assert_eq!(required_experience(90, AscensionClass::Third), 524_880_000);
        assert_eq!(required_experience(90, AscensionClass::Fourth), 50_000_000);
        assert_eq!(
            required_experience(150, AscensionClass::Fifth),
            5_000_000_000
        );
    }
}
