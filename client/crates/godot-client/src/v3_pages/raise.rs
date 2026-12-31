//! 宠骑: what makes a pet or a flying mount stronger.

use xlqy_core::i18n::display_name;
use xlqy_core::tr;
use xlqy_core::v3_ui::{APTITUDE_COSTS, APTITUDE_PCTS, MOUNT_TIER_COSTS};
use xlqy_core::world::ItemInstance;

use super::page::{key, Card, Page};
use super::Seen;

pub(super) fn pet(page: &mut Page, seen: Seen, pet: &ItemInstance) {
    if pet.pet_life <= 0 {
        page.cards.push(
            Card::new(tr!("宠物已经倒下"), "bad")
                .key(key(tr!("复活宠物"), "pet_spirit_revive", "").gold()),
        );
    }
    let level = pet.pet_aptitude.clamp(0, 10) as usize;
    let mut aptitude = Card::new(
        tr!("宠物资质：{}/10级（全属性 +{}% · 100%成功）", level, APTITUDE_PCTS[level]),
        "text",
    )
    .bar(level as u64, 10);
    if let Some(cost) = APTITUDE_COSTS.get(level) {
        let have = seen.have("兽魂石");
        let enough = have >= u64::from(*cost);
        aptitude = aptitude
            .line(
                tr!("下级(+{}%) 需 兽魂石×{}（现有 {} · 灵兽谷产出）", APTITUDE_PCTS[level + 1], cost, have),
                if enough { "text" } else { "bad" },
            )
            .key(key(tr!("提升资质"), "pet_aptitude", "").gold().when(enough));
    }
    page.cards.push(aptitude);
    let dew = seen.have("灵泉露");
    let single = seen.have("单宠灵泉露");
    let numen = seen.world.char.numen;
    let state = if pet.pet_spring_expires_day > 0 {
        tr!("宠物灵泉回血：已激活（每5秒回500血 · 绑定本宠）")
    } else {
        tr!("宠物灵泉回血：未注入（每5秒回500血，7天/次，上限14天）")
    };
    let spring = |label: &str, id: &str, ready: bool| key(label, "pet_spring", id).when(ready);
    page.cards.push(
        Card::new(state, "text")
            .line(tr!("灵泉露：{} 个  ·  单宠灵泉露：{} 个  ·  元神：{}", dew, single, numen), "muted")
            .key(spring(tr!("灵泉露 +7天"), "dew", dew >= 1))
            .key(spring(tr!("单宠灵泉露 +1天"), "single_dew", single >= 1))
            .key(spring(tr!("元神2万 +7天"), "numen", numen >= 20_000)),
    );
}

pub(super) fn mount(page: &mut Page, seen: Seen, mount: &ItemInstance) {
    let tier = mount.mount_tier.clamp(0, 10) as usize;
    let feathers = seen.have("坐骑灵羽");
    let mut steps = Card::new(tr!("{} · 升阶 {}/10阶", display_name(&mount.name), tier), "gold")
        .icon(seen.icon(&mount.name))
        .bar(tier as u64, 10);
    match MOUNT_TIER_COSTS.get(tier) {
        Some(cost) => {
            let enough = feathers >= u64::from(*cost);
            steps = steps
                .line(
                    tr!("升至 {} 阶（100%成功）：需 坐骑灵羽×{}（现有 {} · 御风台产出）", tier + 1, cost, feathers),
                    if enough { "text" } else { "bad" },
                )
                .key(key(tr!("坐骑升阶"), "mount_tier", "").gold().when(enough));
        }
        None => {
            steps = steps
                .line(tr!("已达最高 10 阶（生命+1000 · 攻+100 · 防+120 · 满阶光效）"), "good");
        }
    }
    page.cards.push(steps);
    page.cards.push(
        Card::new(tr!("坐骑进阶（50 → 60 → 70 → 80 → 90级）"), "text")
            .line(tr!("释：雷霆→灵风→锦簇→烨火→天灵焰  ·  儒：乱羽→金华→青黛→风火→云晶雀  ·  道：幻象→耀仙→御天→逐仙→化神剑"), "muted")
            .line(
                tr!("消耗：升级宝石 4/5/10/15 + 坐骑灵羽 10/20/40/60（现{}） · 100%保留阶数与宝石", feathers),
                "text",
            )
            .line(
                tr!(
                    "升级宝石看坐骑类别：宝器精致（现{}） · 仙器无瑕（现{}） · 神器完美（现{}）",
                    seen.have("精致升级宝石"),
                    seen.have("无瑕升级宝石"),
                    seen.have("完美升级宝石")
                ),
                "muted",
            )
            .key(key(tr!("执行坐骑进阶"), "forge_upgrade", "").gold()),
    );
}
