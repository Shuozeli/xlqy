use xlqy_core::world::{CharSnap, WorldSnapshot};

use super::{items, FriendRowView, SheetView, StatRowView};

fn stat(label: &str, value: impl ToString) -> StatRowView {
    StatRowView {
        label: label.to_owned(),
        value: value.to_string(),
    }
}

fn pair(values: [i64; 2]) -> String {
    format!("{}/{}", values[0], values[1])
}

fn attributes(world: &WorldSnapshot) -> Vec<StatRowView> {
    let c: &CharSnap = &world.char;
    vec![
        stat(xlqy_core::tr!("生命"), pair(c.life)),
        stat(xlqy_core::tr!("内力"), pair(c.mana)),
        stat(xlqy_core::tr!("体力"), pair(c.thew)),
        stat(xlqy_core::tr!("力量"), c.str_),
        stat(xlqy_core::tr!("敏捷"), c.cel),
        stat(xlqy_core::tr!("体质"), c.body),
        stat(xlqy_core::tr!("灵力"), c.soul),
        stat(xlqy_core::tr!("潜能点"), c.base_pts),
        stat(xlqy_core::tr!("物理攻击/防御"), pair(c.phys)),
        stat(xlqy_core::tr!("法术攻击/防御"), pair(c.magic)),
        stat(xlqy_core::tr!("命中"), c.accuracy),
        stat(xlqy_core::tr!("闪避"), c.dodge),
        stat(xlqy_core::tr!("经验"), c.exp),
        stat(xlqy_core::tr!("金钱"), c.gold),
        stat(xlqy_core::tr!("存款"), world.store_gold),
    ]
}

fn friends(world: &WorldSnapshot) -> Vec<FriendRowView> {
    world
        .friends
        .iter()
        .map(|friend| FriendRowView {
            name: friend.name.clone(),
            presence: friend
                .online_client
                .indicator(friend.online)
                .unwrap_or(xlqy_core::tr!("离线"))
                .to_owned(),
        })
        .collect()
}

/// The in-world text home for `world` (Chinese names).
pub fn project_sheet(world: &WorldSnapshot) -> SheetView {
    project_sheet_localized(world, &xlqy_core::i18n::DisplayNames::default())
}

/// The in-world text home with item names shown through the session's
/// display-name table (i18n).
pub fn project_sheet_localized(
    world: &WorldSnapshot,
    names: &xlqy_core::i18n::DisplayNames,
) -> SheetView {
    let c = &world.char;
    SheetView {
        name: c.name.clone(),
        level: u32::try_from(c.level.max(0)).unwrap_or(0),
        profession: c.prof.clone(),
        map: c.map.clone(),
        presence: c.online_client.indicator(true).unwrap_or(xlqy_core::tr!("在线")).to_owned(),
        attributes: attributes(world),
        equipment: items::equipment(&world.equip, world, names),
        bag: items::slots(&world.bag, world, names),
        vault_equipment_count: None,
        warehouse: items::slots(&world.store, world, names),
        friends: friends(world),
        pk_mode: c.pk_mode,
        pk_mode_label: xlqy_core::pk_mode::mode_label(c.pk_mode).to_owned(),
        pk_value: i32::try_from(c.honor).unwrap_or(i32::MAX),
        pk_tier: xlqy_core::pk_mode::honor_tier(c.honor).to_owned(),
        logout_countdown: 0,
    }
}
