use super::*;

impl V3RuntimeService {
    /// A character got a new name. The saver renames what is stored.
    pub fn rekey_player(&mut self, old_name: &str, new_name: &str) {
        if old_name.is_empty() || new_name.is_empty() || old_name == new_name {
            return;
        }
        if let Some(mut rec) = self.players.remove(old_name) {
            rec.player_name = new_name.to_string();
            self.players.insert(new_name.to_string(), rec);
        }
        if let Some(val) = self.last_gacha_rewards.remove(old_name) {
            self.last_gacha_rewards.insert(new_name.to_string(), val);
        }
        if let Some(val) = self.gacha_pull_seqs.remove(old_name) {
            self.gacha_pull_seqs.insert(new_name.to_string(), val);
        }
        if let Some(val) = self.last_gacha_batches.remove(old_name) {
            self.last_gacha_batches.insert(new_name.to_string(), val);
        }
        if let Some(wearer) = self.seen.remove(old_name) {
            self.seen.insert(new_name.to_owned(), wearer);
        }
        for rows in self.tower_week_cache.values_mut() {
            for row in rows.iter_mut() {
                if row.player_name == old_name {
                    row.player_name = new_name.to_string();
                }
            }
        }
        for holder in self.current_crowns.values_mut() {
            if holder == old_name {
                *holder = new_name.to_string();
            }
        }
        if let Some(owners) = &mut self.owners {
            if let Some(account) = owners.remove(old_name) {
                owners.insert(new_name.to_owned(), account);
            }
        }
        self.unsaved.rename(old_name, new_name);
    }

    /// Whether `name`'s record is the stored one (or there is none), so it
    /// may be used and saved.
    pub(crate) fn knows(&self, name: &str) -> bool {
        self.owners
            .as_ref()
            .is_none_or(|owners| owners.contains_key(name))
    }

    /// Take the record read from storage, before its character enters the
    /// world.
    pub(crate) fn install_player(
        &mut self,
        account: &str,
        name: &str,
        stored: Option<V3PlayerRecord>,
    ) {
        if self.knows(name) {
            return;
        }
        if let Some(owners) = &mut self.owners {
            owners.insert(name.to_owned(), account.to_owned());
        }
        // Not the stand-in for a record that could not be read.
        self.players.remove(name);
        if let Some(mut stored) = stored {
            stored.update_filter_default();
            self.players.insert(name.to_owned(), stored);
        }
    }

    /// The character was deleted. Whoever has this name next starts anew.
    pub(crate) fn forget_player(&mut self, name: &str) {
        self.players.remove(name);
        self.unsaved.players.remove(name);
        self.last_gacha_rewards.remove(name);
        self.gacha_pull_seqs.remove(name);
        self.last_gacha_batches.remove(name);
        self.seen.remove(name);
        self.current_crowns.retain(|_, holder| holder != name);
        if let Some(owners) = &mut self.owners {
            owners.remove(name);
        }
    }

    /// Evict transient and clean-saved per-character V3 state when a player
    /// goes offline so long-running servers do not grow unboundedly.
    /// Records still queued in `unsaved.players` stay cached until flushed.
    pub(crate) fn evict_offline_player(&mut self, name: &str) {
        self.last_gacha_rewards.remove(name);
        self.gacha_pull_seqs.remove(name);
        self.last_gacha_batches.remove(name);
        if !self.unsaved.players.contains(name) && self.owners.is_some() {
            self.players.remove(name);
            if let Some(owners) = &mut self.owners {
                owners.remove(name);
            }
        }
    }

    /// The record a save may write: never one that stands in for a stored
    /// record nobody has read.
    pub(crate) fn record_to_save(&self, name: &str) -> Option<&V3PlayerRecord> {
        self.players.get(name).filter(|_| self.knows(name))
    }

    /// The 3.0 bag of `name`: an empty one if it has none yet, and `None`
    /// while nobody has read it.
    pub(crate) fn bag_of(&self, name: &str) -> Option<&crate::item_ledger::Bag> {
        let record = self.players.get(name);
        self.knows(name)
            .then(|| record.map_or(&self.empty_bag, |record| &record.bag))
    }

    /// [`Self::record_to_save`] of a character that is not in the world,
    /// with its account.
    pub(crate) fn offline_record_to_save(&self, name: &str) -> Option<(&str, &V3PlayerRecord)> {
        let account = self.owners.as_ref()?.get(name)?;
        Some((account, self.players.get(name)?))
    }

    /// The 3.0 player record, a new one for a new player.
    pub fn ensure_player_record(&mut self, player: &PlayerState) -> &mut V3PlayerRecord {
        self.ensure_record_by_name(&player.name)
    }

    pub(super) fn ensure_record_by_name(&mut self, player_name: &str) -> &mut V3PlayerRecord {
        self.players
            .entry(player_name.to_string())
            .or_insert_with(|| V3PlayerRecord {
                player_name: player_name.to_string(),
                bag: Default::default(),
                filter_rule: xlqy3_shared::v3::equipment::EquipFilterRule::default(),
                filter_news: crate::v3_store::FilterNews::Untold,
                soft_pity: xlqy3_shared::v3::dynamic_rates::SoftPityState::default(),
                gacha_pity: xlqy3_shared::v3::pets_gacha::GachaPityState::default(),
                titles: PlayerTitleState::default(),
                daily_caps: DailyCoreCapTracker::default(),
                wardrobe: Default::default(),
                timed_realms: BTreeMap::new(),
                central_china_kills: crate::v3_store::CentralChinaKillStats::default(),
                equip_codex: crate::v3_store::EquipCollectionCodex::default(),
            })
    }
}
