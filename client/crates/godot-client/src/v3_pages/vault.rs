//! 百宝囊: the bag of 3.0, which has no end, and the rules of what 回收 keeps.

use xlqy_core::i18n::{display_name, display_stat_line};
use xlqy_core::item_hint::HintTone;
use xlqy_core::tr;
use xlqy_core::v3_ui::{
    canonical_affix_specs, canonical_slot_labels, format_remaining_duration_zh, ordered_equips,
    ordered_stacks, preview_filter_counts, UiEquipEntry, UiEquipFilterRule, UiStackEntry,
    V3ActionRequest, V3ItemCategory, V3LiveState, WorkshopTarget,
};

use super::page::{key, tier_tone, Card, Key, Page, Pick, Tone};
use super::{v3, Seen};
use crate::item_light;
use crate::ui::{UiEvent, WindowId, BAG_SLOT_COUNT};

/// So many rows at a time; a page is built anew with every change.
const PAGE_ROWS: usize = 60;
const HIGHEST_LEVEL: u16 = 120;
const MOST_AFFIXES: u8 = 4;

pub(super) struct Vault {
    category: V3ItemCategory,
    typed: String,
    pub page: usize,
    /// `piece:<uid>` or `stack:<uid>`.
    pub picked: String,
    pub rule_open: bool,
    pub rule: UiEquipFilterRule,
    rule_known: bool,
}

impl Default for Vault {
    fn default() -> Self {
        Self {
            category: V3ItemCategory::All,
            typed: String::new(),
            page: 0,
            picked: String::new(),
            rule_open: false,
            rule: UiEquipFilterRule::default(),
            rule_known: false,
        }
    }
}

/// The goods go to the stall, and the stall opens for a price.
pub(super) fn to_stall(action: V3ActionRequest) -> Vec<UiEvent> {
    vec![UiEvent::OpenWindow(WindowId::VendingSeller), v3(action)]
}

fn tier_label(tier: u8) -> &'static str {
    match tier {
        0 => tr!("凡器"),
        1 => tr!("法器"),
        2 => tr!("宝器"),
        3 => tr!("仙器"),
        _ => tr!("神器"),
    }
}

enum Row<'a> {
    Piece(&'a UiEquipEntry),
    Stack(&'a UiStackEntry),
}

impl Row<'_> {
    fn id(&self) -> String {
        match self {
            Row::Piece(piece) => format!("piece:{}", piece.item_uid),
            Row::Stack(stack) => format!("stack:{}", stack.item_uid),
        }
    }

    fn light(&self) -> u8 {
        item_light::code(match self {
            Row::Piece(piece) => item_light::classify_v3_equip(piece),
            Row::Stack(stack) => item_light::classify_v3_stack(stack),
        })
    }

    fn pick(&self, seen: Seen, chosen: bool) -> Pick {
        let (name, tone, note): (&str, Tone, String) = match self {
            Row::Piece(piece) => {
                let gold = piece.gold_count();
                let gold = if gold > 0 { tr!(" 金{}", gold) } else { String::new() };
                let star = piece.enhance_stars;
                let star = if star > 0 { format!(" +{star}") } else { String::new() };
                (&piece.name, tier_tone(piece.tier), format!("Lv.{}{star}{gold}", piece.level))
            }
            Row::Stack(stack) => (&stack.name, "text", format!("×{}", stack.quantity)),
        };
        Pick {
            key: key(display_name(name), "vault_pick", self.id()).chosen(chosen),
            icon: seen.icon(name).to_owned(),
            light: self.light(),
            tone,
            note,
        }
    }
}

impl Vault {
    pub(super) fn receive(&mut self, live: &V3LiveState) {
        // Once: afterwards the player may be editing.
        if !std::mem::replace(&mut self.rule_known, true) {
            self.rule = live.filter_rule.clone();
        }
    }

    pub(super) fn choose_category(&mut self, place: u8) {
        let tabs = V3ItemCategory::ALL_TABS;
        self.category = *tabs.get(usize::from(place)).unwrap_or(&V3ItemCategory::All);
        self.page = 0;
        self.rule_open = false;
    }

    pub(super) fn search(&mut self, typed: &str) {
        self.typed = typed.trim().to_owned();
        self.page = 0;
    }

    pub(super) fn edit_rule(&mut self, field: &str, a: i32) {
        let rule = &mut self.rule;
        let place = u8::try_from(a).unwrap_or(0);
        let step = |value: u8| value.saturating_add_signed(a.signum() as i8).min(MOST_AFFIXES);
        match field {
            "keep_all" => *rule = UiEquipFilterRule::preset_keep_all(),
            "keep_gold" => *rule = UiEquipFilterRule::preset_keep_gold_affix(),
            "keep_immortal" => *rule = UiEquipFilterRule::preset_keep_immortal_plus(),
            "keep_divine" => *rule = UiEquipFilterRule::preset_divine_only(),
            "auto" => rule.auto_recycle = !rule.auto_recycle,
            "match" => rule.match_mode = place.min(1),
            "tier" if place < 5 => rule.toggle_tier(place),
            "slot" if place < 7 => rule.toggle_slot(place),
            "all_slots" => rule.slot_mask = 0,
            "level" => {
                let level = rule.min_level.saturating_add_signed(a.signum() as i16 * 10);
                rule.min_level = level.min(HIGHEST_LEVEL);
            }
            "affixes" => rule.min_affixes = step(rule.min_affixes),
            "gold_affixes" => rule.min_gold_affixes = step(rule.min_gold_affixes),
            "affix" if place < 8 => rule.affix_mask ^= 1 << place,
            "affix_all" => rule.affix_match_all = !rule.affix_match_all,
            "affix_gold" => rule.affix_require_gold = !rule.affix_require_gold,
            "enchanted" => rule.protect_enchanted = !rule.protect_enchanted,
            "enhanced" => rule.protect_enhanced = !rule.protect_enhanced,
            _ => {}
        }
    }

    pub(super) fn page(&self, seen: Seen, asked_twice: Option<&str>) -> Page {
        let mut page = Page { title: tr!("百宝囊").into(), ..Page::default() };
        let Some(live) = seen.live else {
            page.empty = tr!("正在同步百宝囊").into();
            return page;
        };
        if self.rule_open {
            self.rule_page(&mut page, live);
            return page;
        }
        page.line(tr!("百宝囊物品不占普通背包格"), "muted");
        let tabs = V3ItemCategory::ALL_TABS.into_iter().zip(0i32..);
        let tabs = tabs.map(|(category, id)| {
            key(category.label(), "vault_category", "").number(id).chosen(self.category == category)
        });
        page.choices.push((String::new(), tabs.collect()));
        page.search = Some(self.typed.clone());

        let typed = self.typed.to_lowercase();
        let mut rows: Vec<Row> = ordered_equips(&live.equips, self.category, &typed)
            .into_iter()
            .map(Row::Piece)
            .collect();
        let stacks = ordered_stacks(&live.items, self.category, &typed);
        rows.extend(stacks.into_iter().map(Row::Stack));
        let pages = rows.len().div_ceil(PAGE_ROWS).max(1);
        let place = self.page.min(pages - 1);
        let shown = &rows[place * PAGE_ROWS..rows.len().min((place + 1) * PAGE_ROWS)];
        // The picked one may be gone or on another page: then the first.
        let picked = shown.iter().find(|row| row.id() == self.picked).or(shown.first());
        let picked_id = picked.map(Row::id);
        page.picks = Some(
            shown.iter().map(|row| row.pick(seen, Some(row.id()) == picked_id)).collect(),
        );
        page.empty = tr!("这里没有物品").into();
        page.cards = picked.map(|row| self.detail(row, seen, asked_twice)).into_iter().collect();

        if pages > 1 {
            page.foot.push(turn(tr!("上页"), place.checked_sub(1)));
            page.foot.push(turn(tr!("下页"), Some(place + 1).filter(|next| *next < pages)));
        }
        let (kept, recycled) = preview_filter_counts(&live.equips, &live.filter_rule);
        page.line(
            tr!("第 {}/{} 页 · 装备 {} 件 · 其他 {} 种 · 按滤装规则可回收 {} 件", place + 1, pages, kept + recycled, live.items.len(), recycled),
            "muted",
        );
        page.foot.push(key(tr!("滤装规则"), "filter_open", ""));
        page.foot.push(ask_twice(
            tr!("一键回收"),
            key("", "vault_recycle_all", "").when(recycled > 0),
            asked_twice == Some("vault_recycle_all."),
        ));
        page
    }

    fn detail(&self, row: &Row, seen: Seen, asked_twice: Option<&str>) -> Card {
        match row {
            Row::Piece(piece) => ordinary_bag(piece_card(piece, seen, asked_twice), seen),
            Row::Stack(stack) if stack.category == V3ItemCategory::PetsMounts => {
                ordinary_bag(stack_card(stack, seen), seen)
            }
            Row::Stack(stack) => stack_card(stack, seen),
        }
    }

    fn rule_page(&self, page: &mut Page, live: &V3LiveState) {
        let rule = &self.rule;
        let edit = |label: &str, field: &'static str, a: i32| {
            key(label, "filter_edit", field).number(a)
        };
        let (kept, recycled) = preview_filter_counts(&live.equips, rule);
        page.title = tr!("滤装规则").into();
        page.line(tr!("当前背包：保留 {} 件 · 回收 {} 件", kept, recycled), "gold");
        let mut row = |label: &str, keys: Vec<Key>| page.choices.push((label.into(), keys));
        row(
            tr!("常用"),
            vec![
                edit(tr!("全收"), "keep_all", 0),
                edit(tr!("留极品词条"), "keep_gold", 0),
                edit(tr!("留仙神"), "keep_immortal", 0),
                edit(tr!("只留神器"), "keep_divine", 0),
                edit(tr!("自动回收掉落"), "auto", 0).chosen(rule.auto_recycle),
            ],
        );
        row(
            tr!("逻辑"),
            vec![
                edit(tr!("满足任一条件保留"), "match", 0).chosen(rule.match_mode == 0),
                edit(tr!("全部满足才保留"), "match", 1).chosen(rule.match_mode == 1),
            ],
        );
        let tiers = (0u8..5).map(|t| edit(tier_label(t), "tier", t.into()).chosen(rule.has_tier(t)));
        row(tr!("品阶"), tiers.collect());
        let mut slots = vec![edit(tr!("全选"), "all_slots", 0).chosen(rule.has_all_slots())];
        slots.extend(canonical_slot_labels().into_iter().zip(0u8..).map(|(label, slot)| {
            edit(label, "slot", slot.into()).chosen(rule.has_slot(slot))
        }));
        row(tr!("部位"), slots);
        let any = |value: u16| if value == 0 { tr!("不限").to_owned() } else { value.to_string() };
        let mut least = |label: String, field: &'static str| {
            row(&label, vec![edit("−", field, -1), edit("+", field, 1)]);
        };
        least(tr!("最低等级 {}", any(rule.min_level)), "level");
        least(tr!("词条数 ≥ {}", any(rule.min_affixes.into())), "affixes");
        least(tr!("金词条 ≥ {}", any(rule.min_gold_affixes.into())), "gold_affixes");
        let affixes = canonical_affix_specs().into_iter().zip(0i32..).map(|((_, label), place)| {
            edit(label, "affix", place).chosen(rule.affix_mask & (1 << place) != 0)
        });
        row(tr!("词条"), affixes.collect());
        row(
            tr!("词条要求"),
            vec![
                edit(tr!("词条须全部都有"), "affix_all", 0).chosen(rule.affix_match_all),
                edit(tr!("只算金词条"), "affix_gold", 0).chosen(rule.affix_require_gold),
            ],
        );
        row(
            tr!("总是保留"),
            vec![
                edit(tr!("已附魔"), "enchanted", 0).chosen(rule.protect_enchanted),
                edit(tr!("已强化"), "enhanced", 0).chosen(rule.protect_enhanced),
            ],
        );
        page.foot = vec![
            key(tr!("返回"), "filter_open", ""),
            key(tr!("保存"), "filter_save", "").gold(),
            key(tr!("保存并回收({})", recycled), "filter_save_recycle", "").style("danger"),
        ];
    }
}

fn turn(label: &str, to: Option<usize>) -> Key {
    key(label, "vault_page", "").number(to.unwrap_or(0) as i32).when(to.is_some())
}

/// `key` with the text of the first or of the second tap.
fn ask_twice(label: &str, key: Key, asked: bool) -> Key {
    let key = key.style("danger");
    if asked { key.named(tr!("确认{}？", label)) } else { key.named(label) }
}

/// The hint's colours in those of a page.
fn hint_tone(tone: HintTone) -> Tone {
    match tone {
        HintTone::Red => "bad",
        HintTone::Yellow => "gold",
        HintTone::Cyan | HintTone::Green | HintTone::Description => "good",
        HintTone::Class(class) => tier_tone(class),
        HintTone::White | HintTone::Blue | HintTone::Purple => "text",
    }
}

/// What is put on goes by way of the ordinary bag: how full that one is.
fn ordinary_bag(card: Card, seen: Seen) -> Card {
    let (used, places) = (seen.world.bag.len(), BAG_SLOT_COUNT);
    let tone = if used >= places as usize { "bad" } else { "muted" };
    card.line(tr!("普通背包 {}/{}", used, places), tone)
}

fn piece_card(piece: &UiEquipEntry, seen: Seen, asked_twice: Option<&str>) -> Card {
    let uid = piece.item_uid.to_string();
    let star = if piece.enhance_stars > 0 { format!(" +{}", piece.enhance_stars) } else { String::new() };
    let mut card = Card::new(format!("{}{star}", display_name(&piece.name)), tier_tone(piece.tier))
        .icon(seen.icon(&piece.name))
        .light(Row::Piece(piece).light())
        .badge(tier_label(piece.tier), tier_tone(piece.tier));
    if let Some(tooltip) = xlqy_core::v3_piece_tooltip(seen.world, piece) {
        // The first line is the name, which the card has above.
        for line in xlqy_core::item_hint::hint_lines(&tooltip).into_iter().skip(1) {
            card = card.line(line.text, hint_tone(line.tone));
        }
    } else {
        card = card.line(tr!("{} 级", piece.level), "muted");
        for affix in &piece.affixes {
            let mark = if affix.is_gold { "★ " } else { "" };
            let text = format!("{mark}{}", display_stat_line(&affix.text()));
            card = card.line(text, if affix.is_gold { "gold" } else { "text" });
        }
        if let Some(enchant) = &piece.enchant_label {
            let left = format_remaining_duration_zh(piece.enchant_remaining_secs);
            card = card.line(tr!("附魔：{}（{}）", display_stat_line(enchant), left), "good");
        }
    }
    let place = WorkshopTarget::V3Equip(piece.item_uid).key();
    let asked = asked_twice == Some(&*format!("vault_recycle.{uid}"));
    card.key(key(tr!("穿戴"), "vault_wear", uid.as_str()).gold())
        .key(key(tr!("去工坊附魔"), "vault_workshop", place).then("craft"))
        .key(key(tr!("摆摊"), "vault_sell_piece", uid.as_str()).then("vending"))
        .key(key(tr!("展示"), "chat_show", format!("piece:{uid}")).then("chat"))
        .key(ask_twice(tr!("回收"), key("", "vault_recycle", uid), asked))
}

fn stack_card(stack: &UiStackEntry, seen: Seen) -> Card {
    let name = stack.name.as_str();
    let mut card = Card::new(display_name(name), "text")
        .icon(seen.icon(name))
        .light(Row::Stack(stack).light())
        .badge(format!("×{}", stack.quantity), "gold");
    for affix in &stack.mount_affixes {
        card = card.line(display_stat_line(&affix.text()), "text");
    }
    let shop = |label: &str, tab: &str| key(label, "vault_workshop", tab).then("craft");
    let card = match stack.category {
        _ if name == "秘境卷轴" => card.key(key(tr!("使用"), "v3_open", "realm").gold().then("farm")),
        _ if name == "天兽令" => card.key(key(tr!("使用"), "v3_open", "gacha").gold().then("altar")),
        V3ItemCategory::PetsMounts => card
            .key(key(tr!("出战"), "vault_summon", stack.item_uid.to_string()).gold())
            .key(shop(tr!("去工坊养成"), "pet")),
        V3ItemCategory::Materials => {
            card.key(shop(tr!("去工坊提纯"), "purify")).key(shop(tr!("去工坊炼丹"), "alchemy"))
        }
        V3ItemCategory::GemsTalismans => {
            let for_pets = ["兽魂", "灵泉", "灵羽"].iter().any(|part| name.contains(part));
            card.key(shop(tr!("去工坊使用"), if for_pets { "pet" } else { "enhance" }))
        }
        _ => card,
    };
    card.key(key(tr!("摆摊"), "vault_sell_stack", name).then("vending"))
}
