//! The `hud` snapshot section: what the desktop keeps on screen and the phone
//! used to leave out (experience numbers, status effects, team list, pet,
//! chat and system log, daily tracker, latency, level-up tip). The audit is
//! in docs/mobile-redesign.md §18.

use serde_json::{json, Value};
use xlqy_core::chat_route::{self, chat_channel, ChatRoute};

use crate::status_countdown_impl::StatusCountdown;
use crate::ui;

/// Rebuild interval: the fastest-changing entries are whole seconds.
const INTERVAL_MS: u64 = 200;
const CHAT_LINES: usize = 3;
const SYSTEM_LINES: usize = 4;
/// Equipment slot of the carried pet.
const PET_SLOT: i64 = 9;

#[derive(Default)]
pub struct HudState {
    countdown: StatusCountdown,
    built_at_ms: Option<u64>,
}

impl HudState {
    /// The section when it is due, `None` between rebuilds.
    pub fn due(
        &mut self,
        world: &ui::WorldSnapshot,
        model: &ui::UiModel,
        control: &xlqy_core::ControlClock,
        now_ms: u64,
        now_seconds: f64,
    ) -> Option<Value> {
        if self
            .built_at_ms
            .is_some_and(|built| now_ms.saturating_sub(built) < INTERVAL_MS)
        {
            return None;
        }
        self.built_at_ms = Some(now_ms);
        self.countdown.observe(&world.status_effects, now_seconds);
        let (exp, exp_max) =
            ui::source_level_progress(world.char.level, world.char.exp, world.char.asc_class);
        Some(json!({
            "exp": [exp, exp_max],
            "control": control.status_text().unwrap_or_default(),
            "buffs": buffs(&self.countdown.visible(now_seconds)),
            "team": team(world),
            "leads": leads(world),
            "jumpCd": jump_seconds(control),
            "companion": xlqy_app::companions::has_living_companion(world),
            "pet": pet(world),
            "log": log(world, model),
            "tracker": tracker(model, world),
            "pingMs": crate::runtime::latency::latest_ms(),
            "levelTip": crate::runtime::inbox::LEVEL_UP_TIP.lock().unwrap().message(),
        }))
    }
}

fn buffs(visible: &[(xlqy_core::StatusEffect, i32)]) -> Vec<Value> {
    visible
        .iter()
        .map(|(effect, seconds)| {
            json!({
                "id": effect.effect_id,
                "level": effect.level,
                "secs": seconds,
                "hint": effect.hint,
            })
        })
        .collect()
}

/// Whole seconds until the next jump, as the cooldowns of the skills.
fn jump_seconds(control: &xlqy_core::ControlClock) -> i32 {
    let ticks = f64::from(control.jump_cooldown_ticks());
    (ticks / xlqy_core::jump::SOURCE_TICKS_PER_SECOND).ceil() as i32
}

/// The local character is the leader: its card shows it, not a team row.
fn leads(world: &ui::WorldSnapshot) -> bool {
    ui::team_hud_rows(world).iter().any(|row| row.me && row.leader)
}

/// The desktop shows the profession by the portrait behind the row. For
/// somebody who is offline that counts more.
fn profession(row: &ui::TeamHudRow) -> &'static str {
    if row.offline {
        return xlqy_core::tr!("离线");
    }
    match row.frame / 2 {
        1 => xlqy_core::tr!("儒"),
        2 => xlqy_core::tr!("道"),
        _ => xlqy_core::tr!("释"),
    }
}

/// Teammates; the local character already has its own card.
fn team(world: &ui::WorldSnapshot) -> Vec<Value> {
    ui::team_hud_rows(world)
        .iter()
        .filter(|row| !row.me)
        .map(|row| {
            json!({
                "name": row.name,
                "leader": row.leader,
                "prof": profession(row),
                "offline": row.offline,
                "hpPct": row.life_fraction() * 100.0,
            })
        })
        .collect()
}

fn pet(world: &ui::WorldSnapshot) -> Value {
    let Some(item) = world.equip.iter().find(|item| item.i == PET_SLOT) else {
        return Value::Null;
    };
    let life_max = ui::item_instance_tooltip(world, item).map_or(0, |tooltip| tooltip.life);
    let transmog_skin = world
        .entities
        .iter()
        .find(|e| e.kind == "pet" && e.owner_name == world.char.name && !e.transmog_skin.is_empty())
        .map(|e| e.transmog_skin.clone())
        .unwrap_or_else(|| {
            crate::runtime::inbox::v3::with_latest(|live| {
                live.and_then(|l| l.wardrobe.as_ref())
                    .map(|w| w.pet_skin_override.clone())
                    .unwrap_or_default()
            })
        });
    let transmog_tag = xlqy_core::v3_ui::pet_transmog_strip_tag(&transmog_skin).unwrap_or_default();
    json!({
        "name": if item.pet_name.is_empty() { &item.name } else { &item.pet_name },
        "species": item.name,
        "level": item.pet_level,
        "exp": [item.pet_exp, item.pet_level.pow(3) * (item.item_class + 1)],
        "life": [item.pet_life, life_max],
        "faith": item.pet_faith,
        "transmogSkin": transmog_skin,
        "transmogTag": transmog_tag,
    })
}

pub fn hex(index: u8) -> String {
    let (r, g, b) = chat_route::chat_color(index);
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// Chat line as the desktop prints it, with its channel colour.
pub fn line_view(line: &ui::ChatLine, world: &ui::WorldSnapshot, model: &ui::UiModel) -> (String, String) {
    let text = match chat_route::chat_route(line.channel) {
        Some(ChatRoute::ChatWindow) => {
            let text = xlqy_core::chat_window::readable_text(&line.text);
            chat_route::chat_window_label(&ui::ChatLine { text, ..line.clone() }, &world.char.name)
        }
        Some(ChatRoute::GmBanner) => chat_route::gm_banner_label(line),
        _ => chat_route::system_log_label(line),
    };
    (crate::mobile_snapshot_impl::strip_color_tags(&text), line_color(line, model))
}

pub fn line_color(line: &ui::ChatLine, model: &ui::UiModel) -> String {
    match line.channel {
        chat_channel::GM => "#e97121".to_owned(),
        chat_channel::SYSTEM => {
            let (r, g, b) = xlqy_core::chat_window::kind_color_rgb(line.kind());
            format!("#{r:02x}{g:02x}{b:02x}")
        }
        channel => model
            .chat_colors
            .get(usize::from(channel))
            .map_or_else(|| "#ffe9a8".to_owned(), |index| hex(*index)),
    }
}

/// The player lets this line through: its channel is on, and the options that
/// hide single system lines do not.
pub fn switched_on(line: &ui::ChatLine, model: &ui::UiModel) -> bool {
    let enabled = model.chat_channel_enabled.get(usize::from(line.channel));
    enabled.copied().unwrap_or(true) && option_allows(line, model)
}

/// The options that hide single system lines let this one through.
pub fn option_allows(line: &ui::ChatLine, model: &ui::UiModel) -> bool {
    chat_route::options_allow(&model.system_options, line)
}

fn log(world: &ui::WorldSnapshot, model: &ui::UiModel) -> Value {
    let last = |route: ChatRoute, count: usize| -> Vec<Value> {
        let visible = world
            .chat_log
            .iter()
            .rev()
            .filter(|line| chat_route::routes_to(line, route))
            .filter(|line| switched_on(line, model))
            .filter(|line| route != ChatRoute::SystemLog || model.chat_window.system_box.shows(line));
        let mut lines: Vec<Value> = xlqy_core::chat_window::gain_feed(visible)
            .take(count)
            .map(|(line, _)| {
                let (text, color) = line_view(&line, world, model);
                json!({ "text": text, "color": color, "n": line.serial })
            })
            .collect();
        lines.reverse();
        lines
    };
    json!({
        "chat": last(ChatRoute::ChatWindow, CHAT_LINES),
        "system": if model.system_options[ui::SystemOption::SystemLog.index()] {
            last(ChatRoute::SystemLog, SYSTEM_LINES)
        } else {
            Vec::new()
        },
        "gm": last(ChatRoute::GmBanner, 1),
        "unread": xlqy_core::chat_window::unread_marks(model, world),
        // The number of the newest line of any kind: lower again after 清屏.
        "n": world.chat_log.last().map_or(0, |line| line.serial),
    })
}

fn tracker(model: &ui::UiModel, world: &ui::WorldSnapshot) -> Value {
    let view = xlqy_core::activity_hub::project_tracker(model, world);
    json!({
        "points": [view.points, view.points_cap],
        "chests": view.claimable_chests,
        "unaccepted": view.unaccepted_commissions,
        "rows": view.rows.iter().map(|row| json!({
            "tag": row.kind_tag,
            "title": row.title,
            "where": row.location,
            "progress": [row.progress, row.required],
            "done": row.completed,
        })).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
#[path = "hud_projection_tests.rs"]
mod tests;
