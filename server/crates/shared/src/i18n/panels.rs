//! Panel frames with server-built display text, localized per recipient at
//! the send boundary: the 日志 page (`S2cPlayerLogPage` / `Append`), 福利
//! (`S2cWelfareStatus`), 邮箱 (`S2cMailboxStatus`), 挂机 (`S2cAfkStatus`), the equipment
//! upgrade / refine windows and the panels of 3.0 (`S2cV3State`).
//!
//! Like [`super::dialogue`], only an English session's outbound copy is
//! rewritten; game state, saves, ids and request fields never change.
//! Message texts are matched against `server.messages` (exact entry or the
//! most specific template, with entity names inside shown through the
//! glossary). Reward lists (`金创药×3、钱×100`) are localized part by part.
//! Entity names that are display-only in these frames (commission targets
//! and maps, item names of the offline rates) go
//! through the glossary; no client sends them back. A text without a
//! translation stays Chinese and is counted (`missing_total`).

use crate::afk::AfkStatus;
use crate::encode::{decode_s2c, encode_s2c};
use crate::models::S2cMsg;
use crate::proto::wrapper::xlqy3::proto::AnyS2c;
use crate::welfare::WelfareStatus;

use super::dialogue::localize_display;
use super::{display_name, text, Locale};

/// Frames handled here.
pub const PANEL_FRAMES: &[AnyS2c] = &[
    AnyS2c::S2cPlayerLogPage,
    AnyS2c::S2cPlayerLogAppend,
    AnyS2c::S2cWelfareStatus,
    AnyS2c::S2cMailboxStatus,
    AnyS2c::S2cAfkStatus,
    AnyS2c::S2cEquipmentUpgradePreview,
    AnyS2c::S2cEquipmentUpgradeResult,
    AnyS2c::S2cEquipmentRefineState,
    AnyS2c::S2cV3State,
];

/// Domains of a panel text: server code first, then data-declared names and
/// texts (achievements, seasons), then quest texts (activity task names).
const PANEL_DOMAINS: &[&str] = &["server.messages", "misc", "script.messages", "tasks.text"];

/// The localized frame, or `None` to send it unchanged.
pub fn localize_panel_frame(locale: Locale, kind: AnyS2c, frame: &[u8]) -> Option<Vec<u8>> {
    locale.catalog()?;
    if !text::contains_cjk(&String::from_utf8_lossy(frame)) {
        return None;
    }
    match kind {
        AnyS2c::S2cPlayerLogPage | AnyS2c::S2cPlayerLogAppend => {
            crate::player_log::codec::relabel_frame(frame, &|line| panel_text(locale, line))
        }
        AnyS2c::S2cWelfareStatus => {
            let mut status = crate::welfare::codec::decode_status_frame(frame)?;
            localize_welfare(locale, &mut status)
                .then(|| crate::welfare::codec::status_frame(&status))
        }
        AnyS2c::S2cMailboxStatus => {
            let mut status = crate::mailbox::codec::decode_status_frame(frame)?;
            localize_mailbox(locale, &mut status)
                .then(|| crate::mailbox::codec::status_frame(&status))
        }
        AnyS2c::S2cAfkStatus => {
            let mut status = crate::afk::codec::decode_status_frame(frame)?;
            localize_afk(locale, &mut status).then(|| crate::afk::codec::status_frame(&status))
        }
        AnyS2c::S2cV3State => {
            let mut state = crate::v3::codec::decode_state_frame(frame)?;
            localize_v3(locale, &mut state).then(|| crate::v3::codec::encode_state_frame(&state))
        }
        _ => {
            let mut msg = decode_s2c(frame).ok()?;
            let message = match &mut msg {
                S2cMsg::EquipmentUpgradePreview(preview) => &mut preview.message,
                S2cMsg::EquipmentUpgradeResult(result) => &mut result.message,
                S2cMsg::EquipmentRefineState(state) => &mut state.message,
                _ => return None,
            };
            let value = panel_text(locale, message);
            replace(message, value).then(|| encode_s2c(&msg))
        }
    }
}

/// A server-built panel text in `locale`: an exact entry, a glossary name, a
/// template, or else a `、`-joined list localized part by part. `None` keeps
/// the Chinese.
pub fn panel_text(locale: Locale, source: &str) -> Option<String> {
    if !text::contains_cjk(source) {
        return None;
    }
    if source.contains('、') {
        // A whole sentence of the catalogue is not a list.
        if let Some(text) = display_name(locale, source).map(str::to_owned).or_else(|| reward_list(locale, source)) {
            return Some(text);
        }
    }
    localize_display(locale, PANEL_DOMAINS, "server.messages", source)
        .or_else(|| item_count(locale, source))
        .or_else(|| money(source))
}

/// `名称×3` with a glossary name: `English x3`.
fn item_count(locale: Locale, part: &str) -> Option<String> {
    let (name, count) = part.rsplit_once('×')?;
    if count.is_empty() || !count.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let trimmed = name.trim();
    if trimmed == "钱" {
        return Some(format!("Coins x{count}"));
    }
    display_name(locale, trimmed).map(|name| format!("{name} x{count}"))
}

/// `5万钱` as `50,000 coins`.
fn money(part: &str) -> Option<String> {
    let amount = crate::v3::currency::parse_money_zh(part.strip_suffix('钱')?.trim_end())?;
    Some(format!("{} coins", crate::v3::currency::format_money_commas(amount)))
}

/// A `、`-joined reward list: every part localized (a reward template such as
/// `钱×{}`, an item count, a name), joined with `, `. `None` when no part
/// could be translated.
fn reward_list(locale: Locale, source: &str) -> Option<String> {
    let mut any = false;
    let parts: Vec<String> = source
        .split('、')
        .map(|part| {
            let shown = item_count(locale, part)
                .or_else(|| money(part))
                .or_else(|| localize_display(locale, PANEL_DOMAINS, "server.messages", part));
            any |= shown.is_some();
            shown.unwrap_or_else(|| part.to_owned())
        })
        .collect();
    any.then(|| parts.join(", "))
}

/// A text of several lines is translated line by line.
fn body_field(locale: Locale, body: &mut String) -> bool {
    if !body.contains('\n') {
        return text_field(locale, body);
    }
    let mut lines: Vec<String> = body.split('\n').map(str::to_owned).collect();
    let mut changed = false;
    for line in &mut lines {
        changed |= text_field(locale, line);
    }
    if changed {
        *body = lines.join("\n");
    }
    changed
}

fn localize_mailbox(locale: Locale, status: &mut crate::mailbox::MailboxStatus) -> bool {
    let mut changed = text_field(locale, &mut status.message);
    for mail in &mut status.mails {
        changed |= text_field(locale, &mut mail.title);
        changed |= body_field(locale, &mut mail.body);
        changed |= name_field(locale, &mut mail.sender);
        for reward in &mut mail.rewards {
            changed |= name_field(locale, &mut reward.name);
        }
    }
    changed
}

fn localize_welfare(locale: Locale, status: &mut WelfareStatus) -> bool {
    let mut changed = text_field(locale, &mut status.message);
    changed |= text_field(locale, &mut status.sign_daily_contents);
    changed |= text_field(locale, &mut status.season_name);
    for source in &mut status.sources {
        changed |= text_field(locale, &mut source.label);
    }
    for chest in &mut status.chests {
        changed |= text_field(locale, &mut chest.contents);
    }
    for milestone in &mut status.sign_milestones {
        changed |= text_field(locale, &mut milestone.contents);
    }
    for chest in &mut status.weekly_chests {
        changed |= text_field(locale, &mut chest.contents);
    }
    for level in &mut status.season_levels {
        changed |= text_field(locale, &mut level.contents);
    }
    for trial in &mut status.trials {
        // `id` is the page key and stays as it is.
        changed |= text_field(locale, &mut trial.name);
        changed |= text_field(locale, &mut trial.top_grade_contents);
    }
    for event in &mut status.calendar {
        changed |= text_field(locale, &mut event.name);
        changed |= text_field(locale, &mut event.place);
    }
    for achievement in &mut status.achievements {
        // `id` is the claim key and stays as it is.
        changed |= text_field(locale, &mut achievement.name);
        changed |= text_field(locale, &mut achievement.category);
        changed |= text_field(locale, &mut achievement.description);
        changed |= text_field(locale, &mut achievement.contents);
    }
    changed
}

fn localize_afk(locale: Locale, status: &mut AfkStatus) -> bool {
    let mut changed = text_field(locale, &mut status.message);
    for row in &mut status.commissions {
        changed |= name_field(locale, &mut row.target);
        changed |= name_field(locale, &mut row.map);
        changed |= text_field(locale, &mut row.reward);
    }
    if let Some(daily) = &mut status.daily {
        changed |= localize_daily(locale, daily);
    }
    for (name, _) in &mut status.offline_rate.items {
        changed |= name_field(locale, name);
    }
    if let Some(report) = &mut status.last_report {
        for (name, _) in &mut report.items {
            changed |= name_field(locale, name);
        }
    }
    changed
}

/// Only the reward texts. Item, monster, node, skill and map names stay
/// Chinese: clients match them with the bag and the map's placements (neither
/// is localized on the wire) and show them through their name table.
fn localize_daily(locale: Locale, daily: &mut crate::afk::DailyTasksView) -> bool {
    let mut changed = text_field(locale, &mut daily.reward);
    for text in daily.kill_choices.iter_mut().chain(&mut daily.deliver_choices) {
        changed |= text_field(locale, text);
    }
    for row in &mut daily.purchases {
        changed |= text_field(locale, &mut row.reward);
        changed |= text_field(locale, &mut row.pet_reward);
    }
    changed
}

/// Only the texts. Names (items, titles, maps, attributes) stay Chinese:
/// clients look them up in the bag, the art and the map, and show them
/// through their name table.
fn localize_v3(locale: Locale, state: &mut crate::v3::codec::V3StateWire) -> bool {
    let mut changed = text_field(locale, &mut state.message);
    changed |= text_field(locale, &mut state.period_label);
    changed |= text_field(locale, &mut state.last_gacha_reward);
    changed |= listed_field(locale, &mut state.title_total_bonus_summary);
    for option in &mut state.realm_options {
        changed |= text_field(locale, &mut option.label);
        for tier in &mut option.timed_tiers {
            changed |= text_field(locale, &mut tier.label);
        }
    }
    for row in &mut state.tower_ranks {
        changed |= text_field(locale, &mut row.weekly_reward_preview);
    }
    for title in &mut state.titles {
        changed |= text_field(locale, &mut title.description);
        changed |= text_field(locale, &mut title.condition_text);
        changed |= listed_field(locale, &mut title.bonus_summary);
    }
    for milestone in &mut state.title_milestones {
        changed |= text_field(locale, &mut milestone.label);
        changed |= listed_field(locale, &mut milestone.bonus_summary);
    }
    for cap in &mut state.daily_caps {
        changed |= text_field(locale, &mut cap.label);
    }
    if let Some(power) = &mut state.combat_power {
        changed |= text_field(locale, &mut power.realm_label);
        changed |= text_field(locale, &mut power.advice);
    }
    for map in &mut state.map_recommendations {
        changed |= text_field(locale, &mut map.tier_label);
        changed |= text_field(locale, &mut map.material_tier_label);
    }
    changed
}

/// A list the 3.0 panels join with ` · `, part by part.
fn listed_field(locale: Locale, field: &mut String) -> bool {
    let mut parts: Vec<String> = field.split(" · ").map(str::to_owned).collect();
    let mut changed = false;
    for part in &mut parts {
        changed |= text_field(locale, part);
    }
    if changed {
        *field = parts.join(" · ");
    }
    changed
}

fn text_field(locale: Locale, field: &mut String) -> bool {
    let value = panel_text(locale, field);
    replace(field, value)
}

fn name_field(locale: Locale, field: &mut String) -> bool {
    if !text::contains_cjk(field) {
        return false;
    }
    let value = display_name(locale, field)
        .map(str::to_owned)
        .or_else(|| panel_text(locale, field));
    replace(field, value)
}

fn replace(field: &mut String, value: Option<String>) -> bool {
    match value {
        Some(value) if value != *field => {
            *field = value;
            true
        }
        _ => false,
    }
}
