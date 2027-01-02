use super::*;

/// `GameMain.cpp::SpcRelive` re-sends this client script after a failure.
pub(super) const SOURCE_PLAYER_DEATH_CLIENT_SCRIPT_ID: &str = crate::session::SOURCE_PLAYER_DEATH_SCRIPT_ID;

pub(super) enum RewardClaim {
    Untracked,
    Duplicate,
    Record(String),
}

pub(super) struct PlayerTaskHost<'a> {
    pub(super) player: &'a mut PlayerState,
    pub(super) mutated: bool,
    pub(super) effects: TaskMutationEffects,
    pub(super) task_context: Option<String>,
    pub(super) catalogue: Option<&'a crate::task_objectives::TaskObjectiveCatalogue>,
    pub(super) items: Option<&'a crate::items::ItemCatalogue>,
    pub(super) crafting: Option<&'a crate::crafting::CraftingCatalogue>,
    pub(super) skills: Option<&'a crate::skills::SkillCatalogue>,
    pub(super) portals: Option<&'a crate::teleport::SourcePortalCatalogue>,
    pub(super) passability: Option<&'a crate::passability::PassabilityMap>,
    pub(super) online_players: Option<&'a crate::world::SourceConnectionSnapshot>,
    pub(super) maps: Option<&'a HashMap<String, crate::world::MapInstance>>,
    pub(super) drops: Option<&'a mut crate::loot::SourceDropCatalogue>,
    pub(super) flowers: Option<&'a crate::flowers::SourceFlowerCatalogue>,
    pub(super) rewards: Option<&'a mut crate::death_scripts::SourceDeathScriptCatalogue>,
    pub(super) source_script_name: Option<String>,
    pub(super) add_reward_log: bool,
    pub(super) item_profile: TaskItemProfile,
    pub(super) travel_profile: TaskTravelProfile,
    pub(super) item_use: Option<TaskItemUseContext>,
    pub(super) item_origin: Option<Box<TaskItemUseContext>>,
    pub(super) world_actions: Vec<TaskWorldAction>,
    pub(super) database_actions: Vec<TaskDatabaseAction>,
    pub(super) deleted_character_counts: Option<&'a HashMap<String, u32>>,
    pub(super) active_character_names: Option<&'a HashSet<String>>,
    pub(super) script_actor_name: String,
    pub(super) script_guild_name: Option<String>,
    /// Server `GetCurrTime` also writes the character task-string store;
    /// the client host writes only its connection-local VM variable list.
    pub(super) persist_current_time: bool,
    pub(super) source_unix_ms: Option<u64>,
    /// Remake always-open treasure caves: `CheckTime` reports "inside".
    pub(super) time_windows_always_open: bool,
    /// Most recent server `GetCurrTime` in this uninterrupted VM run. A
    /// following timed `SetTaskLog` binds this exact source key and instant to
    /// the durable presentation deadline, including same-step retries.
    pub(super) current_time_anchor: Option<(String, i64)>,
    /// Exact actor bound by `TaskDialogueSession`; detached scripts leave it
    /// empty so only globally-authorized panels can open without an NPC.
    pub(super) panel_npc_id: String,
    /// A `ClassUpgrade` succeeded in this VM run, so the ascension script's
    /// following `ResetFightPoint` re-applies the free rank-1 stage grant.
    pub(super) ascended: bool,
    /// Server `SendRunScript` requests raised by a host command (for
    /// example a failed `SpcRelive`); the dialogue runs them after the
    /// current script ends, like a source `RunScript` handoff.
    pub(super) deferred_client_scripts: Vec<String>,
}

impl<'a> PlayerTaskHost<'a> {
    pub(super) fn source_now(&self) -> chrono::DateTime<chrono::Local> {
        self.source_unix_ms
            .map(crate::inventory::source_local_datetime_at)
            .unwrap_or_else(chrono::Local::now)
    }

    #[cfg(test)]
    pub(super) fn new(player: &'a mut PlayerState) -> Self {
        Self::with_context(player, None, None)
    }

    #[cfg(test)]
    pub(super) fn with_skills(player: &'a mut PlayerState, skills: &'a crate::skills::SkillCatalogue) -> Self {
        Self::with_runtime(
            player,
            None,
            None,
            None,
            Some(skills),
            None,
            None,
            None,
            false,
            TaskItemProfile::default(),
            TaskTravelProfile::default(),
            None,
        )
    }

    #[cfg(test)]
    pub(super) fn with_context(
        player: &'a mut PlayerState,
        task_context: Option<String>,
        catalogue: Option<&'a crate::task_objectives::TaskObjectiveCatalogue>,
    ) -> Self {
        Self::with_runtime(
            player,
            task_context,
            catalogue,
            None,
            None,
            None,
            None,
            None,
            false,
            TaskItemProfile::default(),
            TaskTravelProfile::default(),
            None,
        )
    }

    pub(super) fn with_runtime(
        player: &'a mut PlayerState,
        task_context: Option<String>,
        catalogue: Option<&'a crate::task_objectives::TaskObjectiveCatalogue>,
        items: Option<&'a crate::items::ItemCatalogue>,
        skills: Option<&'a crate::skills::SkillCatalogue>,
        portals: Option<&'a crate::teleport::SourcePortalCatalogue>,
        rewards: Option<&'a mut crate::death_scripts::SourceDeathScriptCatalogue>,
        source_script_name: Option<String>,
        add_reward_log: bool,
        item_profile: TaskItemProfile,
        travel_profile: TaskTravelProfile,
        item_use: Option<TaskItemUseContext>,
    ) -> Self {
        let script_actor_name = player.name.clone();
        Self {
            player,
            mutated: false,
            effects: TaskMutationEffects::default(),
            task_context,
            catalogue,
            items,
            crafting: None,
            skills,
            portals,
            passability: None,
            online_players: None,
            maps: None,
            drops: None,
            flowers: None,
            rewards,
            source_script_name,
            add_reward_log,
            item_profile,
            travel_profile,
            item_use,
            item_origin: None,
            world_actions: Vec::new(),
            database_actions: Vec::new(),
            deleted_character_counts: None,
            active_character_names: None,
            script_actor_name,
            script_guild_name: None,
            persist_current_time: true,
            source_unix_ms: None,
            time_windows_always_open: false,
            current_time_anchor: None,
            panel_npc_id: String::new(),
            ascended: false,
            deferred_client_scripts: Vec::new(),
        }
    }

    pub(super) fn relocate(&mut self, map_id: String, x: u16, y: u16) {
        self.player.map = map_id;
        self.player.x = x;
        self.player.y = y;
        crate::movement::reset_run(self.player);
        crate::session::clear_basic_attack(self.player);
        self.mutated = true;
        self.effects.state_changed = true;
        self.effects.travel_changed = true;
    }

    /// Source `AddSpcItem` (GameMain.cpp:7832-7856) appends a script reward
    /// to `m_PickItem` and never fails: the client merges it into the bag or
    /// leaves it on the cursor when the bag is full. Use the same receive
    /// path so a full bag never rolls back the reward script and the quest
    /// still completes; tell the player where the item went.
    pub(super) fn receive_script_reward_item(
        &mut self,
        items: &crate::items::ItemCatalogue,
        mut item: ItemSlot,
        command: &str,
    ) -> Result<()> {
        item.bound |= item_origin::opened_bought_package(self.item_origin.as_deref());
        let name = item.name.clone();
        let outcome =
            crate::inventory::receive_source_item(&mut self.player.inventory, items, item)
                .map_err(|error| anyhow!("{command} rejected: {error}"))?;
        if matches!(
            outcome,
            crate::inventory::SourceReceiveOutcome::Cursor { .. }
        ) {
            self.effects.system_messages.push(xlqy3_shared::tr!(
                "背包已满，{}已放在鼠标上，请整理背包",
                name
            ));
        }
        Ok(())
    }

    pub(super) fn apply_selected_client_revive_command(&mut self, method: u8) -> Result<()> {
        if !self.player.dead {
            // Something else was faster, such as an instance that sends its
            // dead out alive: nothing is left to do, and the script goes on.
            return Ok(());
        }
        if method == crate::death::REVIVE_RETURN_CITY {
            let return_map = self.player.return_map.clone();
            let destination = if return_map.is_empty() || return_map.contains("比武场") {
                self.default_return_destination()?
            } else {
                let map_id = self
                    .portals
                    .and_then(|portals| portals.resolve_map_reference(&return_map))
                    .ok_or_else(|| {
                        anyhow!("selected revive command references unknown return map")
                    })?
                    .to_string();
                (map_id, self.player.return_x, self.player.return_y)
            };
            self.relocate(destination.0, destination.1, destination.2);
            let life_max = self.skills.map_or(self.player.life_max, |skills| {
                crate::effects::effective_player_stats(self.player, skills).life_max
            });
            crate::death::revive_returning_to_city(self.player, life_max);
            self.effects.state_changed = true;
            return Ok(());
        }

        let pk_mode = self.source_map_pk_mode(&self.player.map)?;
        let skills = self.skills.ok_or_else(|| {
            anyhow!("selected revive command requires the source skill catalogue")
        })?;
        let life_max = crate::effects::effective_player_stats(self.player, skills).life_max;
        match crate::death::revive_on_site_with_life_max(
            self.player,
            method,
            pk_mode,
            false,
            life_max,
        ) {
            Ok(success) => {
                self.mutated = true;
                self.effects.state_changed = true;
                self.effects.gold_changed = success.gold_spent > 0;
                Ok(())
            }
            // GameMain.cpp:20535-20573 `SpcRelive` re-sends
            // `\Talk\主角\主角死亡.txt` after each failure, so the dead player
            // gets the revive menu back when this script ends.
            Err(crate::death::ReviveFailure::NotEnoughGold) => {
                self.effects
                    .system_messages
                    .push(xlqy3_shared::tr!("金钱不足").into());
                self.deferred_client_scripts
                    .push(SOURCE_PLAYER_DEATH_CLIENT_SCRIPT_ID.to_string());
                Ok(())
            }
            Err(crate::death::ReviveFailure::ArenaLimit) => {
                self.deferred_client_scripts
                    .push(SOURCE_PLAYER_DEATH_CLIENT_SCRIPT_ID.to_string());
                self.effects
                    .system_messages
                    .push(xlqy3_shared::tr!("比武时最多原地复活3次").into());
                Ok(())
            }
            Err(error) => bail!("selected revive command failed: {error:?}"),
        }
    }

    pub(super) fn stage_actor_effect(&mut self, skill_id: String) -> Result<()> {
        let skills = self
            .skills
            .ok_or_else(|| anyhow!("actor effect requires the source skill catalogue"))?;
        let Some(template) = skills.get_by_id(&skill_id) else {
            // The selected client keeps a short-lived invisible node when the
            // TXT is absent. It has no frame or sound to publish.
            return Ok(());
        };
        if !matches!(template.move_code, 0 | 1) {
            // KmEffect supports only EFFECT_ONCE/EFFECT_TIME. In particular
            // `效果/天气/001` is deleted on activation.
            return Ok(());
        }
        let presentation = TaskActorEffectPresentation {
            cast_id: rand::random::<u64>().to_string(),
            actor_name: self.player.name.clone(),
            skill_id,
            map_id: self.player.map.clone(),
            x: self.player.x,
            y: self.player.y,
            direction: self.player.move_direction,
        };
        self.effects
            .presentations
            .push(TaskPresentationEvent::ActorEffect(presentation.clone()));
        self.world_actions
            .push(TaskWorldAction::ActorEffect(presentation));
        Ok(())
    }

    pub(super) fn stage_visible_task_log_deletion(&mut self, task_id: &str) {
        self.effects
            .presentations
            .push(TaskPresentationEvent::VisibleTaskLogDeletion(
                TaskVisibleTaskLogDeletion {
                    event_id: format!("task-log-delete/{}", rand::random::<u64>()),
                    task_id: task_id.to_string(),
                },
            ));
    }

    pub(super) fn stage_map_presentation(
        &mut self,
        kind: xlqy3_shared::models::MapPresentationKind,
        definition_id: String,
    ) -> Result<()> {
        if self.player.map.trim().is_empty() {
            return Ok(());
        }
        let skills = self
            .skills
            .ok_or_else(|| anyhow!("map presentation requires the source skill catalogue"))?;
        let template = skills.get_by_id(&definition_id).ok_or_else(|| {
            anyhow!("map presentation references unknown source definition '{definition_id}'")
        })?;
        match kind {
            xlqy3_shared::models::MapPresentationKind::SelfAttachedEffect => {
                anyhow::ensure!(
                    definition_id == "效果/结婚/005" && template.move_code == 1,
                    "unsupported selected map KmEffect '{definition_id}'"
                );
            }
            xlqy3_shared::models::MapPresentationKind::WeatherLayer => {
                anyhow::ensure!(
                    matches!(
                        definition_id.as_str(),
                        "效果/天气/001"
                            | "效果/天气/002"
                            | "效果/天气/003"
                            | "效果/天气/004"
                            | "效果/天气/005"
                            | "效果/天气/006"
                            | "效果/天气/007"
                            | "效果/天气/008"
                            | "效果/天气/009"
                            | "效果/天气/010"
                    ) && template.move_code == 2,
                    "unsupported selected weather definition '{definition_id}'"
                );
            }
            xlqy3_shared::models::MapPresentationKind::Unspecified => {
                bail!("unspecified task map presentation")
            }
        }
        self.world_actions
            .push(TaskWorldAction::MapPresentation(TaskMapPresentation {
                event_id: format!("task-map-presentation/{}", rand::random::<u64>()),
                map_id: self.player.map.clone(),
                kind,
                definition_id,
            }));
        Ok(())
    }

    pub(super) fn set_source_body_appearance(&mut self, appearance: u16) {
        // ChangeBody/SetBody clear the source weapon and complete m_Mount
        // appearance word before broadcasting the replacement body.
        self.player.cloth_appearance = appearance;
        self.player.weapon_appearance = 0;
        self.player.mount_id = 0;
        self.player.mount_active = false;
        crate::effects::set_own_speed(self.player, crate::mounts::SOURCE_BASE_SPEED);
        self.mutated = true;
        self.effects.state_changed = true;
        self.effects.appearance_changed = true;
    }

    pub(super) fn revert_source_body(&mut self) -> Result<()> {
        let items = self
            .items
            .ok_or_else(|| anyhow!("RevertBody requires the source item catalogue"))?;

        // The Windows client handles the server's `变身还原` command by
        // clearing its appearance words, rebuilding them from equipment slots
        // 5/7/8, and sending NM_SPC_CHANGE. The Windows server then validates
        // that packet by rebuilding from its own equipped-item list. Do the
        // equivalent trusted rebuild directly.
        let cloth_appearance = self
            .player
            .inventory
            .equip
            .get(5)
            .and_then(Option::as_ref)
            .map(|item| -> Result<u16> {
                anyhow::ensure!(
                    item.kind == 4,
                    "RevertBody clothes slot has the wrong item kind"
                );
                let definition = items
                    .validate_slot(item)
                    .context("RevertBody invalid equipped clothes")?;
                u16::try_from(definition.equip_id)
                    .context("RevertBody clothes appearance outside source word")
            })
            .transpose()?
            .unwrap_or(0);
        let weapon_appearance = self
            .player
            .inventory
            .equip
            .get(7)
            .and_then(Option::as_ref)
            .map(|item| -> Result<u16> {
                anyhow::ensure!(
                    item.kind == 6,
                    "RevertBody weapon slot has the wrong item kind"
                );
                let definition = items
                    .validate_slot(item)
                    .context("RevertBody invalid equipped weapon")?;
                u16::try_from(definition.equip_id)
                    .context("RevertBody weapon appearance outside source word")
            })
            .transpose()?
            .unwrap_or(0);
        let mount_id = self
            .player
            .inventory
            .equip
            .get(8)
            .and_then(Option::as_ref)
            .map(|item| -> Result<u8> {
                anyhow::ensure!(
                    item.kind == 7,
                    "RevertBody mount slot has the wrong item kind"
                );
                let definition = items
                    .validate_slot(item)
                    .context("RevertBody invalid equipped mount")?;
                u8::try_from(definition.equip_id)
                    .context("RevertBody mount appearance outside source byte")
            })
            .transpose()?
            .unwrap_or(0);

        self.player.cloth_appearance = cloth_appearance;
        self.player.weapon_appearance = weapon_appearance;
        self.player.mount_id = mount_id;
        // ChangeBody cleared the client's high riding bit. ChangeEquip restores
        // the equipped low byte but does not remount the player.
        self.player.mount_active = false;
        crate::effects::set_own_speed(self.player, crate::mounts::SOURCE_BASE_SPEED);
        self.mutated = true;
        self.effects.state_changed = true;
        self.effects.appearance_changed = true;
        Ok(())
    }

    pub(super) fn plan_reward(&self, amounts: [i32; 4]) -> RewardClaim {
        if !self.add_reward_log {
            return RewardClaim::Untracked;
        }
        let (Some(task), Some(rewards)) =
            (self.source_script_name.as_deref(), self.rewards.as_deref())
        else {
            return RewardClaim::Untracked;
        };
        let key = crate::death_scripts::SourceDeathScriptCatalogue::task_reward_key(
            &self.player.name,
            task,
            amounts,
        );
        if rewards.has_task_reward(&key) {
            RewardClaim::Duplicate
        } else {
            RewardClaim::Record(key)
        }
    }

    // One synchronous VM instruction under the exclusive catalogue borrow.
    // A later script failure restores the whole activation in next().
    pub(super) fn apply_reward(
        &mut self,
        amounts: Option<[i32; 4]>,
        grant: impl FnOnce(&mut Self) -> Result<()>,
    ) -> Result<()> {
        let claim = amounts.map_or(RewardClaim::Untracked, |values| self.plan_reward(values));
        if matches!(claim, RewardClaim::Duplicate) {
            self.effects
                .system_messages
                .push(xlqy3_shared::tr!("不能重复领取任务奖励").into());
            return Ok(());
        }
        grant(self)?;
        if let RewardClaim::Record(key) = claim {
            let rewards = self.rewards.as_deref_mut().context("missing task reward log")?;
            anyhow::ensure!(rewards.record_task_reward_key(key), "duplicate task reward commit");
        }
        Ok(())
    }

    pub(super) fn default_return_destination(&mut self) -> Result<(String, u16, u16)> {
        const SOURCE_BORN_PLACES: [(u16, u16); 4] = [
            (18_184, 5_944),
            (10_015, 11_534),
            (17_218, 11_741),
            (8_142, 7_777),
        ];
        let map_id = self
            .portals
            .and_then(|portals| portals.resolve_map_reference("杭州城"))
            .ok_or_else(|| anyhow!("source default return map is unavailable"))?
            .to_string();
        let (x, y) = SOURCE_BORN_PLACES[rand::thread_rng().gen_range(0..SOURCE_BORN_PLACES.len())];
        self.player.return_map = map_id.clone();
        self.player.return_x = x;
        self.player.return_y = y;
        Ok((map_id, x, y))
    }

    pub(super) fn action_map_matches(&self, action_map: &str, map_id: &str) -> bool {
        action_map == map_id
            || self
                .portals
                .and_then(|portals| portals.resolve_source_map_name(action_map))
                == Some(map_id)
    }

    /// Read the live map mode plus this VM advance's private SetMapPk overlay.
    /// Windows mutates the map immediately, while the web server publishes the
    /// shared change only after the owning command commits. Later host calls
    /// in the same script must nevertheless observe the staged value.
    pub(super) fn source_map_pk_mode(&self, map_id: &str) -> Result<u8> {
        if let Some(pk_mode) = self
            .world_actions
            .iter()
            .rev()
            .find_map(|action| match action {
                TaskWorldAction::SetMapPk {
                    map_id: action_map,
                    pk_mode,
                } if action_map == map_id => Some(*pk_mode),
                _ => None,
            })
        {
            return Ok(pk_mode);
        }
        self.maps
            .and_then(|maps| maps.get(map_id))
            .map(|map| map.pk_mode)
            .ok_or_else(|| anyhow!("map PK query requires a loaded authoritative map"))
    }

    /// Reproduce the selected server's unusual `RandomTransmit` traversal.
    /// `Num-- < 10` is evaluated only for connected characters, so a draw
    /// above nine skips exactly `draw - 9` entries and then the first eligible
    /// opposite-sex, unpartnered player wins. It is intentionally not a
    /// uniform draw over eligible players.
    pub(super) fn source_random_transmit_destination(&self, draw: i32) -> Result<Option<(String, u16, u16)>> {
        let online = self.online_players.ok_or_else(|| {
            anyhow!("RandomTransmit requires the authoritative online-player snapshot")
        })?;
        anyhow::ensure!(
            draw >= 1 && usize::try_from(draw).is_ok_and(|draw| draw <= online.connection_count),
            "RandomTransmit draw is outside the source connection count"
        );
        let mut remaining = draw;
        for target in &online.players {
            let inspect = remaining < 10;
            remaining -= 1;
            if !inspect
                || target.gender == self.player.gender
                || !target.partner.is_empty()
                || !self.maps.is_some_and(|maps| maps.contains_key(&target.map))
                || self.source_map_pk_mode(&target.map)? >= 2
            {
                continue;
            }
            return Ok(Some((target.map.clone(), target.x, target.y)));
        }
        Ok(None)
    }

    /// Reproduce `RandomRecall`'s connection-count draw and post-decrement
    /// traversal. Unlike `RandomTransmit`, the eligible character is moved to
    /// the actor, so this returns only the target session identity.
    pub(super) fn source_random_recall_target(&self, draw: i32) -> Result<Option<String>> {
        let online = self.online_players.ok_or_else(|| {
            anyhow!("RandomRecall requires the authoritative online-player snapshot")
        })?;
        anyhow::ensure!(
            draw >= 1 && usize::try_from(draw).is_ok_and(|draw| draw <= online.connection_count),
            "RandomRecall draw is outside the source connection count"
        );
        let mut remaining = draw;
        for target in &online.players {
            let inspect = remaining < 10;
            remaining -= 1;
            if !inspect
                || target.gender == self.player.gender
                || !target.partner.is_empty()
                || !self.maps.is_some_and(|maps| maps.contains_key(&target.map))
                || self.source_map_pk_mode(&target.map)? >= 2
            {
                continue;
            }
            return Ok(Some(target.name.clone()));
        }
        Ok(None)
    }

    /// Query the authoritative source NPC list plus this VM advance's staged
    /// spawn/delete intents. Windows applies those calls immediately; the web
    /// server delays public world mutation until the owning character save, so
    /// the private overlay preserves script-order observations without leaking
    /// uncommitted entities.
    pub(super) fn source_npc_present(&self, map_id: &str, npc_name: &str, near_player: bool) -> Result<bool> {
        let maps = self
            .maps
            .ok_or_else(|| anyhow!("NPC query requires the authoritative world maps"))?;
        let mut present = maps.get(map_id).is_some_and(|map| {
            map.npcs.iter().any(|npc| {
                npc.template.name == npc_name
                    && (!near_player
                        || (npc.state != xlqy3_shared::models::EntityState::Dead
                            && npc.x.abs_diff(self.player.x) < 256
                            && npc.y.abs_diff(self.player.y) < 128))
            })
        });

        for action in &self.world_actions {
            match action {
                TaskWorldAction::DeleteNpcs {
                    map_id: action_map,
                    npc_name: action_name,
                } if self.action_map_matches(action_map, map_id) && action_name == npc_name => {
                    present = false;
                }
                TaskWorldAction::Spawn(intent)
                    if intent.count > 0 && intent.npc_name == npc_name =>
                {
                    use crate::death_scripts::SourceSpawnLocation;
                    match &intent.location {
                        SourceSpawnLocation::AroundPlayer {
                            map_id: action_map,
                            x,
                            y,
                        }
                        | SourceSpawnLocation::FixedMap {
                            map_id: action_map,
                            x,
                            y,
                        } if self.action_map_matches(action_map, map_id)
                            && (!near_player
                                || (x.abs_diff(self.player.x) < 256
                                    && y.abs_diff(self.player.y) < 128)) =>
                        {
                            present = true;
                        }
                        SourceSpawnLocation::RandomMap { map_id: action_map }
                            if self.action_map_matches(action_map, map_id) && !near_player =>
                        {
                            present = true;
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        Ok(present)
    }

    pub(super) fn mark_comb_item_mutated(&mut self) {
        self.mutated = true;
        self.effects.inventory_changed = true;
    }
}

