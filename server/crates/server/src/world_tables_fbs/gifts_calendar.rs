//! FlatBuffers decoders for event calendar, old player gifts, and holiday gifts.

use anyhow::{anyhow, bail, Result};
use xlqy3_shared::world_tables_fb as fb;

use super::{opt_str, str_vec, verify};
use crate::gift_codes::rules::{Base, BaseItem, GiftRules, Line, LineItem, Personal};
use crate::holiday_gifts::rules::{Day, File as HolidayGiftsFile, Gift, GiftItem};
use crate::operations::calendar::{
    Declaration as CalendarDecl, DeclaredEvent, DeclaredMultiplier, DeclaredWeekday,
    MultiplierKind,
};

pub(crate) fn decode_event_calendar(bytes: &[u8]) -> Result<CalendarDecl> {
    let root = verify(bytes)?;
    let t = root
        .event_calendar()
        .ok_or_else(|| anyhow!("missing event_calendar"))?;
    let mut multipliers = Vec::new();
    if let Some(mv) = t.multipliers() {
        for m in mv.iter() {
            let kind = match m.kind() {
                fb::CalendarMultiplierKind::KillExp => MultiplierKind::KillExp,
                fb::CalendarMultiplierKind::KillNumen => MultiplierKind::KillNumen,
                fb::CalendarMultiplierKind::GlobalExp => MultiplierKind::GlobalExp,
                other => bail!("unknown CalendarMultiplierKind {:?}", other),
            };
            let mut weekdays = Vec::new();
            if let Some(wv) = m.weekdays() {
                for w in wv.iter() {
                    weekdays.push(match w {
                        fb::CalendarWeekday::Mon => DeclaredWeekday::Mon,
                        fb::CalendarWeekday::Tue => DeclaredWeekday::Tue,
                        fb::CalendarWeekday::Wed => DeclaredWeekday::Wed,
                        fb::CalendarWeekday::Thu => DeclaredWeekday::Thu,
                        fb::CalendarWeekday::Fri => DeclaredWeekday::Fri,
                        fb::CalendarWeekday::Sat => DeclaredWeekday::Sat,
                        fb::CalendarWeekday::Sun => DeclaredWeekday::Sun,
                        other => bail!("unknown CalendarWeekday {:?}", other),
                    });
                }
            }
            multipliers.push(DeclaredMultiplier {
                id: opt_str(m.id()),
                name: opt_str(m.name()),
                enabled: m.enabled(),
                kind,
                percent: m.percent(),
                from: m.has_from_date().then(|| opt_str(m.from_date())),
                to: m.has_to_date().then(|| opt_str(m.to_date())),
                weekdays,
            });
        }
    }
    Ok(CalendarDecl {
        format: opt_str(t.format()),
        version: t.version(),
        provenance: String::new(),
        events: t
            .events()
            .map(|ev| {
                ev.iter()
                    .map(|e| DeclaredEvent {
                        id: opt_str(e.id()),
                        enabled: e.enabled(),
                        from: e.has_from_date().then(|| opt_str(e.from_date())),
                        to: e.has_to_date().then(|| opt_str(e.to_date())),
                        always_open: e.always_open(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        multipliers,
    })
}

fn decode_gift_line(l: Option<fb::OldGiftLineTable<'_>>) -> Result<Line> {
    let l = l.ok_or_else(|| anyhow!("missing OldGiftLineTable"))?;
    Ok(Line {
        max: l.max_val(),
        gold_each: l.gold_each(),
        items: l
            .items()
            .map(|iv| {
                iv.iter()
                    .map(|i| LineItem {
                        name: opt_str(i.name()),
                        every: i.every(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
    })
}

pub(crate) fn decode_old_player_gifts(bytes: &[u8]) -> Result<GiftRules> {
    let root = verify(bytes)?;
    let t = root
        .old_player_gifts()
        .ok_or_else(|| anyhow!("missing old_player_gifts"))?;
    Ok(GiftRules {
        format: opt_str(t.format()),
        version: t.version(),
        batch: opt_str(t.batch()),
        min_online_hours: t.min_online_hours(),
        free_money_per_character: t.free_money_per_character(),
        title_id: opt_str(t.title_id()),
        everyone: Base {
            gold: t.everyone_gold(),
            items: t
                .everyone_items()
                .map(|iv| {
                    iv.iter()
                        .map(|i| BaseItem {
                            name: opt_str(i.name()),
                            count: i.count(),
                        })
                        .collect()
                })
                .unwrap_or_default(),
        },
        personal: Personal {
            online_hours: decode_gift_line(t.online_hours())?,
            tower_floor: decode_gift_line(t.tower_floor())?,
            enhance_stars: decode_gift_line(t.enhance_stars())?,
            pet_aptitude: decode_gift_line(t.pet_aptitude())?,
            saved_wan: decode_gift_line(t.saved_wan())?,
        },
    })
}

pub(crate) fn decode_holiday_gifts(bytes: &[u8]) -> Result<HolidayGiftsFile> {
    let root = verify(bytes)?;
    let t = root
        .holiday_gifts()
        .ok_or_else(|| anyhow!("missing holiday_gifts"))?;
    let mut gifts = Vec::new();
    if let Some(gv) = t.gifts() {
        for g in gv.iter() {
            let from = Day::try_from(opt_str(g.from_date())).map_err(anyhow::Error::msg)?;
            let to = Day::try_from(opt_str(g.to_date())).map_err(anyhow::Error::msg)?;
            gifts.push(Gift {
                id: opt_str(g.id()),
                title: opt_str(g.title()),
                letter: str_vec(g.letter()),
                from,
                to,
                usable_days: g.usable_days(),
                bound: g.bound(),
                items: g
                    .items()
                    .map(|iv| {
                        iv.iter()
                            .map(|i| GiftItem {
                                name: opt_str(i.name()),
                                count: i.count(),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            });
        }
    }
    Ok(HolidayGiftsFile {
        format: opt_str(t.format()),
        version: t.version(),
        _provenance: String::new(),
        gifts,
    })
}
