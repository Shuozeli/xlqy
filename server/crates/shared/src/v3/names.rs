//! The names in `data/v3` that players see: clients keep the Chinese name as
//! the key and show it through the name table of the login catalogue.

use super::config::V3ConfigBundle;

/// 释家, 儒家 and 道家 as the 通天塔 ranking lists them.
pub const PROFESSION_NAMES: [&str; 3] = ["释家", "儒家", "道家"];

impl V3ConfigBundle {
    pub fn names(&self) -> impl Iterator<Item = &str> {
        let titles = self.titles.titles.iter().map(|title| title.name.as_str());
        let bosses = &self.world_bosses;
        let boss_names = bosses.places().map(|boss| boss.name);
        let affixes = self
            .equipment_rules
            .affix_pool
            .iter()
            .map(|affix| affix.label.as_str())
            .chain(
                bosses
                    .mount_special_affixes
                    .iter()
                    .map(|affix| affix.label.as_str()),
            );
        let enchants = self
            .equipment_rules
            .temporary_enchant
            .directions
            .iter()
            .map(|direction| direction.label.as_str());
        let gacha = &self.pets_gacha.gacha;
        let prizes = gacha
            .mythic_pool
            .iter()
            .chain(&gacha.rare_pool)
            .chain(gacha.growth_rewards.iter().map(|reward| &reward.item_name))
            .chain(
                bosses
                    .rare_world_bosses
                    .iter()
                    .flat_map(|boss| &boss.mount_pool),
            )
            .map(String::as_str);
        let shop = self
            .economy
            .utility_shop
            .items
            .iter()
            .map(|item| item.name.as_str());
        titles
            .chain(boss_names)
            .chain(affixes)
            .chain(enchants)
            .chain(prizes)
            .chain(shop)
            .chain(PROFESSION_NAMES)
    }
}
