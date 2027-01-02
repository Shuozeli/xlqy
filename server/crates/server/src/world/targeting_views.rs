use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityIntent {
    Talk,
    Attack,
    Item,
    Dig,
    Gather,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityTargetError {
    UnknownMap,
    UnknownOrCrossMapEntity,
    WrongKind,
    WrongInteraction,
    InvalidState,
    OutOfRange,
    BlockedPath,
}

impl World {
    /// Resolve and validate a client-issued entity command.
    ///
    /// Runtime IDs are scoped to the actor's current authoritative map. The
    /// lookup deliberately does not search other maps: a cross-map ID and a
    /// forged ID receive the same non-leaking rejection.
    pub fn validate_entity_target(
        &self,
        player_map: &str,
        player_x: u16,
        player_y: u16,
        runtime_id: &str,
        intent: EntityIntent,
    ) -> std::result::Result<&NpcInstance, EntityTargetError> {
        let map = self
            .maps
            .get(player_map)
            .ok_or(EntityTargetError::UnknownMap)?;
        let npc = map
            .find_npc(runtime_id)
            .ok_or(EntityTargetError::UnknownOrCrossMapEntity)?;

        let expected_kind = match intent {
            EntityIntent::Talk => EntityKind::FriendlyNpc,
            EntityIntent::Attack => EntityKind::Enemy,
            EntityIntent::Item => EntityKind::Enemy,
            EntityIntent::Dig | EntityIntent::Gather => EntityKind::TaskObject,
        };
        if npc.entity_kind != expected_kind {
            return Err(EntityTargetError::WrongKind);
        }

        let expected_interaction = match intent {
            EntityIntent::Talk => EntityInteraction::Talk,
            EntityIntent::Attack => {
                if !matches!(
                    npc.interaction,
                    EntityInteraction::PassiveAttack | EntityInteraction::ActiveAttack
                ) {
                    return Err(EntityTargetError::WrongInteraction);
                }
                npc.interaction
            }
            EntityIntent::Item => {
                if !matches!(
                    npc.interaction,
                    EntityInteraction::PassiveAttack | EntityInteraction::ActiveAttack
                ) {
                    return Err(EntityTargetError::WrongInteraction);
                }
                npc.interaction
            }
            EntityIntent::Dig => EntityInteraction::Dig,
            EntityIntent::Gather => EntityInteraction::Gather,
        };
        if npc.interaction != expected_interaction {
            return Err(EntityTargetError::WrongInteraction);
        }

        if intent == EntityIntent::Item {
            if npc.state != EntityState::Dead || npc.is_alive() {
                return Err(EntityTargetError::InvalidState);
            }
        } else if npc.state == EntityState::Dead
            || (intent == EntityIntent::Attack && !npc.is_alive())
        {
            return Err(EntityTargetError::InvalidState);
        }

        let dx = npc.x.abs_diff(player_x);
        let dy = npc.y.abs_diff(player_y);
        let in_range = match intent {
            EntityIntent::Talk => dx < NPC_TALK_RANGE_X && dy < NPC_TALK_RANGE_Y,
            EntityIntent::Attack
            | EntityIntent::Item
            | EntityIntent::Dig
            | EntityIntent::Gather => {
                dx <= SOURCE_ENTITY_ACTION_RANGE_X && dy <= SOURCE_ENTITY_ACTION_RANGE_Y
            }
        };
        if !in_range {
            return Err(EntityTargetError::OutOfRange);
        }

        Ok(npc)
    }

    /// Validate an NPC candidate for a released player skill.
    ///
    /// The selected `RecvNpcBeMagic` path uses a wider `400×300` caster
    /// rectangle than physical/item interactions. Destination geometry is
    /// checked separately because area and projectile movement codes choose
    /// different centres.
    pub fn validate_skill_enemy_target(
        &self,
        player_map: &str,
        player_x: u16,
        player_y: u16,
        runtime_id: &str,
    ) -> std::result::Result<&NpcInstance, EntityTargetError> {
        let map = self
            .maps
            .get(player_map)
            .ok_or(EntityTargetError::UnknownMap)?;
        let npc = map
            .find_npc(runtime_id)
            .ok_or(EntityTargetError::UnknownOrCrossMapEntity)?;
        if npc.entity_kind != EntityKind::Enemy {
            return Err(EntityTargetError::WrongKind);
        }
        if !matches!(
            npc.interaction,
            EntityInteraction::PassiveAttack | EntityInteraction::ActiveAttack
        ) {
            return Err(EntityTargetError::WrongInteraction);
        }
        if npc.state == EntityState::Dead || !npc.is_alive() {
            return Err(EntityTargetError::InvalidState);
        }
        if !crate::skills::source_magic_target_in_range(player_x, player_y, npc.x, npc.y) {
            return Err(EntityTargetError::OutOfRange);
        }
        Ok(npc)
    }

    /// Resolve the point of an offensive single-target skill aimed at a living
    /// actor it cannot damage: a talk NPC (or a monster whose script left it
    /// non-hostile) or another player on the same map.
    ///
    /// `KmSpc::UseSkill` (blade2/src/KmSpc.cpp:287-338) keeps such an `m_Npc`
    /// for `FUNC_ATTACK`/`FUNC_LOWER` and casts; it returns only for a dead
    /// target (`m_State == NPC_DIE`). Items, task objects and resource nodes
    /// are dropped as targets there and stay rejected here. The same magic
    /// rectangle as a hostile target applies. Whether anything is damaged is
    /// `combat::can_damage`'s decision, never this validator's.
    pub fn validate_skill_harmless_target(
        &self,
        player_map: &str,
        caster_name: &str,
        player_x: u16,
        player_y: u16,
        runtime_id: &str,
    ) -> std::result::Result<(u16, u16), EntityTargetError> {
        let map = self
            .maps
            .get(player_map)
            .ok_or(EntityTargetError::UnknownMap)?;
        if let Some(npc) = map.find_npc(runtime_id) {
            if !matches!(npc.entity_kind, EntityKind::FriendlyNpc | EntityKind::Enemy) {
                return Err(EntityTargetError::WrongKind);
            }
            // Talk NPCs carry no life of their own; only `NPC_DIE` stops the
            // cast. A non-hostile monster still needs its life.
            if npc.state == EntityState::Dead
                || (npc.entity_kind == EntityKind::Enemy && !npc.is_alive())
            {
                return Err(EntityTargetError::InvalidState);
            }
            if !crate::skills::source_magic_target_in_range(player_x, player_y, npc.x, npc.y) {
                return Err(EntityTargetError::OutOfRange);
            }
            return Ok((npc.x, npc.y));
        }
        if runtime_id == player_entity_id(caster_name) {
            return Err(EntityTargetError::WrongKind);
        }
        self.validate_skill_player_target(player_map, player_x, player_y, runtime_id, false)
            .map(|target| (target.x, target.y))
    }

    /// Validate a source physical hit. `RecvNpcBeAttack` (GameMain.cpp:4339)
    /// checks only the 128x64 player/NPC rectangle before `GetAttackLife`;
    /// it performs no obstacle trace, so neither does this validator.
    pub fn validate_basic_attack_target(
        &self,
        player_map: &str,
        player_x: u16,
        player_y: u16,
        runtime_id: &str,
    ) -> std::result::Result<&NpcInstance, EntityTargetError> {
        self.validate_entity_target(
            player_map,
            player_x,
            player_y,
            runtime_id,
            EntityIntent::Attack,
        )
    }

    /// Resolve a player runtime ID and apply the same source physical-hit
    /// rectangle and obstacle trace used for NPC melee attacks.
    pub fn validate_basic_player_target(
        &self,
        player_map: &str,
        player_x: u16,
        player_y: u16,
        runtime_id: &str,
    ) -> std::result::Result<&PlayerState, EntityTargetError> {
        if !self.maps.contains_key(player_map) {
            return Err(EntityTargetError::UnknownMap);
        }
        let target = self
            .online
            .values()
            .find(|target| target.map == player_map && player_entity_id(&target.name) == runtime_id)
            .ok_or(EntityTargetError::UnknownOrCrossMapEntity)?;
        if target.dead || target.life <= 0 {
            return Err(EntityTargetError::InvalidState);
        }
        if target.x.abs_diff(player_x) > SOURCE_ENTITY_ACTION_RANGE_X
            || target.y.abs_diff(player_y) > SOURCE_ENTITY_ACTION_RANGE_Y
        {
            return Err(EntityTargetError::OutOfRange);
        }
        // Source RecvSpcBeAttack checks only the 128x64 box, never obstacles.
        Ok(target)
    }

    /// Resolve a non-object skill target with the selected magic rectangle.
    ///
    /// Relationship/function policy is owned by the skill dispatcher; this
    /// helper only proves same-map identity, requested life state, and range.
    pub fn validate_skill_player_target(
        &self,
        player_map: &str,
        player_x: u16,
        player_y: u16,
        runtime_id: &str,
        allow_dead: bool,
    ) -> std::result::Result<&PlayerState, EntityTargetError> {
        if !self.maps.contains_key(player_map) {
            return Err(EntityTargetError::UnknownMap);
        }
        let target = self
            .online
            .values()
            .find(|target| target.map == player_map && player_entity_id(&target.name) == runtime_id)
            .ok_or(EntityTargetError::UnknownOrCrossMapEntity)?;
        if !allow_dead && (target.dead || target.life <= 0) {
            return Err(EntityTargetError::InvalidState);
        }
        if allow_dead && !target.dead {
            return Err(EntityTargetError::InvalidState);
        }
        if !crate::skills::source_magic_target_in_range(player_x, player_y, target.x, target.y) {
            return Err(EntityTargetError::OutOfRange);
        }
        Ok(target)
    }

    /// Resolve a living transient summon through its owning character.
    ///
    /// `RecvSummonBeAttack`/`RecvSummonBeMagic` pass the summon owner as the
    /// victim to `IsCanPk`; the slot itself contributes only position, life,
    /// defence, and presentation identity.
    pub fn validate_summon_attack_target(
        &self,
        attacker: &PlayerState,
        runtime_id: &str,
    ) -> std::result::Result<&NpcInstance, EntityTargetError> {
        let map = self
            .maps
            .get(&attacker.map)
            .ok_or(EntityTargetError::UnknownMap)?;
        let target = map
            .find_npc(runtime_id)
            .ok_or(EntityTargetError::UnknownOrCrossMapEntity)?;
        if target.entity_kind != EntityKind::Summon || target.owner_name.is_empty() {
            return Err(EntityTargetError::WrongKind);
        }
        if !target.is_alive() {
            return Err(EntityTargetError::InvalidState);
        }
        let owner = self
            .online
            .get(&target.owner_name)
            .filter(|owner| owner.map == attacker.map)
            .ok_or(EntityTargetError::UnknownOrCrossMapEntity)?;
        let same_party = self.players_share_party(&attacker.name, &owner.name);
        if !crate::social::can_pk(
            owner,
            attacker,
            map.pk_mode,
            &self.data.pk_rules,
            same_party,
        ) {
            return Err(EntityTargetError::InvalidState);
        }
        if target.x.abs_diff(attacker.x) > SOURCE_ENTITY_ACTION_RANGE_X
            || target.y.abs_diff(attacker.y) > SOURCE_ENTITY_ACTION_RANGE_Y
        {
            return Err(EntityTargetError::OutOfRange);
        }
        Ok(target)
    }

    /// Add the selected client physical route trace to summon targeting.
    pub fn validate_basic_summon_target(
        &self,
        attacker: &PlayerState,
        runtime_id: &str,
    ) -> std::result::Result<&NpcInstance, EntityTargetError> {
        let target = self.validate_summon_attack_target(attacker, runtime_id)?;
        if !self.data.passability.is_segment_passable(
            &attacker.map,
            attacker.x,
            attacker.y,
            target.x,
            target.y,
            false,
        ) {
            return Err(EntityTargetError::BlockedPath);
        }
        Ok(target)
    }

    pub fn players_share_party(&self, first: &str, second: &str) -> bool {
        match (
            self.parties.find_by_member(first),
            self.parties.find_by_member(second),
        ) {
            (Some(first_party), Some(second_party)) => first_party.same_as(second_party),
            _ => false,
        }
    }

    /// Refresh the source party HP projection from the same derived-stat pass
    /// used by the owning player and nearby-player views.
    ///
    /// Party membership is runtime-only, but its cached member rows must not
    /// retain an equipment-only life maximum after a passive is upgraded, an
    /// enhancement expires, equipment changes, or death/revival rebuilds the
    /// base checkpoint.
    pub fn sync_party_player_projection(&mut self, player: &PlayerState) -> Option<S2cMsg> {
        let life_max = crate::effects::effective_player_stats(player, &self.data.skills).life_max;
        self.parties.sync_member(player, life_max)
    }

    /// Source map-entry/near-list snapshot. `SendMapMpc` introduces nearby
    /// players, then `SendSpcToTeam` introduces any more distant teammates on
    /// the same map. The latter are client actors, not members of the near
    /// broadcast list kept by `SessionVisibility`.
    pub fn visible_entities_at(
        &self,
        map_id: &str,
        x: u16,
        y: u16,
        exclude_player: &str,
    ) -> Vec<NpcView> {
        self.visible_entities_in(map_id, &self.client_view(map_id, x, y), exclude_player)
    }

    /// The view of a client whose player stands at `(x, y)` on `map_id`
    /// (画面缩放 edge clamp; see `world/client_view.rs`). Every server-side
    /// introduction and nearby-broadcast decision starts here.
    pub fn client_view(&self, map_id: &str, x: u16, y: u16) -> ClientView {
        ClientView::at(self.data.passability.world_size(map_id), x, y)
    }

    /// Source `SendMapItem` snapshot for the client at `(x, y)`.
    pub fn visible_floor_items_at(&self, map_id: &str, x: u16, y: u16) -> Vec<FloorItemView> {
        let view = self.client_view(map_id, x, y);
        self.maps
            .get(map_id)
            .map(|map| map.floor_item_views_in(&view))
            .unwrap_or_default()
    }

    pub fn visible_entities_in(
        &self,
        map_id: &str,
        view: &ClientView,
        exclude_player: &str,
    ) -> Vec<NpcView> {
        let mut entities = self
            .maps
            .get(map_id)
            .map(|map| map.visible_npcs_in(view))
            .unwrap_or_default();
        let party = self.parties.find_by_member(exclude_player);
        let mut players: Vec<NpcView> = self
            .online
            .values()
            .filter(|player| {
                player.name != exclude_player
                    && player.map == map_id
                    && (view.introduces(player.x, player.y)
                        || party.is_some_and(|party| {
                            crate::party::XlqyPartyExt::contains(party, &player.name)
                        }))
            })
            .map(|player| player_view(player, &self.data))
            .collect();
        players.sort_by(|left, right| left.id.cmp(&right.id));
        entities.extend(players);
        entities
    }

    /// Source `SendMsgToSpcTeam`: one run/stop packet to each other online
    /// teammate on the actor's map. It does not synthesize a route for a
    /// manual player Run and never reaches another map or an unrelated player.
    pub(crate) fn publish_same_map_team_event(&self, actor: &PlayerState, event: &S2cMsg) {
        let Some(party) = self.parties.find_by_member(&actor.name) else {
            return;
        };
        for member in party.members() {
            if member.id == actor.name
                || !self
                    .online
                    .get(&member.id)
                    .is_some_and(|peer| peer.map == actor.map)
            {
                continue;
            }
            self.mailboxes.messages.post(&member.id, event.clone());
        }
    }

    /// Source `SendSpcToTeam` after a join: introduce each distant same-map
    /// member to the joining actor, and the joining actor to that member.
    /// Nearby peers already received reciprocal `SendMapMpc` introductions.
    pub(crate) fn introduce_distant_same_map_teammates(&self, actor: &PlayerState) -> Vec<S2cMsg> {
        let Some(party) = self.parties.find_by_member(&actor.name) else {
            return Vec::new();
        };
        let actor_view = player_view(actor, &self.data);
        let mut introductions = Vec::new();
        for member in party.members() {
            let Some(peer) = self.online.get(&member.id) else {
                continue;
            };
            if peer.name == actor.name || peer.map != actor.map {
                continue;
            }
            // Each side's near list already holds the other when it is in
            // that side's own (camera-clamped) view; views are asymmetric
            // at map edges, so decide each direction separately.
            if !self
                .client_view(&actor.map, actor.x, actor.y)
                .introduces(peer.x, peer.y)
            {
                introductions.push(S2cMsg::NpcSpawned {
                    npc: player_view(peer, &self.data),
                });
            }
            if self
                .client_view(&peer.map, peer.x, peer.y)
                .introduces(actor.x, actor.y)
            {
                continue;
            }
            self.mailboxes.messages.post(
                &peer.name,
                S2cMsg::NpcSpawned {
                    npc: actor_view.clone(),
                },
            );
        }
        introductions
    }

    /// `SendSpcLeaveMap` and the peer half of `SendSpcToTeam` on map entry.
    /// Nearby peers receive the map event; only distant same-map teammates
    /// need this private supplement.
    pub(crate) fn publish_distant_team_actor_event(&self, actor: &PlayerState, event: &S2cMsg) {
        let Some(party) = self.parties.find_by_member(&actor.name) else {
            return;
        };
        for member in party.members() {
            let Some(peer) = self.online.get(&member.id) else {
                continue;
            };
            if peer.name == actor.name
                || peer.map != actor.map
                || self
                    .client_view(&peer.map, peer.x, peer.y)
                    .introduces(actor.x, actor.y)
            {
                continue;
            }
            self.mailboxes.messages.post(&peer.name, event.clone());
        }
    }
}

pub fn npc_view(n: &NpcInstance) -> NpcView {
    NpcView {
        id: n.id.clone(),
        template_id: n.template.template_id.clone(),
        spawn_id: n.spawn_id.clone(),
        entity_kind: n.entity_kind,
        chr_file: n.chr_file.clone(),
        direction: n.direction,
        state: n.state,
        interaction: n.interaction,
        monster_grade: MonsterGrade::from_source_class(n.template.source_class),
        boss_kind: BossKind::from_chr_file(&n.chr_file),
        anchor_x: n.anchor_x,
        anchor_y: n.anchor_y,
        has_anchor: n.has_anchor,
        home_x: n.home_x,
        home_y: n.home_y,
        // Bare display name. `KmObj::DrawName` (blade2/src/KmObj.cpp:197-205)
        // composes `名[主人]` for summons and pets at draw time from the
        // separate `owner_name` below, so the client formats the label.
        name: n.template.name.clone(),
        x: n.x,
        y: n.y,
        level: n.template.level,
        hp: n.hp,
        hp_max: n.template.life_max,
        element: n.element,
        profession: 0,
        gender: 0,
        asc_class: AscClass::Mortal,
        menpai: String::new(),
        guild_name: String::new(),
        guild_title: String::new(),
        pk: 0,
        honor: 0,
        mounted: false,
        mount_id: 0,
        speed: n.template.speed,
        flying: n.template.flying,
        owner_name: n.owner_name.clone(),
        on_sale: false,
        sale_ad: String::new(),
        cloth_appearance: 0,
        weapon_appearance: 0,
        cloth_class: 0,
        weapon_class: 0,
        mount_appearance: None,
        hidden: false,
        active_title: String::new(),
        active_title_tier: 0,
        aura_tint: 0,
        pet_species: n.pet_species.clone(),
        transmog_skin: n.transmog_skin.clone(),
    }
}

pub fn player_entity_id(name: &str) -> String {
    format!("entity/player/{name}")
}

/// Full nearby-player view corresponding to the Windows `TmNetMapMpc`
/// introduction packet. Active Run is intentionally normalized to stand;
/// observers only enter running state after a typed PlayerRun broadcast.
/// A unit-test world's data (the production declarations every unit-test
/// world starts with).
#[cfg(test)]
pub(crate) fn test_game_data() -> Arc<GameData> {
    let world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        PassabilityMap::new(),
        Default::default(),
    );
    Arc::clone(&world.data)
}

/// A unit-test world's data holding `items` (with the production sprites
/// and mount renderer every unit-test world starts with).
#[cfg(test)]
pub(crate) fn test_data_with_items(items: ItemCatalogue) -> Arc<GameData> {
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        PassabilityMap::new(),
        Default::default(),
    );
    world.data_mut().items = items;
    Arc::clone(&world.data)
}

/// What other players see of `player`, with the world's skill catalogue and
/// mount renderer.
pub fn player_view(player: &PlayerState, data: &GameData) -> NpcView {
    player_view_with(player, &data.skills, data.mount_render.as_deref())
}

/// [`player_view`] with explicit catalogues: `mounts` draws the mounted
/// composite (none: no composite).
pub fn player_view_with(
    player: &PlayerState,
    catalogue: &crate::skills::SkillCatalogue,
    mounts: Option<&crate::mount_render::MountRenderer>,
) -> NpcView {
    let mounted = player.is_mounted();
    let stats = crate::effects::effective_player_stats(player, catalogue);
    NpcView {
        id: player_entity_id(&player.name),
        template_id: format!(
            "player-template/{}/{}",
            player.profession as u8, player.gender as u8,
        ),
        spawn_id: format!("player/{}", player.name),
        entity_kind: EntityKind::Player,
        chr_file: String::new(),
        direction: player.move_direction,
        state: if player.dead {
            EntityState::Dead
        } else if mounted {
            EntityState::MountedStand
        } else if player.entity_state == EntityState::Sit {
            EntityState::Sit
        } else if player.entity_state == EntityState::Magic {
            EntityState::Magic
        } else {
            EntityState::Stand
        },
        interaction: EntityInteraction::Unspecified,
        monster_grade: MonsterGrade::Unspecified,
        boss_kind: BossKind::NotBoss,
        anchor_x: 0,
        anchor_y: 0,
        has_anchor: false,
        home_x: player.x,
        home_y: player.y,
        name: player.name.clone(),
        x: player.x,
        y: player.y,
        level: player.level,
        hp: player.life,
        hp_max: stats.life_max,
        element: WuXing::None,
        profession: player.profession as u8,
        gender: player.gender as u8,
        asc_class: player.asc_class,
        menpai: player.menpai.clone(),
        guild_name: player.guild_name.clone(),
        guild_title: player.guild_title.clone(),
        pk: player.pk,
        honor: player.honor_v2,
        mounted,
        mount_id: player.mount_id,
        speed: crate::movement::authoritative_speed(player),
        flying: false,
        owner_name: String::new(),
        on_sale: player.on_sale,
        sale_ad: player.sale_ad.clone(),
        cloth_appearance: player.cloth_appearance,
        weapon_appearance: player.weapon_appearance,
        cloth_class: player.cloth_class,
        weapon_class: player.weapon_class,
        // Source NM_SPC_CHANGE: observers switch to the mounted composite
        // (and its rider label offsets) live, as a full snapshot would.
        mount_appearance: mounted
            .then(|| {
                mounts?.descriptor(
                    player.profession,
                    player.gender,
                    player.mount_id,
                    player.cloth_appearance,
                    player.weapon_appearance,
                )
            })
            .flatten(),
        hidden: player.effects.timers[crate::effects::TIMER_HIDE] > 0
            || crate::source_flags::active(player, crate::source_flags::HIDE),
        active_title: player.active_title.clone(),
        active_title_tier: player.active_title_tier,
        aura_tint: player.cosmetics.aura_tint,
        pet_species: String::new(),
        transmog_skin: String::new(),
    }
}

pub fn template_id_for_name(name: &str) -> String {
    format!("npc-template/npc-list/{name}")
}

pub fn runtime_entity_id(spawn_id: &str) -> String {
    format!("entity/{spawn_id}")
}

pub fn floor_item_view(fi: &FloorItem) -> FloorItemView {
    FloorItemView {
        id: fi.id.clone(),
        name: fi.item.name.clone(),
        x: fi.x,
        y: fi.y,
        owner: fi.owner.clone(),
        item: fi.item.clone(),
    }
}
