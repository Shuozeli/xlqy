//! The ring of 万兽仙坛: the light that runs over sixteen prizes, and the
//! cards of what was won. When it does what is shared with the desktop
//! (`screen_ui/gacha_wheel`); `WheelStage.gd` draws it.

#[allow(dead_code)] // The desktop has windows on the ring that are pages here.
#[path = "../../../../src/screen_ui/gacha_wheel/state.rs"]
mod state;
#[path = "../../../../src/screen_ui/gacha_wheel/looks.rs"]
mod looks;

use serde_json::{json, Value};
use xlqy_core::i18n::{counted_name, display_name};
use xlqy_core::tr;
use xlqy_core::v3_ui::{
    passive_for_item, wheel_slots, GachaOutcomeUiView, GachaTier, GachaWheelUiView,
};

use self::looks::{slot_colors, slot_halo, SlotLook, GRID_POS};
use self::state::{ease_back_out, GachaPhase, GachaWheelState, Place};
use super::page::{key, Key};
use super::Seen;
use crate::view_json::with;

pub(crate) use self::looks::Rgba;

/// `WheelStage.gd` puts the middle of the ring here.
const CENTER: Place = [0.0, 0.0];
/// An answer that never comes does not lock the keys for ever.
const ANSWER_SECS: f64 = 5.0;

#[derive(Default)]
pub(super) struct Wheel(GachaWheelState);

/// What moves on the ring, for one frame.
pub(crate) struct WheelFrame {
    /// `idle`, `spin`, `one` or `ten`.
    pub phase: &'static str,
    /// The slot under the light.
    pub cursor: usize,
    /// The light has come to rest on the prize.
    pub locked: bool,
    /// How far the card of a single pull has come up; 1 when it stands.
    pub pop: f32,
    /// The cards that are turned over, one bit each.
    pub open: u16,
    pub shake: Place,
    pub slots: [SlotFrame; 16],
}

pub(crate) struct SlotFrame {
    pub fill: Rgba,
    pub edge: Rgba,
    pub width: f32,
    pub grows: f32,
    pub halo: Option<Rgba>,
}

/// A spark, or a ring that spreads (`width` is its line).
pub(crate) struct Spark {
    pub at: Place,
    pub radius: f32,
    pub width: Option<f32>,
    pub color: Rgba,
}

fn prize(name: &str, tier: GachaTier, label: String, seen: Seen) -> Value {
    // The 极品 pets wear the plain pet's picture, as on the desktop.
    let icon = match (seen.icon(name), name.strip_prefix("极品")) {
        ("", Some(plain)) => seen.icon(plain),
        (icon, _) => icon,
    };
    json!({
        "label": label,
        "badge": tier.short_badge(),
        "kind": tier.full_label(),
        "emblem": tier.emblem_char(),
        "tier": tier as u8,
        "icon": icon,
        "text": passive_for_item(name, tier as u8),
    })
}

fn won(outcome: &GachaOutcomeUiView, seen: Seen) -> Value {
    let tier = GachaTier::from_u8(outcome.tier);
    let label = counted_name(&outcome.item_name, u64::from(outcome.count));
    let prize = prize(&outcome.item_name, tier, label, seen);
    if outcome.triggered_hard_pity {
        return with(prize, json!({ "badge": tr!("保底触发") }));
    }
    prize
}

impl Wheel {
    pub(super) fn history(&self) -> &[GachaOutcomeUiView] {
        &self.0.history
    }

    pub(super) fn receive(&mut self, gacha: &GachaWheelUiView, ok: bool, now: f64) {
        self.0.sync_server_state(gacha, ok, now, CENTER);
    }

    pub(super) fn ask(&mut self, pulls: u8, now: f64) {
        self.0.phase = GachaPhase::Idle;
        self.0.begin_pending(pulls, now);
    }

    /// Whether other keys belong under the ring now.
    pub(super) fn tick(&mut self, now: f64) -> bool {
        let before = self.stands();
        self.0.tick(now, CENTER);
        if now - self.0.pending_started_at >= ANSWER_SECS {
            self.0.pending_pulls = 0;
        }
        before != self.stands()
    }

    fn stands(&self) -> (&'static str, bool, bool) {
        (self.phase(), self.all_open(), self.0.pending_pulls > 0)
    }

    fn phase(&self) -> &'static str {
        match self.0.phase {
            GachaPhase::Idle => "idle",
            GachaPhase::Spinning { .. } => "spin",
            GachaPhase::SingleReveal { .. } => "one",
            GachaPhase::TenPull { .. } => "ten",
        }
    }

    fn all_open(&self) -> bool {
        match &self.0.phase {
            GachaPhase::TenPull { outcomes, flipped, .. } => {
                flipped.iter().take(outcomes.len()).all(|open| *open)
            }
            _ => true,
        }
    }

    /// One step on: see the prize at once, turn all cards, put the prizes away.
    pub(super) fn next(&mut self, now: f64) {
        match self.phase() {
            "spin" => self.0.skip_active(now, CENTER),
            "ten" if !self.all_open() => self.0.flip_all_ten(now, CENTER),
            _ => self.0.phase = GachaPhase::Idle,
        }
    }

    pub(super) fn turn_card(&mut self, card: i32, now: f64) {
        if let Ok(card) = usize::try_from(card) {
            self.0.flip_ten_card(card, now, CENTER);
        }
    }

    pub(super) fn toggle_quick(&mut self) {
        self.0.skip_animation = !self.0.skip_animation;
    }

    pub(super) fn keys(&self, tokens: u64) -> Vec<Key> {
        let free = self.phase() != "spin" && self.0.pending_pulls == 0;
        let mut keys = vec![
            key(tr!("召唤一次"), "gacha_pull", "").when(free && tokens >= 1),
            key(tr!("召唤十次"), "gacha_pull_ten", "").gold().when(free && tokens >= 10),
            key(tr!("跳过动画"), "gacha_quick", "").chosen(self.0.skip_animation),
        ];
        let step = match self.phase() {
            "spin" => tr!("立即揭晓"),
            "one" => tr!("收入背包"),
            "ten" if self.all_open() => tr!("收下全部"),
            "ten" => tr!("一键全翻"),
            _ => return keys,
        };
        keys.push(key(step, "gacha_next", ""));
        keys
    }

    pub(super) fn json(&self, seen: Seen) -> Value {
        let mut slots = wheel_slots().map(|slot| {
            prize(slot.canonical_item, slot.tier, slot.short_label.to_owned(), seen)
        });
        // The ring has no place for every prize: the slot takes its name.
        if let Some((slot, name, tier)) = &self.0.slot_override {
            slots[*slot] = prize(name, *tier, display_name(name), seen);
        }
        let slots: Vec<_> = slots
            .into_iter()
            .zip(GRID_POS)
            .map(|(slot, (row, column))| with(slot, json!({ "row": row, "column": column })))
            .collect();
        let won: Vec<_> = match &self.0.phase {
            GachaPhase::SingleReveal { outcome, .. } => vec![won(outcome, seen)],
            GachaPhase::TenPull { outcomes, .. } => {
                outcomes.iter().map(|outcome| won(outcome, seen)).collect()
            }
            _ => Vec::new(),
        };
        json!({
            "phase": self.phase(),
            "allOpen": self.all_open(),
            "slots": slots,
            "won": won,
        })
    }

    pub(super) fn frame(&self, now: f64) -> WheelFrame {
        let state = &self.0;
        let tiers = wheel_slots().map(|slot| slot.tier);
        let slots = std::array::from_fn(|slot| {
            let special = state.slot_override.as_ref().filter(|(at, ..)| *at == slot);
            let tier = special.map_or(tiers[slot], |(.., tier)| *tier);
            let look = SlotLook::of(state, slot);
            let (fill, edge, width) = slot_colors(look, tier);
            SlotFrame { fill, edge, width, grows: look.grows(), halo: slot_halo(look, tier) }
        });
        let pop = match state.phase {
            GachaPhase::SingleReveal { started_at, .. } => {
                ease_back_out(((now - started_at) / 0.36).clamp(0.0, 1.0) as f32)
            }
            _ => 1.0,
        };
        let open = match &state.phase {
            GachaPhase::TenPull { flipped, .. } => {
                (0..).zip(flipped).filter(|(_, open)| **open).fold(0, |all, (i, _)| all | 1 << i)
            }
            _ => 0,
        };
        WheelFrame {
            phase: self.phase(),
            cursor: state.cursor_slot % 16,
            locked: state.lock_on_highlight,
            pop,
            open,
            shake: state.shake_offset(now),
            slots,
        }
    }

    pub(super) fn sparks(&self) -> Vec<Spark> {
        let faded = |[r, g, b]: [u8; 3], alpha: f32| [r, g, b, alpha as u8];
        let waves = self.0.shockwaves.iter().map(|wave| {
            let t = (wave.life / wave.max_life).clamp(0.0, 1.0);
            Spark {
                at: [wave.x, wave.y],
                radius: wave.r,
                width: Some((1.0 - t) * 3.5 + 0.8),
                color: faded(wave.color, (1.0 - t) * 195.0),
            }
        });
        let sparks = self.0.particles.iter().map(|spark| {
            let t = (spark.life / spark.max_life).clamp(0.0, 1.0);
            Spark {
                at: [spark.x, spark.y],
                radius: (spark.size * (1.0 - t * 0.45)).max(1.0),
                width: None,
                color: faded(spark.color, (1.0 - t * t) * 240.0),
            }
        });
        waves.chain(sparks).collect()
    }
}
