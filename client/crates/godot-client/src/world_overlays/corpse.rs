//! How long a corpse stays.

use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CorpsePresentation {
    Opaque,
    Fading(f32),
    Removed,
}

#[derive(Default)]
pub struct CorpseFadeTracker {
    actors: HashMap<String, (i64, Option<u64>)>,
}

impl CorpseFadeTracker {
    pub fn retain(&mut self, mut keep: impl FnMut(&str) -> bool) {
        self.actors.retain(|id, _| keep(id));
    }

    pub fn observe(
        &mut self,
        id: &str,
        state: i64,
        corpse_fades: bool,
        now_ms: u64,
    ) -> CorpsePresentation {
        let entry = self.actors.entry(id.to_owned()).or_insert((state, None));
        if entry.0 != state {
            entry.1 = (state == 8).then_some(now_ms);
            entry.0 = state;
        }
        match entry.1 {
            Some(started) if corpse_fades && state == 8 => {
                let ticks = now_ms.saturating_sub(started) / 40;
                if ticks >= 30 {
                    CorpsePresentation::Removed
                } else {
                    CorpsePresentation::Fading((31 - ticks) as f32 / 32.0)
                }
            }
            _ => CorpsePresentation::Opaque,
        }
    }
}
