//! What the page and the HUD show, and whether it changed.

use std::hash::{Hash, Hasher};

use serde_json::{json, Value};
use xlqy_core::v3_ui::{format_money_zh, V3LiveState};

use super::page::Page;
use super::{Seen, V3Pages, ALTAR, FARM, FILTER, WORKSHOP};
use crate::ui::WorldSnapshot;

impl V3Pages {
    /// What decides how the page of `sheet` looks.
    pub(crate) fn hash_state(&self, sheet: &str, world_rev: u64, ui_rev: u64, h: &mut impl Hasher) {
        sheet.hash(h);
        if matches!(sheet, FILTER | WORKSHOP | FARM | ALTAR) {
            (self.revision, world_rev, ui_rev).hash(h);
            crate::runtime::inbox::v3::seq().hash(h);
        }
    }

    /// The page of `sheet`, or null when it is none of these.
    pub(crate) fn project(&self, sheet: &str, world: &WorldSnapshot) -> Value {
        crate::runtime::inbox::v3::with_latest(|live| {
            let seen = Seen { world, live };
            let mut page = match sheet {
                FILTER => self.filter.page(seen),
                WORKSHOP => self.workshop.page(seen, &self.forge),
                FARM => self.farm.page(seen),
                ALTAR => self.altar.page(seen),
                _ => return Value::Null,
            };
            self.put_answer(&mut page, live);
            page.json(sheet)
        })
    }

    fn put_answer(&self, page: &mut Page, live: Option<&V3LiveState>) {
        if let Some(notice) = &self.notice {
            page.line(notice.as_str(), "warn");
        } else if let Some(live) = live.filter(|live| !live.message.is_empty()) {
            page.line(live.message.as_str(), if live.ok { "good" } else { "bad" });
        }
    }

    /// What the HUD shows of 3.0: the combat power, timed-realm countdown, and a window to open.
    pub(crate) fn project_hud(&self) -> Value {
        crate::runtime::inbox::v3::with_latest(|live| {
            let power = live.and_then(|live| live.combat_power.as_ref());
            let timed = live
                .filter(|live| !live.active_timed_realm_map.is_empty())
                .map(|live| {
                    json!({
                        "map": live.active_timed_realm_map,
                        "remainingSecs": live.active_timed_realm_remaining_secs,
                        "seq": live.state_seq,
                    })
                });
            json!({
                "power": power.map(|power| format_money_zh(power.total_cp)),
                "realm": power.map(|power| &power.realm_label),
                "openSheet": self.wanted.0,
                "openCount": self.wanted.1,
                "timedRealm": timed,
            })
        })
    }

    pub(crate) fn hash_hud(&self, h: &mut impl Hasher) {
        crate::runtime::inbox::v3::seq().hash(h);
        self.wanted.hash(h);
    }
}
