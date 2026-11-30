//! Item descriptions corrected to what the remake grants (gameplay survey
//! 2026-11-22, docs/gameplay-overview.md §9).
//!
//! The source `ItemList.txt` catalogue (`catalogue.fbs`) stays an exact copy
//! of the original. These items say something the remake does not do: 经验丹
//! grants 20亿 experience (`task_ir::exp_pill`, user decision 2026-11-18)
//! instead of the 100万 its text names; the 一次/二次/三次飞升丹 grant only the
//! next pill (their source 5 / 32 / 81 经验丹 were removed by user decision
//! 2026-11-22, `task_ir::ascension_exp_pills`) and 四次飞升丹 grants 100
//! 强化宝石 (`Task/物品/四次飞升丹.txt`), not the 1 / 2 / 30 the texts claim;
//! the 新手大礼包 no longer runs its source script and names the remake
//! starter pack (`starter_pack`, 3 经验丹 and the maxed level-60 神器 mount).
//! Like the shop overlays, the correction is applied when the catalogue
//! loads: each row pins the source text, so a changed catalogue fails startup
//! instead of being overwritten blindly. Clients get the corrected text in the
//! FlatBuffers item catalogue like every other description.

use anyhow::{ensure, Context, Result};

use crate::items::ItemDefinition;

/// `(item, source description, corrected description)`.
pub(crate) const FIXES: [(&str, &str, &str); 6] = [
    (
        xlqy3_shared::tr!("经验丹"),
        xlqy3_shared::tr!("右键使用后增加100万经验。"),
        xlqy3_shared::tr!("右键使用后增加20亿经验；已达当前等级上限时无法使用。"),
    ),
    (
        xlqy3_shared::tr!("一次飞升丹"),
        xlqy3_shared::tr!("角色等级为60级，使用后可以直接一次飞升,并获得1颗经验丹"),
        xlqy3_shared::tr!("角色等级为60级，使用后可以直接一次飞升，并获得1颗二次飞升丹"),
    ),
    (
        xlqy3_shared::tr!("二次飞升丹"),
        xlqy3_shared::tr!("角色等级为70级，使用后直接二次飞升,并获得2颗经验丹"),
        xlqy3_shared::tr!("角色等级为70级，使用后直接二次飞升，并获得1颗三次飞升丹"),
    ),
    (
        xlqy3_shared::tr!("三次飞升丹"),
        xlqy3_shared::tr!("角色等级为80级，使用后直接三次飞升"),
        xlqy3_shared::tr!("角色等级为80级，使用后直接三次飞升，并获得1颗四次飞升丹"),
    ),
    (
        xlqy3_shared::tr!("四次飞升丹"),
        xlqy3_shared::tr!("三飞90级玩家使用后直接四次飞升，并获得30颗强化宝石。"),
        xlqy3_shared::tr!("三飞90级玩家使用后直接四次飞升，并获得100颗强化宝石。"),
    ),
    (
        xlqy3_shared::tr!("新手大礼包"),
        xlqy3_shared::tr!("右键点击使用，可开出丰厚的奖品。"),
        xlqy3_shared::tr!("右键点击使用，获得全套50级仙器装备、本门派60级满阶神器坐骑、雪刃虎、一次飞升丹（依次可得二至四次飞升丹）、传送卷轴和3颗经验丹。"),
    ),
];

/// Replace the pinned descriptions in the loaded source `items`.
pub(crate) fn apply(items: &mut [ItemDefinition]) -> Result<()> {
    for (name, source, fixed) in FIXES {
        let item = items
            .iter_mut()
            .find(|item| item.name == name)
            .with_context(|| format!("description fix names unknown item '{name}'"))?;
        ensure!(
            item.description == source,
            "{name} description changed to {:?}; review the description fix",
            item.description
        );
        item.description = fixed.to_owned();
        item.source_fields
            .insert(xlqy3_shared::tr!("简介").into(), fixed.to_owned());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn catalogue() -> crate::items::ItemCatalogue {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        crate::items::ItemCatalogue::load(&data).expect("items")
    }

    #[test]
    fn the_exp_pill_description_names_the_real_grant() {
        // Arrange
        let items = catalogue();

        // Act
        let description = &items.definition("经验丹").expect("经验丹").description;

        // Assert
        assert!(description.contains("20亿经验"), "{description}");
        assert_eq!(
            crate::task_ir::exp_pill::EXP_PILL_EXP,
            2_000_000_000,
            "keep the description in step with the grant"
        );
    }

    #[test]
    fn ascension_pill_descriptions_name_the_script_grants() {
        // Arrange
        let items = catalogue();

        // Act
        let descriptions: Vec<_> = ["一次飞升丹", "二次飞升丹", "三次飞升丹", "四次飞升丹"]
            .map(|name| items.definition(name).expect("pill").description.clone())
            .into();

        // Assert: no 经验丹 since 2026-11-22, only the next pill.
        for (description, next) in
            descriptions[..3]
                .iter()
                .zip(["二次飞升丹", "三次飞升丹", "四次飞升丹"])
        {
            assert!(!description.contains("经验丹"), "{description}");
            assert!(description.contains(next), "{description}");
        }
        assert!(descriptions[3].contains("100颗强化宝石"));
    }

    #[test]
    fn starter_pack_description_names_three_exp_pills_and_the_maxed_mount() {
        // Arrange
        let items = catalogue();

        // Act
        let description = &items.definition("新手大礼包").expect("pack").description;

        // Assert
        assert!(description.contains("3颗经验丹"), "{description}");
        assert!(description.contains("60级满阶神器坐骑"), "{description}");
        assert_eq!(crate::starter_pack::contents::EXP_PILLS, 3);
    }

    #[test]
    fn a_changed_source_description_fails_closed() {
        // Arrange
        let mut pill = catalogue().definition("经验丹").expect("经验丹").clone();
        pill.description = "别的说明".into();
        let mut items = vec![pill];

        // Act
        let result = apply(&mut items);

        // Assert
        assert!(result.is_err());
    }
}
