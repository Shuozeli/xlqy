use super::*;

impl V3RuntimeService {
    /// Reconcile derived character milestones, prune expired 7-day competitive
    /// titles, recompute capped passive bonuses, and sync them onto `player`.
    pub fn sync_player_titles(
        &mut self,
        player: &mut PlayerState,
        now_ms: u64,
    ) -> Vec<TitleUnlockOutcome> {
        let cfg = v3_config::current();
        self.ensure_player_record(player);
        let name = player.name.clone();
        let mut unlocked = Vec::new();
        let mut dirty = false;

        if let Some(rec) = self.players.get_mut(&name) {
            let mut all_gear = player
                .inventory
                .equip
                .iter()
                .chain(player.inventory.bag.iter())
                .chain(player.inventory.store.iter())
                .flatten()
                .filter(|it| it.kind <= 6);
            let has_divine = all_gear.clone().any(|it| it.item_class >= 4);
            let has_triple_gold = all_gear.any(|it| {
                it.item_class >= 4
                    && it.innate_affixes.iter().filter(|a| a.is_gold).count() >= 3
            });
            let reached_recycle = rec.titles.progress.recycled_equips_total >= 100;
            let reached_enchant = rec.titles.progress.enchants_applied >= 10;
            let reached_stall = rec.titles.progress.stall_sales_total >= 100_000_000;
            // A mythic pet may also be bought; wearing one counts.
            let seen = &rec.titles.progress.mythic_pets_seen;
            let new_mythic = player.inventory.equip[crate::pet_mount::PET_SLOT]
                .as_ref()
                .filter(|pet| cfg.pets_gacha.gacha.mythic_pool.contains(&pet.name))
                .filter(|pet| !seen.contains(&pet.name))
                .map(|pet| pet.name.clone());
            let has_mythic = new_mythic.is_some();
            let reached_six_mythics = seen.len() + usize::from(has_mythic) >= 6;

            let mut try_unlock = |id: &str| {
                if let Ok(out) = unlock_title(&mut rec.titles, &cfg.titles, id, now_ms) {
                    if out.newly_unlocked {
                        dirty = true;
                        unlocked.push(out);
                    }
                }
            };
            if (player.asc_class as u8) >= (AscClass::Third as u8) {
                try_unlock("ascension_3");
            }
            if (player.asc_class as u8) >= (AscClass::Fourth as u8) {
                try_unlock("ascension_4");
            }
            if player.married {
                try_unlock("eternal_bond");
            }
            if player.gold >= 1_000_000_000 {
                try_unlock("wealth_1b");
            }
            if player.death_immunity_expires_at_ms > 0 {
                try_unlock("immortal_pill_taster");
            }
            if has_divine {
                try_unlock("first_divine_drop");
            }
            if has_triple_gold {
                try_unlock("triple_gold_artisan");
            }
            if has_mythic {
                try_unlock("first_mythic_pet");
            }
            if reached_recycle {
                try_unlock("recycle_100");
            }
            if reached_enchant {
                try_unlock("enchant_master_10");
            }
            if reached_stall {
                try_unlock("stall_100m");
            }
            if reached_six_mythics {
                try_unlock("all_six_mythic_pets");
            }
            if let Some(name) = new_mythic {
                rec.titles.progress.mythic_pets_seen.push(name);
                dirty = true;
            }

            if !prune_expired_titles(&mut rec.titles, now_ms).is_empty() {
                dirty = true;
            }
            let summary = compute_effective_titles(&rec.titles, &cfg.titles, now_ms);
            player.active_title = summary.active_overhead_name;
            player.active_title_tier = summary.active_overhead_tier;
            player.title_bonuses = summary.total_bonus;
            if dirty {
                self.unsaved.record(rec);
            }
        }
        unlocked
    }

    /// Unlock a specific config-driven title for `player` (persists & refreshes
    /// `player.active_title` / `player.title_bonuses`).
    pub fn unlock_player_title(
        &mut self,
        player: &mut PlayerState,
        title_id: &str,
        now_ms: u64,
    ) -> Option<TitleUnlockOutcome> {
        let cfg = v3_config::current();
        self.ensure_player_record(player);
        let name = player.name.clone();
        let outcome = {
            let rec = self.players.get_mut(&name)?;
            let out = unlock_title(&mut rec.titles, &cfg.titles, title_id, now_ms).ok()?;
            let summary = compute_effective_titles(&rec.titles, &cfg.titles, now_ms);
            player.active_title = summary.active_overhead_name;
            player.active_title_tier = summary.active_overhead_tier;
            player.title_bonuses = summary.total_bonus;
            if out.newly_unlocked || out.refreshed_timed {
                self.unsaved.record(rec);
            }
            out
        };
        (outcome.newly_unlocked || outcome.refreshed_timed).then_some(outcome)
    }
}
