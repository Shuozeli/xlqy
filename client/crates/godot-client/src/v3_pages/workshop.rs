//! 工坊: what can be done to a piece, a pet or a mount. Any of them is worked on
//! where it lies, worn or carried, and 欧冶子 need not be visited.

use xlqy_core::equipment_workshop::{enhance_preview_of, help_tips, MaterialSource};
use xlqy_core::i18n::{display_name, display_stat_line};
use xlqy_core::tr;
use xlqy_core::v3_ui::{
    enchant_effect_text, enchant_request, enchant_state, enchants, format_money_zh,
    format_remaining_duration_zh, inlay_cost, inlay_gems, workshop_rows, Forge, WorkshopKind,
    WorkshopRow, WorkshopTarget, ENCHANT_COSTS,
};
use xlqy_core::world::ItemInstance;

use super::page::{key, tier_tone, Card, Page, Pick};
use super::{needs, v3, workshop_order, Seen};
use crate::ui::UiEvent;

const TABS: [&str; 11] = [
    "enhance", "inlay", "enchant", "upgrade", "pet", "purify", "alchemy", "repair", "make",
    "recycle", "help",
];

pub(super) struct Workshop {
    pub tab: &'static str,
    gear: Option<WorkshopTarget>,
    pet: Option<WorkshopTarget>,
    /// 0 all, 1 pets, 2 mounts.
    pub pet_filter: u8,
    /// 镶嵌 shows only the gems one has.
    pub owned_only: bool,
    pub purify_family: u8,
    pub alchemy_track: u8,
}

impl Default for Workshop {
    fn default() -> Self {
        Self {
            tab: TABS[0],
            gear: None,
            pet: None,
            pet_filter: 0,
            owned_only: false,
            purify_family: 0,
            alchemy_track: 0,
        }
    }
}

impl Workshop {
    /// A tab by its id, or 附魔 for a piece by its key.
    pub(super) fn go_to(&mut self, to: &str) {
        if let Some(piece) = WorkshopTarget::from_key(to) {
            self.gear = Some(piece);
            self.tab = "enchant";
        } else {
            self.tab = TABS.into_iter().find(|id| *id == to).unwrap_or(self.tab);
        }
    }

    pub(super) fn pick(&mut self, piece: &str) {
        let target = WorkshopTarget::from_key(piece);
        if self.tab == "pet" {
            self.pet = target;
        } else {
            self.gear = target;
        }
    }

    /// What the list of this tab offers. A piece of 3.0 can only be enchanted.
    fn rows(&self, seen: Seen) -> Vec<WorkshopRow> {
        let mut rows = workshop_rows(Some(seen.world), seen.live);
        rows.retain(|row| match (self.tab, row.kind) {
            ("pet", WorkshopKind::Gear) => false,
            ("pet", WorkshopKind::Pet) => self.pet_filter != 2,
            ("pet", WorkshopKind::Mount) => self.pet_filter != 1,
            (tab, WorkshopKind::Gear) => {
                tab == "enchant" || !matches!(row.target, WorkshopTarget::V3Equip(_))
            }
            _ => false,
        });
        rows
    }

    /// The chosen piece if it is still there, else the first of the list.
    fn chosen<'a>(&self, rows: &'a [WorkshopRow]) -> Option<&'a WorkshopRow> {
        let wanted = if self.tab == "pet" { self.pet } else { self.gear };
        rows.iter().find(|row| Some(row.target) == wanted).or(rows.first())
    }

    pub(super) fn target(&self, seen: Seen) -> Option<WorkshopTarget> {
        self.chosen(&self.rows(seen)).map(|row| row.target)
    }

    /// The order `workshop:<op>:<place><more>` for the chosen piece.
    pub(super) fn order(&self, seen: Seen, op: &str, more: &str) -> Vec<UiEvent> {
        let command = self.target(seen).and_then(|target| target.command(op));
        command.map_or_else(Vec::new, |command| workshop_order(command + more))
    }

    pub(super) fn pet_spring(&self, seen: Seen, exchange: &str) -> Vec<UiEvent> {
        self.order(seen, &format!("pet_spring:{exchange}"), "")
    }

    pub(super) fn enchant(&self, seen: Seen, enchant: &str) -> Vec<UiEvent> {
        let target = self.target(seen);
        target.map(|target| v3(enchant_request(target, enchant))).into_iter().collect()
    }

    pub(super) fn page(&self, seen: Seen, forge: &Forge) -> Page {
        let mut page = Page {
            title: tr!("神兵丹器工坊").into(),
            tabs: vec![
                ("enhance", tr!("强化")),
                ("inlay", tr!("镶嵌")),
                ("enchant", tr!("附魔")),
                ("upgrade", tr!("升级")),
                ("pet", tr!("宠骑")),
                ("purify", tr!("提纯")),
                ("alchemy", tr!("炼丹")),
                ("repair", tr!("修理")),
                ("make", tr!("制造")),
                ("recycle", tr!("回收")),
                ("help", tr!("说明")),
            ],
            tab: self.tab,
            ..Page::default()
        };
        match self.tab {
            "purify" => super::make::purify(&mut page, seen, self.purify_family),
            "alchemy" => super::make::alchemy(&mut page, seen, self.alchemy_track),
            "repair" => super::make::repair(&mut page, seen),
            "help" => help(&mut page),
            // Pages of their own.
            "make" | "recycle" => {}
            _ => self.piece_page(&mut page, seen, forge),
        }
        page
    }

    fn piece_page(&self, page: &mut Page, seen: Seen, forge: &Forge) {
        let rows = self.rows(seen);
        let chosen = self.chosen(&rows);
        let picks = rows.iter().map(|row| Pick {
            key: key(display_name(&row.name), "forge_pick", row.target.key())
                .chosen(chosen.is_some_and(|chosen| chosen.target == row.target)),
            icon: row.target.item(seen.world).map_or_else(
                || seen.icon(&row.name).to_owned(),
                |item| seen.icon(&item.name).to_owned(),
            ),
            light: 0,
            tone: tier_tone(row.tier),
            note: note_of(row),
        });
        page.picks = Some(picks.collect());
        page.empty = if self.tab == "pet" {
            tr!("身上与背包暂无宠物或坐骑").into()
        } else {
            tr!("身上和背包里没有可以打造的装备").into()
        };
        if self.tab == "pet" {
            let kinds = [tr!("全部"), tr!("宠物"), tr!("坐骑")].into_iter().zip(0u8..);
            let kinds = kinds.map(|(label, id)| {
                key(label, "pet_filter", "").number(id.into()).chosen(self.pet_filter == id)
            });
            page.choices.push((String::new(), kinds.collect()));
        }
        let Some(row) = chosen else { return };
        if self.tab == "enchant" {
            enchant_page(page, seen, row);
            return;
        }
        let Some(item) = row.target.item(seen.world) else { return };
        match (self.tab, row.kind) {
            ("inlay", _) => self.inlay_page(page, seen, item),
            ("upgrade", _) => page.cards.push(upgrade_card(seen, item)),
            ("pet", WorkshopKind::Mount) => super::raise::mount(page, seen, item),
            ("pet", _) => {
                enhance_card(page, seen, item, forge);
                super::raise::pet(page, seen, item);
            }
            _ => enhance_card(page, seen, item, forge),
        }
    }

    fn inlay_page(&self, page: &mut Page, seen: Seen, item: &ItemInstance) {
        page.line(
            tr!("{} · 单属性宝石无限叠加（不限孔数）", display_name(&item.name)),
            tier_tone(item.item_class.clamp(0, 4) as u8),
        );
        page.columns = 2;
        page.empty =
            tr!("背包暂无对应属性宝石（日常委托、签到、通天塔与回收高阶装备产出）").into();
        page.foot = vec![key(tr!("仅看已有宝石"), "forge_owned", "").chosen(self.owned_only)];
        for gem in inlay_gems() {
            let have = seen.have(gem.name);
            if self.owned_only && have == 0 {
                continue;
            }
            let stacks = item.inlay_stacks.iter().find(|stack| stack.stat as usize == gem.stat);
            let layers = stacks.map_or(0, |stack| u32::from(stack.count));
            let cost = u64::from(inlay_cost(gem.first_cost, layers));
            page.cards.push(
                Card::new(tr!("{} ({}层)", display_name(gem.name), layers), "text")
                    .icon(seen.icon(gem.name))
                    .line(gem.effect, "good")
                    .line(tr!("需{}/有{}", cost, have), if have >= cost { "text" } else { "bad" })
                    .key(key(tr!("镶嵌"), "forge_inlay", "").number(gem.stat as i32).when(have >= cost)),
            );
        }
    }
}

fn note_of(row: &WorkshopRow) -> String {
    let place = match (row.target, row.kind) {
        (WorkshopTarget::Equip(_), WorkshopKind::Pet) => tr!("出战"),
        (WorkshopTarget::Equip(_), WorkshopKind::Mount) => tr!("骑乘"),
        (WorkshopTarget::Equip(_), _) => tr!("已穿"),
        (WorkshopTarget::Bag(_), _) => tr!("背包"),
        (WorkshopTarget::V3Equip(_), _) => tr!("词条"),
    };
    if row.kind == WorkshopKind::Mount {
        format!("{place} · {}", tr!("{}阶坐骑", row.mount_tier))
    } else {
        format!("{place} · +{}★", row.star)
    }
}

fn enhance_card(page: &mut Page, seen: Seen, item: &ItemInstance, forge: &Forge) {
    let step = enhance_preview_of(seen.world, Some(item));
    let name = if item.pet_name.is_empty() { display_name(&item.name) } else { item.pet_name.clone() };
    let (star, cap) = (step.current_star, step.star_cap);
    let card = Card::new(name, tier_tone(item.item_class.clamp(0, 4) as u8))
        .icon(seen.icon(&item.name))
        .badge(format!("{star}★ / {cap}★"), "gold");
    if cap == 0 {
        page.cards.push(card.line(tr!("凡器不可强化（法3★ / 宝5★ / 仙7★ / 神16★）"), "warn"));
        return;
    }
    if star >= cap {
        page.cards.push(card.line(tr!("已达该品阶强化上限 {}★", cap), "good"));
        return;
    }
    let loss = match step.effective_fail_drop {
        0 => tr!("不掉星").to_owned(),
        drop => tr!("失败掉 {}★", drop),
    };
    let enough = |have: bool| if have { "good" } else { "bad" };
    let card = if step.can_enhance {
        card
    } else {
        card.line(step.refusal_reason.as_str(), "warn")
    };
    let mut card = card
        .line(
            tr!("成功率 {}%（基础{}%+幸运） · 风险：{} · 满200保底必成", step.effective_success_pct, step.base_success_pct, loss),
            "text",
        )
        .line(
            tr!("本次消耗：强化宝石 {} 颗（背包现有 {} 颗）", step.gems_required, step.gems_available),
            enough(step.gems_available >= u32::from(step.gems_required)),
        )
        .line(
            tr!(
                "另需 钱 {} · 元神 {}",
                format_money_zh(step.gold_required),
                format_money_zh(u64::from(step.numen_required.unsigned_abs()))
            ),
            enough(
                step.gold_available >= step.gold_required
                    && step.numen_available >= step.numen_required,
            ),
        )
        .line(
            tr!("背包自动生效：幸运符 {} · 强化保护 {} · 强化灵符 {}", step.luck_charms, step.protect_charms, step.spirit_charms),
            "muted",
        );
    let goal = forge.goal.clamp(1, cap);
    if let Some((good, text)) = &forge.notice {
        card = card.line(text.as_str(), if *good { "good" } else { "warn" });
    }
    if let Some((_, gained)) = forge.flash {
        let (text, tone) =
            if gained { (tr!("上一次：成功"), "good") } else { (tr!("上一次：失败"), "bad") };
        card = card.line(text, tone);
    }
    let idle = forge.cast.is_none() && !forge.running;
    page.cast = forge
        .cast
        .as_ref()
        .filter(|cast| cast.sent_at.is_none())
        .map(|cast| (cast.label.clone(), cast.duration));
    let run = if forge.running {
        key(tr!("停止冲星"), "forge_stop", "").style("danger")
    } else {
        key(tr!("自动冲至 {}★", goal), "forge_run", "")
            .when(idle && step.can_enhance && star < goal)
    };
    let goal_key = |label: &str, to: u8| {
        key(label, "forge_goal", "").number(to.into()).when(idle && (1..=cap).contains(&to))
    };
    page.cards.push(
        card.key(key(tr!("强化一次"), "forge_once", "").gold().when(idle && step.can_enhance))
            .key(goal_key("−", goal - 1))
            .key(goal_key("+", goal + 1))
            .key(run),
    );
}

fn enchant_page(page: &mut Page, seen: Seen, row: &WorkshopRow) {
    let Some((tier, active)) = enchant_state(Some(seen.world), seen.live, row.target) else {
        return;
    };
    page.line(display_name(&row.name), tier_tone(row.tier));
    match &active {
        Some((label, secs)) => page.line(
            tr!("当前附魔：{}（剩余 {}）", display_stat_line(label), format_remaining_duration_zh(*secs)),
            "good",
        ),
        None => page.line(tr!("当前无临时附魔 · 选择下方配方立即生效 24 小时"), "muted"),
    }
    let (counts, money) = ENCHANT_COSTS[tier];
    for enchant in enchants() {
        let list = [(enchant.materials[0], counts[0]), (enchant.materials[1], counts[1])];
        let (text, enough) = needs(seen, &list);
        page.cards.push(
            Card::new(enchant.title, "text")
                .line(enchant_effect_text(enchant.id, enchant.values[tier]), "good")
                .line(tr!("{} · {}钱", text, format_money_zh(money)), if enough { "text" } else { "bad" })
                .key(
                    key(tr!("施加附魔"), "forge_enchant", enchant.id)
                        .gold()
                        .when(active.is_none() && enough),
                ),
        );
    }
}

fn upgrade_card(seen: Seen, item: &ItemInstance) -> Card {
    Card::new(
        tr!("同系列升级：{} (+{}★)", display_name(&item.name), item.enchant),
        tier_tone(item.item_class.clamp(0, 4) as u8),
    )
    .icon(seen.icon(&item.name))
    .line(tr!("• 仙器消耗无瑕升级宝石、神器消耗完美升级宝石，+10级至最高90级"), "text")
    .line(tr!("• 100% 保留当前强化星级与全部宝石镶嵌；已移除神器碎片锻造"), "text")
    .line(
        tr!(
            "背包库存：无瑕升级宝石 {} · 完美升级宝石 {} · 钱 {}",
            seen.have("无瑕升级宝石"),
            seen.have("完美升级宝石"),
            format_money_zh(seen.world.char.gold.max(0) as u64)
        ),
        "gold",
    )
    .key(key(tr!("执行同系列升级"), "forge_upgrade", "").gold())
}

/// The desktop's 说明 and the places its 去获取 opens.
fn help(page: &mut Page) {
    // The third tip is about pieces the desktop takes off for the box.
    let tips = help_tips().into_iter().enumerate().filter(|(at, _)| *at != 2);
    page.lines.extend(tips.map(|(_, tip)| (tip.to_owned(), "")));
    let sources = [
        (tr!("去获取强化宝石"), MaterialSource::enhance_gem()),
        (tr!("去获取坐骑灵羽"), MaterialSource::for_material("坐骑灵羽")),
    ];
    for (label, source) in sources {
        page.lines.push((source.hint.to_owned(), "muted"));
        page.foot.push(key(label, "workshop_source", source.tab.id()).then("activity"));
    }
}
