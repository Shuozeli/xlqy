//! 万兽仙坛 and 称号殿.

use xlqy_core::i18n::{counted_name, display_name};
use xlqy_core::tr;
use xlqy_core::v3_ui::{
    format_remaining_duration_zh, gacha_rates, mythic_passive_rows, passive_for_item,
    GachaOutcomeUiView, GachaTier, UiTitleEntry, V3LiveState,
};

use super::page::{key, tier_tone, Card, Page, Stage, Tone};
use super::wardrobe::WardrobeTab;
use super::wheel::Wheel;
use super::Seen;
use crate::overhead_titles::classify_motif;

const TABS: [&str; 5] = ["gacha", "rates", "history", "titles", "wardrobe"];

pub(super) struct Altar {
    pub tab: &'static str,
    pub title_filter: u8,
    pub owned_only: bool,
    /// The id of the title in the preview; empty for the one that is worn.
    pub shown_title: String,
    pub wheel: Wheel,
    pub wardrobe: WardrobeTab,
}

impl Default for Altar {
    fn default() -> Self {
        Self {
            tab: TABS[0],
            title_filter: 0,
            owned_only: false,
            shown_title: String::new(),
            wheel: Wheel::default(),
            wardrobe: WardrobeTab::default(),
        }
    }
}

fn outcome_card(outcome: &GachaOutcomeUiView, seen: Seen) -> Card {
    let tier = GachaTier::from_u8(outcome.tier);
    let tone: Tone = match tier {
        GachaTier::Mythic => "tier4",
        GachaTier::Rare => "tier3",
        GachaTier::Growth => "text",
    };
    let label = if outcome.triggered_hard_pity { tr!("保底触发") } else { tier.full_label() };
    Card::new(counted_name(&outcome.item_name, u64::from(outcome.count)), tone)
        .icon(seen.icon(&outcome.item_name))
        .badge(label, tone)
        .line(passive_for_item(&outcome.item_name, outcome.tier), "muted")
}

impl Altar {
    pub(super) fn go_to(&mut self, tab: &str) {
        self.tab = TABS.into_iter().find(|id| *id == tab).unwrap_or(self.tab);
    }

    pub(super) fn receive(&mut self, live: &V3LiveState, now: f64) {
        if let Some(gacha) = &live.gacha {
            self.wheel.receive(gacha, live.ok, now);
        }
        if let Some(w) = &live.wardrobe {
            self.wardrobe.draft.sync_from_equipped(w);
        }
    }

    pub(super) fn page(&self, seen: Seen) -> Page {
        let mut page = Page {
            title: tr!("万兽仙坛 · 称号殿 · 衣橱").into(),
            tabs: vec![
                ("gacha", tr!("万兽仙坛")),
                ("rates", tr!("奖池概率")),
                ("history", tr!("召唤记录")),
                ("titles", tr!("称号殿")),
                ("wardrobe", tr!("衣橱")),
            ],
            tab: self.tab,
            columns: 2,
            ..Page::default()
        };
        match self.tab {
            "rates" => rates(&mut page),
            "history" => {
                page.empty = tr!("暂无抽卡记录，快去试手气吧！").into();
                page.cards = self.wheel.history().iter().map(|one| outcome_card(one, seen)).collect();
            }
            "titles" => self.titles(&mut page, seen),
            "wardrobe" => self.wardrobe.fill(&mut page, seen),
            _ => self.gacha(&mut page, seen),
        }
        page
    }

    fn gacha(&self, page: &mut Page, seen: Seen) {
        let gacha = seen.live.and_then(|live| live.gacha.clone()).unwrap_or_default();
        page.line(tr!("天兽令 {} 枚 · 可以自由交易", gacha.token_count), "gold");
        page.line(
            tr!("传世神兽保底 {} / {}", gacha.mythic_pity, gacha.mythic_hard_pity),
            "tier4",
        );
        page.line(tr!("珍稀灵兽保底 {} / {}", gacha.rare_pity, gacha.rare_hard_pity), "tier3");
        page.wheel = Some(self.wheel.json(seen));
        page.foot = self.wheel.keys(gacha.token_count);
    }

    fn titles(&self, page: &mut Page, seen: Seen) {
        let Some(live) = seen.live else {
            page.empty = tr!("正在同步称号").into();
            return;
        };
        let shown = shown_title(&live.titles, &self.shown_title);
        page.stage = shown.map(title_stage);
        if live.equipped_title_name.is_empty() {
            page.line(tr!("头顶外观：已隐藏"), "muted");
        } else {
            page.line(
                tr!("佩戴：【{}】", display_name(&live.equipped_title_name)),
                tier_tone(live.equipped_title_tier),
            );
            page.foot = vec![key(tr!("隐藏头顶"), "title_hide", "")];
        }
        let bonus = Some(live.title_total_bonus_summary.as_str()).filter(|text| !text.is_empty());
        page.line(
            tr!(
                "图鉴收集进度：{} / {} · 全部加成：{}",
                live.title_owned_count,
                live.titles.len(),
                bonus.unwrap_or(tr!("暂无加成"))
            ),
            "text",
        );
        let steps: Vec<_> = live
            .title_milestones
            .iter()
            .map(|step| {
                let mark = if step.reached { "✓" } else { "○" };
                format!("{mark} {} {} {}", step.required_count, step.label, step.bonus_summary)
            })
            .collect();
        if !steps.is_empty() {
            page.line(steps.join("  ·  "), "muted");
        }
        let kinds = [tr!("全部"), tr!("打宝"), tr!("周榜"), tr!("宠骑"), tr!("经商"), tr!("成长")];
        let mut choices: Vec<_> = kinds
            .into_iter()
            .zip(0u8..)
            .map(|(label, id)| {
                key(label, "title_filter", "").number(id.into()).chosen(self.title_filter == id)
            })
            .collect();
        choices.push(key(tr!("仅看已解锁"), "title_owned", "").chosen(self.owned_only));
        page.choices.push((String::new(), choices));
        page.empty = tr!("当前筛选下暂无称号记录").into();
        page.cards = live
            .titles
            .iter()
            .filter(|title| self.title_filter == 0 || title.category == self.title_filter)
            .filter(|title| title.owned || !self.owned_only)
            .map(|title| title_card(title, shown.is_some_and(|shown| shown.id == title.id)))
            .collect();
    }
}

/// The title chosen for the preview, else the one that is worn, else the first.
fn shown_title<'a>(titles: &'a [UiTitleEntry], chosen: &str) -> Option<&'a UiTitleEntry> {
    let chosen = titles.iter().find(|title| title.id == chosen);
    chosen.or_else(|| titles.iter().find(|title| title.equipped)).or(titles.first())
}

fn title_stage(title: &UiTitleEntry) -> Stage {
    let motif = classify_motif(&title.name, title.tier);
    let state = if title.equipped {
        (tr!("当前佩戴中").into(), "gold")
    } else if title.owned {
        title_state(title)
    } else {
        (tr!("未解锁 · 特效试穿预览").into(), "muted")
    };
    Stage {
        title: title.name.clone(),
        tier: title.tier,
        lines: vec![
            (format!("【{}】", display_name(&title.name)), tier_tone(title.tier)),
            state,
            (tr!("{}特效", motif.school_label()), tier_tone(title.tier)),
            (motif.vfx_summary(title.tier).into(), "text"),
        ],
    }
}

fn title_state(title: &UiTitleEntry) -> (String, Tone) {
    if title.owned && title.timed {
        (format_remaining_duration_zh(title.expires_remaining_secs), "warn")
    } else if title.owned {
        (tr!("永久").into(), "good")
    } else if title.timed {
        (tr!("限时7天").into(), "muted")
    } else {
        (tr!("未解锁").into(), "muted")
    }
}

fn title_card(title: &UiTitleEntry, shown: bool) -> Card {
    let (state, tone) = title_state(title);
    let card = Card::new(format!("【{}】", display_name(&title.name)), tier_tone(title.tier))
        .badge(state, tone)
        .line(title.bonus_summary.as_str(), "good")
        .line(title.condition_text.as_str(), "muted")
        .key(key(tr!("预览"), "title_show", title.id.as_str()).chosen(shown));
    match (title.owned, title.equipped) {
        (true, true) => card.key(key(tr!("卸下"), "title_hide", "")),
        (true, false) => card.key(key(tr!("佩戴"), "title_wear", title.id.as_str()).gold()),
        _ => card,
    }
}

fn rates(page: &mut Page) {
    for (tier, share, text) in gacha_rates() {
        let tone = match tier {
            GachaTier::Mythic => "tier4",
            GachaTier::Rare => "tier3",
            GachaTier::Growth => "text",
        };
        page.line(format!("{share}  {text}"), tone);
    }
    page.cards = mythic_passive_rows()
        .into_iter()
        .map(|(name, passive)| Card::new(name, "tier4").line(passive, "text"))
        .collect();
}
