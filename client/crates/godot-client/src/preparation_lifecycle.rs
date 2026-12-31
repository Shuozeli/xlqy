//! The bar of a cast under way.

use std::sync::{LazyLock, Mutex};

#[derive(Clone, Default)]
pub struct CastPreparation {
    pub active: Option<ActiveCastPreparation>,
}

#[derive(Clone)]
pub struct ActiveCastPreparation {
    pub cast_id: String,
    pub skill_id: String,
    pub skill_name: String,
    pub actor_action: String,
    pub started_at_ms: u64,
    pub duration_ms: u32,
}

impl CastPreparation {
    pub fn tick_expire(&mut self, world: Option<&crate::ui::WorldSnapshot>, now_ms: u64) {
        let dead_or_out = world.is_none_or(|w| w.char.name.is_empty() || w.char.dead);
        if dead_or_out {
            self.active = None;
            return;
        }
        if self
            .active
            .as_ref()
            .is_some_and(|a| now_ms.saturating_sub(a.started_at_ms) >= u64::from(a.duration_ms))
        {
            self.active = None;
        }
    }
}

pub(crate) static PREP_INBOX: LazyLock<Mutex<Option<(String, String, u32)>>> =
    LazyLock::new(|| Mutex::new(None));

pub fn enqueue_resource_or_item_prep(outcome: &xlqy_wire::ActionOutcome, delay_seconds: u32) {
    if outcome.result == 1 && delay_seconds > 0 {
        let label = if outcome.ability.is_empty() {
            "采集".to_owned()
        } else {
            outcome.ability.clone()
        };
        *PREP_INBOX.lock().unwrap() = Some((
            label.clone(),
            label,
            delay_seconds.saturating_mul(1_000).min(15_000),
        ));
    }
}
