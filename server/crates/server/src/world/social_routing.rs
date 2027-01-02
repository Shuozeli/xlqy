use super::*;

/// The source client paints its own accepted line while the server sends only
/// to other links. The web client waits for an authoritative echo, so the
/// caller writes that one echo directly and uses these names only for the
/// other connected recipients.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SourceChatRoute {
    Recipients(Vec<String>),
    Unavailable(&'static str),
}

pub(super) fn rekey_name_entry<T>(entries: &mut HashMap<String, T>, old_name: &str, new_name: &str) {
    if let Some(value) = entries.remove(old_name) {
        debug_assert!(
            !entries.contains_key(new_name),
            "committed rename target unexpectedly exists in a name-keyed registry"
        );
        entries.insert(new_name.to_string(), value);
    }
}

impl World {
    /// Record known login IPs for an account in memory (loaded off the game thread).
    pub(crate) fn record_account_login_ips(
        &mut self,
        account: &str,
        ips: impl IntoIterator<Item = String>,
    ) {
        if account.is_empty() {
            return;
        }
        let entry = self
            .account_login_ips
            .entry(account.to_owned())
            .or_default();
        for ip in ips {
            if !ip.trim().is_empty() {
                entry.insert(ip);
            }
        }
    }

    /// Evict an account's cached login-IP set once none of its characters are
    /// linked or parked in memory. The next login reloads it from storage.
    pub(crate) fn evict_account_login_ips_if_offline(&mut self, account: &str) {
        if account.is_empty() {
            return;
        }
        let still_present = self
            .owners
            .linked
            .values()
            .any(|o| o.account == account)
            || self
                .owners
                .parked
                .values()
                .any(|p| p.account == account);
        if !still_present {
            self.account_login_ips.remove(account);
        }
    }

    /// True if two accounts share at least one recorded login IP (3.0.8 anti-alt rule).
    pub(crate) fn accounts_share_login_ip(&self, account_a: &str, account_b: &str) -> bool {
        if account_a.is_empty() || account_b.is_empty() {
            return false;
        }
        if account_a == account_b {
            return true;
        }
        let Some(ips_a) = self.account_login_ips.get(account_a) else {
            return false;
        };
        let Some(ips_b) = self.account_login_ips.get(account_b) else {
            return false;
        };
        ips_a.iter().any(|ip| ips_b.contains(ip))
    }

    /// True if two online characters belong to accounts that share a recorded login IP.
    pub(crate) fn players_share_login_ip(&self, name_a: &str, name_b: &str) -> bool {
        if name_a == name_b {
            return false;
        }
        let (Some(acct_a), Some(acct_b)) = (
            self.process_player_account(name_a),
            self.process_player_account(name_b),
        ) else {
            return false;
        };
        self.accounts_share_login_ip(acct_a, acct_b)
    }

    /// Record that hostile player `aggressor` struck white player `victim` at `now_ms`.
    pub(crate) fn record_feud_attack(&mut self, aggressor: &str, victim: &str, now_ms: u64) {
        self.feud_attacks
            .insert((aggressor.to_owned(), victim.to_owned()), now_ms);
        if self.feud_attacks.len() > 4096 {
            let cutoff = now_ms.saturating_sub(crate::social::SELF_DEFENSE_WINDOW_SECS * 1_000);
            self.feud_attacks.retain(|_, ts| *ts >= cutoff);
        }
    }

    /// True if `victim` struck `killer` within the 60s self-defense window.
    pub(crate) fn is_self_defense_kill(&self, killer: &str, victim: &str, now_ms: u64) -> bool {
        let Some(&attacked_at) = self
            .feud_attacks
            .get(&(victim.to_owned(), killer.to_owned()))
        else {
            return false;
        };
        now_ms.saturating_sub(attacked_at) <= crate::social::SELF_DEFENSE_WINDOW_SECS * 1_000
    }

    /// Advance the XLQY 3.0 live tick (90-min 华中「灵气潮汐」 & World Boss
    /// spawn scheduler) using the world's authoritative simulation clock.
    pub fn tick_v3_world(&mut self) -> Vec<String> {
        let now_ms = self.simulation_clock.unix_time_ms();
        let mut rng = rand::thread_rng();
        let (broadcasts, boss_maps) = {
            let v3 = &mut self.v3;
            let broadcasts = v3.tick(now_ms, &mut rng);
            let boss_maps: Vec<String> = v3
                .bosses
                .values()
                .filter(|b| b.alive)
                .map(|b| b.map_name.clone())
                .collect();
            (broadcasts, boss_maps)
        };
        for line in &broadcasts {
            tracing::info!(broadcast = %line, "XLQY 3.0 world broadcast");
        }
        for map_id in boss_maps {
            self.sync_v3_world_bosses_on_map(&map_id);
        }
        broadcasts
    }

    /// Record committed reward grants: durable through the snapshot sink,
    /// and kept in the bounded in-process tail.
    pub(crate) fn record_reward_grants(
        &mut self,
        account: &str,
        character: &str,
        grants: Vec<xlqy3_shared::welfare::RewardGrant>,
    ) {
        const RECENT: usize = 512;
        let at = self.simulation_clock.unix_time_ms();
        let mut entries = Vec::with_capacity(grants.len());
        for grant in grants {
            let entry = crate::rewards::ledger::RewardLedgerEntry::from_grant(
                account, character, at, grant,
            );
            if let Err(error) = entry.validate() {
                tracing::warn!(%error, character, "dropping invalid reward ledger row");
                continue;
            }
            if self.reward_ledger_recent.len() >= RECENT {
                self.reward_ledger_recent.pop_front();
            }
            self.reward_ledger_recent.push_back(entry.clone());
            entries.push(entry);
        }
        if let Some(sink) = &self.snapshot_sink {
            sink.append_reward_ledger(entries);
        }
    }

    pub(crate) fn set_recovered_guild_registry(&mut self, loaded: crate::db::LoadedGuildRegistry) {
        self.guilds = loaded.registry;
        self.guild_revision = loaded.revision.max(0);
    }

    pub(crate) fn snapshot_guilds_nonblocking(&mut self) {
        let revision_hint = self.guild_revision.max(0);
        self.guild_revision = revision_hint.saturating_add(1);
        if let Some(sink) = &self.snapshot_sink {
            sink.snapshot_guild_registry(revision_hint, &self.guilds);
        }
    }

    pub(crate) fn guild_revision(&self) -> u64 {
        self.guild_revision.max(0) as u64
    }

    pub(crate) fn guild_info_message(&self, guild_name: &str) -> Option<S2cMsg> {
        let guild = self.guilds.guilds.get(guild_name)?;
        Some(S2cMsg::GuildInfo {
            revision: self.guild_revision.max(0) as u64,
            scope: xlqy3_shared::models::GuildViewScope::Own,
            name: guild.name.clone(),
            master: guild.master.clone(),
            level: guild.level,
            exp: guild.exp,
            fame: guild.fame,
            money: guild.money,
            members: guild.member_views(),
            notices: guild.notice_views(),
        })
    }

    pub(crate) fn publish_guild_info(&self, guild_name: &str) {
        self.publish_guild_info_except(guild_name, "");
    }

    pub(crate) fn publish_guild_info_except(&self, guild_name: &str, exclude: &str) {
        let Some(message) = self.guild_info_message(guild_name) else {
            return;
        };
        let Some(guild) = self.guilds.guilds.get(guild_name) else {
            return;
        };
        for member_name in &guild.member_order {
            if member_name == exclude {
                continue;
            }
            self.mailboxes.messages.post(member_name, message.clone());
        }
    }

    pub(crate) fn set_guild_member_presence(&mut self, player: &PlayerState, online: bool) {
        let guild_name = player.guild_name.clone();
        let member_exists = self
            .guilds
            .guilds
            .get(&guild_name)
            .is_some_and(|guild| guild.members.contains_key(&player.name));
        if !member_exists {
            return;
        }
        let client = if online {
            player.online_client.presented()
        } else {
            xlqy3_shared::models::ClientKind::Unspecified
        };
        let changed = self.guilds.set_member_presence(
            &player.guild_name,
            &player.name,
            player.level,
            online,
            client,
        );
        if changed.is_some() {
            self.snapshot_guilds_nonblocking();
        }
        if online || changed.is_some() {
            self.publish_guild_info(&guild_name);
        }
    }

    /// Capture live counters, not the source form's minute-old presentation
    /// cache. Run IDs, pending actions, clocks, and EXP baselines stay runtime.
    pub(crate) fn player_with_assistant_statistics(&self, player: &PlayerState) -> PlayerState {
        let mut persisted = player.clone();
        if let Some(runtime) = self.assistant_runtimes.get(&player.name) {
            persisted.assistant_profile.statistics.counters = runtime.export_statistics();
        }
        persisted
    }

    /// Resolve the exact single-process selected-Windows chat topology.
    ///
    /// The `messages` mailbox lane is the accepted-link population. Managed
    /// parked characters intentionally remain in `online`, maps,
    /// parties, and guilds, but have no attached client and are therefore not
    /// recipients. Near chat uses the source `BroadCastMap` strict rectangle.
    pub(crate) fn source_chat_route(
        &self,
        actor: &PlayerState,
        channel: u8,
        private_target: &str,
    ) -> SourceChatRoute {
        use xlqy3_shared::chat_channel::{GUILD, MAP, NEAR, PRIVATE, TEAM, WORLD};

        if channel == WORLD && actor.level < 20 {
            return SourceChatRoute::Unavailable(xlqy3_shared::tr!("20级以下不能使用公聊频道"));
        }
        if channel == MAP && actor.level < 10 {
            return SourceChatRoute::Unavailable(xlqy3_shared::tr!("10级以下不能使用区域频道"));
        }

        let connected = |name: &str| self.mailboxes.messages.is_open(name);
        let mut recipients = match channel {
            WORLD => self
                .mailboxes
                .messages
                .names()
                .filter(|name| name.as_str() != actor.name)
                .collect::<Vec<_>>(),
            MAP => self
                .mailboxes
                .messages
                .names()
                .filter(|name| name.as_str() != actor.name)
                .filter(|name| {
                    self.online
                        .get(name.as_str())
                        .is_some_and(|player| player.map == actor.map)
                })
                .collect::<Vec<_>>(),
            NEAR => self
                .mailboxes
                .messages
                .names()
                .filter(|name| name.as_str() != actor.name)
                .filter(|name| {
                    self.online.get(name.as_str()).is_some_and(|player| {
                        player.map == actor.map
                            && player.x.abs_diff(actor.x) < SOURCE_PLAYER_BROADCAST_WIDTH
                            && player.y.abs_diff(actor.y) < SOURCE_PLAYER_BROADCAST_HEIGHT
                    })
                })
                .collect::<Vec<_>>(),
            TEAM => {
                let Some(party) = self.parties.find_by_member(&actor.name) else {
                    return SourceChatRoute::Unavailable(xlqy3_shared::tr!("您还没有组队"));
                };
                party
                    .members()
                    .iter()
                    .map(|member| member.id.clone())
                    .filter(|name| name != &actor.name && connected(name))
                    .collect::<Vec<_>>()
            }
            GUILD => {
                let Some(guild) = self.guilds.find_by_member(&actor.name) else {
                    return SourceChatRoute::Unavailable(xlqy3_shared::tr!("您还没有帮派"));
                };
                guild
                    .member_order
                    .iter()
                    .filter(|name| name.as_str() != actor.name && connected(name))
                    .cloned()
                    .collect::<Vec<_>>()
            }
            PRIVATE => {
                if private_target.is_empty() {
                    return SourceChatRoute::Unavailable(xlqy3_shared::tr!("没有私聊对象"));
                }
                if private_target == actor.name {
                    Vec::new()
                } else if self.owners.parked.contains_key(private_target) {
                    return SourceChatRoute::Unavailable(xlqy3_shared::tr!("私聊对象不在线"));
                } else if connected(private_target) {
                    vec![private_target.to_string()]
                } else {
                    return SourceChatRoute::Unavailable(xlqy3_shared::tr!("私聊对象不在线"));
                }
            }
            _ => return SourceChatRoute::Unavailable(xlqy3_shared::tr!("聊天频道无效")),
        };
        recipients.retain(|name| {
            !self.online.get(name).is_some_and(|recipient| {
                recipient
                    .blocked
                    .iter()
                    .any(|blocked| blocked == &actor.name)
            })
        });
        recipients.sort();
        recipients.dedup();
        SourceChatRoute::Recipients(recipients)
    }

    /// Publish one already-committed character identity migration through all
    /// process-local name keys and source name references. This method is
    /// intentionally infallible: uniqueness and owner revisions were checked
    /// before the durable commit, so publication must never leave a half-rekey.
    pub(crate) fn publish_player_identity_rename(
        &mut self,
        old_name: &str,
        new_name: &str,
        player: &PlayerState,
    ) {
        debug_assert_eq!(player.name, new_name);
        let old_entity_id = player_entity_id(old_name);
        let new_player_view = player_view(player, &self.data);

        for associated in self.source_connection_players.values_mut() {
            if associated == old_name {
                *associated = new_name.to_string();
            }
        }
        for entry in &mut self.npc_detection_order {
            if entry == old_name {
                *entry = new_name.to_string();
            }
        }
        rekey_name_entry(&mut self.npc_detection_ticks, old_name, new_name);

        self.source_player_maps.remove(old_name);
        for order in self.source_map_player_order.values_mut() {
            order.retain(|name| name != old_name && name != new_name);
        }
        self.source_map_player_order
            .entry(player.map.clone())
            .or_default()
            .push(new_name.to_string());
        self.source_player_maps
            .insert(new_name.to_string(), player.map.clone());

        self.mailboxes.rekey(old_name, new_name);
        self.assistant_runtimes.rekey(old_name, new_name);
        rekey_name_entry(&mut self.assistant_navigations, old_name, new_name);
        rekey_name_entry(&mut self.assistant_exchanges, old_name, new_name);
        rekey_name_entry(&mut self.pending_marriage_proposals, old_name, new_name);
        for proposer in self.pending_marriage_proposals.values_mut() {
            if proposer == old_name {
                *proposer = new_name.to_string();
            }
        }
        self.rename_in_open_requests(old_name, new_name);
        self.owners.rekey(old_name, new_name);
        self.task_dialogues.rekey(old_name, new_name);
        rekey_name_entry(&mut self.client_script_variables, old_name, new_name);
        rekey_name_entry(&mut self.storage_revisions, old_name, new_name);
        rekey_name_entry(&mut self.session_views, old_name, new_name);

        self.forget_pvp_hurts_of(old_name);
        for pending in &mut self.pending_npc_hits {
            if pending.hit.target_player == old_name {
                pending.hit.target_player = new_name.to_string();
            }
            if pending.hit.target_entity_id == old_entity_id {
                pending.hit.target_entity_id = new_player_view.id.clone();
            }
        }
        if let Some(map_id) = self.owned_pet_maps.remove(old_name) {
            self.owned_pet_maps.insert(new_name.to_string(), map_id);
        }
        if let Some(map_id) = self.owned_summon_maps.remove(old_name) {
            self.owned_summon_maps.insert(new_name.to_string(), map_id);
        }
        for map in self.maps.values_mut() {
            map.npc_index.rename_owner(old_name, new_name);
            for npc in &mut map.npcs {
                if npc.owner_name == old_name {
                    npc.owner_name = new_name.to_string();
                }
                if npc.target_player == old_name {
                    npc.target_player = new_name.to_string();
                }
                for contribution in &mut npc.contributions {
                    if contribution.player_name == old_name {
                        contribution.player_name = new_name.to_string();
                    }
                }
            }
            for item in &mut map.floor_items {
                if item.owner == old_name {
                    item.owner = new_name.to_string();
                }
            }
        }

        let renamed_guild = self
            .guilds
            .find_by_member(old_name)
            .map(|guild| guild.name.clone());
        self.guilds.rename_member(old_name, new_name);
        let party_update = self.parties.rename_member(old_name, new_name);

        self.online.remove(old_name);
        self.online.insert(new_name.to_string(), player.clone());
        self.v3.rekey_player(old_name, new_name);
        self.publish_friend_status(old_name);
        self.publish_friend_status(new_name);

        if let Some(map) = self.maps.get(&player.map) {
            map.broadcast(S2cMsg::NpcDespawned { id: old_entity_id });
            map.broadcast(S2cMsg::NpcSpawned {
                npc: new_player_view,
            });
        }
        if let Some((message, members)) = party_update {
            for member in members {
                self.mailboxes.messages.post(&member, message.clone());
            }
        }
        if let Some(guild_name) = renamed_guild {
            self.snapshot_guilds_nonblocking();
            self.publish_guild_info(&guild_name);
        }
    }

    /// Remove proposals involving a character that has fully disconnected.
    /// Parked characters are not passed here and retain proposals.
    pub(crate) fn clear_marriage_proposals_for(&mut self, name: &str) {
        self.pending_marriage_proposals
            .retain(|target, proposer| target != name && proposer != name);
    }

    /// Publish a complete friend snapshot to every connected character that
    /// lists `changed_name`. Call after admission, map transition, or full
    /// disconnect so status does not depend on manual list editing.
    pub(crate) fn publish_friend_status(&self, changed_name: &str) -> usize {
        let mut sent = 0;
        // Presence is a private typed session projection. Every production
        // transport drains the `messages` mailbox lane; the older dedicated
        // friend-list receiver was never consumed by WebSocket, which made
        // disconnect updates silently disappear for the Rust/WASM client.
        for (player_name, sender) in self.mailboxes.messages.addresses() {
            let Some(player) = self.online.get(&player_name) else {
                continue;
            };
            if !player.friends.iter().any(|friend| friend == changed_name) {
                continue;
            }
            let friends = player
                .friends
                .iter()
                .map(|name| {
                    let target = self
                        .mailboxes
                        .messages
                        .is_open(name)
                        .then(|| self.online.get(name))
                        .flatten();
                    xlqy3_shared::models::FriendEntry {
                        name: name.clone(),
                        online: target.is_some(),
                        map: target.map_or_else(String::new, |target| target.map.clone()),
                        online_client: target
                            .map(|target| target.online_client.presented())
                            .unwrap_or_default(),
                        favor: player
                            .task_state
                            .source_values
                            .get("好友列表")
                            .and_then(|values| values.get(name))
                            .copied()
                            .unwrap_or(0),
                        other_favor: player
                            .task_state
                            .source_values
                            .get("好友列表")
                            .and_then(|values| values.get(name))
                            .copied()
                            .unwrap_or(0),
                    }
                })
                .collect();
            if sender
                .send(xlqy3_shared::models::S2cMsg::FriendList { friends })
                .is_ok()
            {
                sent += 1;
            }
        }
        sent
    }
}

/// Private cross-player currency projection. The authoritative transaction
/// updates `World::online` first, then the owning session adopts this absolute
/// snapshot and persists/sends it to its client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoldUpdateSessionEvent {
    pub gold: u64,
    pub store_gold: u64,
    pub item_gold: u64,
    pub reason: String,
}

/// Private friend-list refresh emitted when a listed character's online/map
/// status changes. The browser receives a complete typed snapshot, never a
/// client-authored status delta.
#[derive(Debug, Clone)]
pub struct FriendListSessionEvent {
    pub friends: Vec<xlqy3_shared::models::FriendEntry>,
}

/// Absolute guild identity projection delivered to the character's owning
/// session after an authoritative registry mutation. This prevents the next
/// ordinary player publication from restoring a stale guild_name/place copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuildProjectionSessionEvent {
    pub guild_name: String,
    pub guild_place: String,
    /// `GameMain.cpp:10072` loads 称号 next to 职位, and `SetSpcTitle` broadcasts
    /// it so the actor label can repaint. It travels with the position for the
    /// same reason: both are process-local reads of the guild member row.
    pub guild_title: String,
}

/// Forced exit from a shared timed secret realm (e.g. `灵材秘境`) on expiry.
#[derive(Debug, Clone)]
pub struct TimedRealmExitEvent {
    pub from_map: String,
    pub dest_map: String,
    pub dest_x: u16,
    pub dest_y: u16,
    pub revive: bool,
    pub notice: String,
}

#[derive(Debug)]
pub enum RemoteRecallSessionEvent {
    GuildProjection(GuildProjectionSessionEvent),
    /// Private dungeon transfer or 通天塔 floor result for this character.
    Dungeon(crate::dungeon::DungeonSessionEvent),
    /// Forced exit from a shared timed secret realm when the ticket expires.
    TimedRealmExit(TimedRealmExitEvent),
    /// GM operations (ledger revocation, grant to all online).
    Operations(crate::operations::OperationsSessionEvent),
    /// The killer's half of a player kill: `AddSpcHonor(Mpc, 1)` with its
    /// 通缉 announcement and automatic exile.
    PvpKill(PvpKillCredit),
}
