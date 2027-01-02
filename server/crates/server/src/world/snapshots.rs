use super::*;

#[derive(Debug, Clone)]
pub(crate) struct SourceConnectedPlayerOwner {
    pub name: String,
    pub account: String,
}

#[derive(Debug, Clone)]
pub(crate) struct SourceMapPlayerOwner {
    pub name: String,
    pub account: String,
    pub connected: bool,
}

/// Immutable view of one authenticated character in source connection order.
///
/// Task hosts must never borrow or mutate another session's live `PlayerState`
/// directly. The selected Windows server nevertheless reads these fields while
/// resolving partner/random-destination teleports and live map-player queries,
/// so each VM advance gets a point-in-time copy made while the World lock is
/// held.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SourceOnlinePlayerSnapshot {
    pub name: String,
    pub gender: xlqy3_shared::models::Gender,
    pub partner: String,
    pub master: String,
    pub prentice: String,
    pub map: String,
    pub x: u16,
    pub y: u16,
    pub level: u8,
    pub dead: bool,
    pub favor: i32,
    pub asc_class: xlqy3_shared::models::AscClass,
    pub fame: i32,
    pub honor: i32,
    pub on_sale: bool,
    pub punished: bool,
    /// Read-only cross-owner fields reached through the selected server's
    /// exact-two `GetTeamMember` helper. Keep this projection immutable so one
    /// task VM never borrows another session's live `PlayerState`.
    pub teammate_query: SourceTeammateQuerySnapshot,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SourceCarryItemSnapshot {
    /// Stable server-owned identity of the exact carry-list node. Teammate
    /// consumes carry this through the immutable VM snapshot so the target
    /// owner can reject a changed first-qualifying stack instead of silently
    /// consuming a different node.
    pub source_instance_id: u64,
    pub name: String,
    pub quantity: u16,
    pub expires_at_day: i32,
    pub bound: bool,
    /// Exact fields inspected or written by selected-server `ItemLog`.
    /// Keeping them beside the node identity lets the target owner reject an
    /// audit-relevant item mutation between the VM snapshot and preparation.
    pub audit: SourceItemAuditSnapshot,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SourceItemAuditSnapshot {
    pub cash_shop: bool,
    pub item_class: i32,
    pub quality: i32,
    pub wu_xing: xlqy3_shared::wu_xing::WuXing,
    pub gem_count: u8,
    pub appearance_flags: u32,
    pub enchant: u8,
}

impl SourceItemAuditSnapshot {
    pub(crate) fn from_item(item: &ItemSlot) -> Self {
        Self {
            cash_shop: item.cash_shop,
            item_class: item.item_class,
            quality: item.quality,
            wu_xing: item.wu_xing,
            gem_count: item.gem_count,
            appearance_flags: item.appearance_flags,
            enchant: item.enchant,
        }
    }

    pub(crate) fn source_loggable(&self) -> bool {
        self.cash_shop || self.item_class >= 3 || self.enchant >= 3
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SourceTeammateQuerySnapshot {
    /// Source `KsSpc::m_Flower`, read by actor-owned `SetTeamFlower`.
    pub flower: String,
    /// Source `m_CarryItem` order, represented by occupied web bag slots.
    pub carry_items: Vec<SourceCarryItemSnapshot>,
    /// Canonical selected-server `任务变量` namespace.
    pub task_variables: std::collections::BTreeMap<String, i32>,
    /// Canonical selected-server `任务记录` namespace.
    pub task_logs: std::collections::BTreeMap<String, i32>,
    /// Canonical selected-server `杀怪记录` namespace.
    pub kill_counts: std::collections::BTreeMap<String, u32>,
    /// Per-name values from the selected-server `好友列表` section.
    pub friend_favors: std::collections::BTreeMap<String, i32>,
    pub couple_consent: Option<xlqy3_shared::models::CoupleConsent>,
    /// The reward of 出师 comes once in the life of an apprentice.
    pub had_apprentice_reward: bool,
}

/// Cached fields available through the selected Windows client's
/// `GpMap->m_MpcList`. This is intentionally session-local rather than a
/// second range query over the authoritative online-player list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SourceClientPlayerSnapshot {
    pub name: String,
    pub gender: u8,
    pub level: u8,
    pub profession: u8,
    pub asc_class: u8,
}

/// Fields installed in the selected Windows client's `m_FriendList` by
/// `SendSpcFriend`. The server assigns both packet values from the same
/// per-character `好友列表` integer, but retain the two client keys explicitly
/// because `GetFriendFavor` and `GetTeamFriendFavor` read different keys.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SourceClientFriendSnapshot {
    pub name: String,
    pub favor: i32,
    pub other_favor: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SourceConnectionSnapshot {
    /// Exact `LinkList->Items->Count`: every accepted game connection,
    /// including sockets that have not selected a character yet.
    pub connection_count: usize,
    /// Only connections whose `KmTcpLink::m_Spc` is non-null, retained in
    /// connection-accept order.
    pub players: Vec<SourceOnlinePlayerSnapshot>,
    /// Stable party identities and source join-order rosters at the same
    /// world-lock boundary as the online-player projection.
    pub parties: Vec<crate::party::SourcePartySnapshot>,
    /// Immutable loaded-guild name/master/member-position projection captured
    /// at the same world-lock boundary as players and parties.
    pub guilds: HashMap<String, crate::guild::SourceGuildSnapshot>,
    /// Present only after the owning connection attaches its retained
    /// client-side nearby-player list.
    pub client_players: Option<Vec<SourceClientPlayerSnapshot>>,
    /// Present only after the owning connection attaches the client friend
    /// list seeded by the selected server's `SendSpcFriend` packet stream.
    pub client_friends: Option<Vec<SourceClientFriendSnapshot>>,
    /// Exact process-wide `TMainForm::m_PlayerList` projection.
    ///
    /// This is deliberately distinct from `players`: selected hosts such as
    /// `GotoPlayer` resolve characters that remain in the process/map while
    /// a parked character's actor owns them, whereas RandomTransmit and
    /// RandomRecall must continue traversing only accepted connections.
    pub player_list: SourcePlayerListSnapshot,
    /// Exact `KsMap::m_SpcList` insertion order for every loaded source map.
    /// Only process-owned characters appear; ownerless debug projections are
    /// not source player nodes.
    pub map_players: HashMap<String, Vec<SourceOnlinePlayerSnapshot>>,
    /// The odds of the 八仙 ring when the script runs.
    pub quest_ring: Arc<crate::quest_ring::QuestRingRules>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SourcePlayerListSnapshot {
    /// Source `m_PlayerList` order, including active authenticated characters
    /// and any parked characters retained by the world.
    pub players: Vec<SourceOnlinePlayerSnapshot>,
}

fn source_online_player_snapshot(player: &PlayerState) -> SourceOnlinePlayerSnapshot {
    SourceOnlinePlayerSnapshot {
        name: player.name.clone(),
        gender: player.gender,
        partner: player.partner.clone(),
        master: player.master.clone(),
        prentice: player.prentice.clone(),
        map: player.map.clone(),
        x: player.x,
        y: player.y,
        level: player.level,
        dead: player.dead,
        favor: player.favor,
        asc_class: player.asc_class,
        fame: player.fame,
        honor: player.honor_v2,
        on_sale: player.on_sale,
        punished: crate::source_flags::active(player, crate::source_flags::PUNISH),
        teammate_query: SourceTeammateQuerySnapshot {
            flower: player.flower.clone(),
            carry_items: player
                .inventory
                .source_ordered_bag_indices()
                .into_iter()
                .filter_map(|index| {
                    player.inventory.bag[index]
                        .as_ref()
                        .map(|item| SourceCarryItemSnapshot {
                            source_instance_id: item.source_instance_id,
                            name: item.name.clone(),
                            quantity: item.quantity,
                            expires_at_day: item.expires_at_day,
                            bound: item.bound,
                            audit: SourceItemAuditSnapshot::from_item(item),
                        })
                })
                .collect(),
            task_variables: player
                .task_vars
                .iter()
                .map(|(name, value)| (name.clone(), *value))
                .collect(),
            task_logs: crate::quest_ring::logs_for_a_teammate(player),
            kill_counts: player.task_state.source_kill_counts.clone(),
            friend_favors: player
                .task_state
                .source_values
                .get("好友列表")
                .cloned()
                .unwrap_or_default(),
            couple_consent: player.couple_consent.clone(),
            had_apprentice_reward: crate::task_ir::had_apprentice_reward(player),
        },
    }
}

impl SourceConnectionSnapshot {
    pub(crate) fn attach_client_visibility(
        &mut self,
        visibility: &SessionVisibility,
        player: &PlayerState,
    ) {
        self.client_players = Some(visibility.source_client_players());
        self.client_friends = Some(
            player
                .task_state
                .source_values
                .get("好友列表")
                .into_iter()
                .flat_map(|values| values.iter())
                .map(|(name, value)| SourceClientFriendSnapshot {
                    name: name.clone(),
                    favor: *value,
                    other_favor: *value,
                })
                .collect(),
        );
    }
}

impl World {
    pub(crate) fn register_npc_detection_player(
        &mut self,
        player_name: &str,
        online_time_secs: i32,
    ) {
        if !self
            .npc_detection_order
            .iter()
            .any(|name| name == player_name)
        {
            self.npc_detection_order.push(player_name.to_string());
        }
        self.npc_detection_ticks
            .entry(player_name.to_string())
            .or_insert(online_time_secs.rem_euclid(10) as u8);
    }

    /// Resolve the owner account of any process-owned character. Connection
    /// algorithms must continue reading `owners.linked` directly; task
    /// hosts that traverse source `m_PlayerList` use this combined projection.
    pub(crate) fn process_player_account(&self, player_name: &str) -> Option<&str> {
        self.owners
            .linked
            .get(player_name)
            .map(|session| session.account.as_str())
            .or_else(|| {
                self.owners
                    .parked
                    .get(player_name)
                    .map(|managed| managed.account.as_str())
            })
    }

    /// Snapshot the source `m_PlayerList` owner population in registration
    /// order. Unlike accepted-link traversal this deliberately includes the
    /// process-local actor of a parked character. Ownerless `online` debug projections
    /// are not members of the source player list.
    /// The characters a session or a parked character's actor owns, in the
    /// source's process player order.
    pub(crate) fn source_process_players(&self) -> Result<Vec<String>> {
        let mut names = Vec::new();
        for name in &self.npc_detection_order {
            if self.process_player_account(name).is_none() {
                continue;
            }
            if !self.online.contains_key(name) {
                bail!("process player '{name}' has no authoritative online projection");
            }
            anyhow::ensure!(
                self.mailboxes.remote_recall.address(name).is_some(),
                "process player '{name}' has no owner channel"
            );
            names.push(name.clone());
        }
        Ok(names)
    }

    fn reconcile_source_map_player_order(&mut self) {
        let current = self
            .npc_detection_order
            .iter()
            .filter_map(|name| {
                self.process_player_account(name)?;
                self.online
                    .get(name)
                    .map(|player| (name.clone(), player.map.clone()))
            })
            .collect::<Vec<_>>();
        let current_names = current
            .iter()
            .map(|(name, _)| name.clone())
            .collect::<HashSet<_>>();

        self.source_player_maps
            .retain(|name, _| current_names.contains(name));
        for order in self.source_map_player_order.values_mut() {
            order.retain(|name| current_names.contains(name));
        }

        for (name, map_id) in current {
            let changed_map = self.source_player_maps.get(&name) != Some(&map_id);
            let already_ordered = self
                .source_map_player_order
                .get(&map_id)
                .is_some_and(|order| order.iter().any(|entry| entry == &name));
            if changed_map || !already_ordered {
                for order in self.source_map_player_order.values_mut() {
                    order.retain(|entry| entry != &name);
                }
                self.source_map_player_order
                    .entry(map_id.clone())
                    .or_default()
                    .push(name.clone());
                self.source_player_maps.insert(name, map_id);
            }
        }
        self.source_map_player_order
            .retain(|_, order| !order.is_empty());
    }

    /// Snapshot one source `KsMap::m_SpcList` owner population in insertion
    /// order. Both connected and linkless offline-managed characters remain
    /// members; ownerless debug projections are excluded.
    pub(crate) fn source_map_player_owners(
        &mut self,
        map_id: &str,
    ) -> Result<Vec<SourceMapPlayerOwner>> {
        self.reconcile_source_map_player_order();
        let names = self
            .source_map_player_order
            .get(map_id)
            .cloned()
            .unwrap_or_default();
        let mut owners = Vec::with_capacity(names.len());
        for name in names {
            let player = self.online.get(&name).ok_or_else(|| {
                anyhow::anyhow!("map player '{name}' has no authoritative online projection")
            })?;
            if player.map != map_id {
                bail!(
                    "map player '{name}' changed from '{}' to '{}'",
                    map_id,
                    player.map
                );
            }
            let account = self
                .process_player_account(&name)
                .ok_or_else(|| anyhow::anyhow!("map player '{name}' has no authoritative owner"))?
                .to_string();
            anyhow::ensure!(
                self.mailboxes.remote_recall.address(&name).is_some(),
                "map player '{name}' has no owner channel"
            );
            owners.push(SourceMapPlayerOwner {
                connected: self.owners.linked.contains_key(&name),
                name,
                account,
            });
        }
        Ok(owners)
    }

    /// Snapshot admitted `KmTcpLink::m_Spc` owners in accepted-link order.
    ///
    /// Unlike `source_process_players`, this is the population traversed
    /// by `TMainForm::GiveItemToAll`: pre-login links have no character,
    /// parked characters have no link, and ownerless debug projections are
    /// not eligible.
    pub(crate) fn source_connected_player_owners(&self) -> Result<Vec<SourceConnectedPlayerOwner>> {
        let names = if self.source_connection_order.is_empty() {
            // Unit-level worlds without transports retain the same
            // authenticated-registration fallback as source_connection_snapshot.
            self.npc_detection_order.clone()
        } else {
            self.source_connection_order
                .iter()
                .filter_map(|id| self.source_connection_players.get(id).cloned())
                .collect()
        };
        let mut owners = Vec::with_capacity(names.len());
        for name in names {
            let Some(session) = self.owners.linked.get(&name) else {
                if self.source_connection_order.is_empty() {
                    continue;
                }
                bail!("connected player '{name}' has no authenticated owner");
            };
            if !self.online.contains_key(&name) {
                bail!("connected player '{name}' has no authoritative online projection");
            }
            anyhow::ensure!(
                self.mailboxes.remote_recall.address(&name).is_some(),
                "connected player '{name}' has no owner channel"
            );
            owners.push(SourceConnectedPlayerOwner {
                name,
                account: session.account.clone(),
            });
        }
        Ok(owners)
    }

    pub(crate) fn unregister_npc_detection_player(&mut self, player_name: &str) {
        self.npc_detection_order.retain(|name| name != player_name);
        self.npc_detection_ticks.remove(player_name);
        self.source_player_maps.remove(player_name);
        for order in self.source_map_player_order.values_mut() {
            order.retain(|name| name != player_name);
        }
        self.source_map_player_order
            .retain(|_, order| !order.is_empty());
    }

    /// Keep test/debug insertions deterministic while production sessions use
    /// registration order, matching the source linked list.
    pub(super) fn reconcile_npc_detection_players(&mut self) {
        self.npc_detection_order
            .retain(|name| self.online.contains_key(name));
        self.npc_detection_ticks
            .retain(|name, _| self.online.contains_key(name));
        let tracked: HashSet<&str> = self
            .npc_detection_order
            .iter()
            .map(String::as_str)
            .collect();
        let mut missing: Vec<String> = self
            .online
            .keys()
            .filter(|name| !tracked.contains(name.as_str()))
            .cloned()
            .collect();
        missing.sort();
        for name in missing {
            let online_time_secs = self.online[&name].online_time_secs;
            self.register_npc_detection_player(&name, online_time_secs);
        }
    }

    pub(crate) fn register_source_connection(&mut self) -> String {
        let id = Uuid::new_v4().to_string();
        self.source_connection_order.push(id.clone());
        id
    }

    pub(crate) fn associate_source_connection(
        &mut self,
        connection_id: &str,
        player_name: &str,
    ) -> bool {
        if !self
            .source_connection_order
            .iter()
            .any(|id| id == connection_id)
        {
            return false;
        }
        self.source_connection_players
            .insert(connection_id.to_string(), player_name.to_string());
        true
    }

    pub(crate) fn unregister_source_connection(&mut self, connection_id: &str) {
        self.source_connection_order
            .retain(|id| id != connection_id);
        self.source_connection_players.remove(connection_id);
    }

    pub(crate) fn disassociate_source_player(&mut self, player_name: &str) {
        self.source_connection_players
            .retain(|_, associated| associated != player_name);
    }

    /// Snapshot `LinkList->Items->Count` plus non-null `m_Spc` values in
    /// accepted-connection order. Unit-level callers that do not own transport
    /// connections fall back to authenticated registration order.
    pub(crate) fn source_connection_snapshot(&mut self) -> SourceConnectionSnapshot {
        self.reconcile_npc_detection_players();
        self.reconcile_source_map_player_order();
        let ordered_names: Vec<&str> = if self.source_connection_order.is_empty() {
            self.npc_detection_order
                .iter()
                .map(String::as_str)
                .collect()
        } else {
            self.source_connection_order
                .iter()
                .filter_map(|id| self.source_connection_players.get(id).map(String::as_str))
                .collect()
        };
        let players = ordered_names
            .into_iter()
            .filter_map(|name| self.online.get(name))
            .map(source_online_player_snapshot)
            .collect();
        let player_list = SourcePlayerListSnapshot {
            players: self
                .npc_detection_order
                .iter()
                .filter_map(|name| self.online.get(name))
                .map(source_online_player_snapshot)
                .collect(),
        };
        let map_players = self
            .source_map_player_order
            .iter()
            .map(|(map_id, order)| {
                (
                    map_id.clone(),
                    order
                        .iter()
                        .filter_map(|name| self.online.get(name))
                        .map(source_online_player_snapshot)
                        .collect(),
                )
            })
            .collect();
        SourceConnectionSnapshot {
            connection_count: if self.source_connection_order.is_empty() {
                self.npc_detection_order.len()
            } else {
                self.source_connection_order.len()
            },
            players,
            parties: self.parties.source_snapshots(),
            guilds: self.guilds.source_snapshots(),
            client_players: None,
            client_friends: None,
            player_list,
            map_players,
            quest_ring: self.quest_ring.clone(),
        }
    }

    pub(super) fn advance_npc_detection_players(&mut self) -> Vec<NpcPlayerSnapshot> {
        self.reconcile_npc_detection_players();
        let mut due = Vec::new();
        for name in self.npc_detection_order.clone() {
            let ticks = self.npc_detection_ticks.entry(name.clone()).or_insert(0);
            *ticks = (*ticks + 1) % 10;
            if *ticks != 0 {
                continue;
            }
            if let Some(player) = self.online.get(&name) {
                let life_max =
                    crate::effects::effective_player_stats(player, &self.data.skills).life_max;
                due.push(NpcPlayerSnapshot {
                    name: player.name.clone(),
                    map: player.map.clone(),
                    x: player.x,
                    y: player.y,
                    direction: player.move_direction,
                    basic_attack_target: source_combat_object(player, None).into(),
                    life: player.life,
                    life_max,
                    dead: player.dead,
                    hidden: player.effects.timers[crate::effects::TIMER_HIDE] > 0
                        || crate::source_flags::active(player, crate::source_flags::HIDE),
                });
            }
        }
        due
    }
}
