use super::*;

/// Completion acknowledgements emitted only by the ordinary world scheduler.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct DebugWorldTickPhase {
    pub completed_frames: u64,
    pub completed_ai_passes: u64,
    pub next_frame_deadline: Option<Instant>,
    pub next_ai_deadline: Option<Instant>,
    /// Tick work still in flight (a storage request); frames are acknowledged
    /// once none is.
    pub work_in_flight: u32,
    /// Frames, and decision passes among them, that ran while work was in
    /// flight.
    pub unacknowledged_frames: u64,
    pub unacknowledged_ai_passes: u64,
}

impl DebugWorldTickPhase {
    /// A frame of the ordinary scheduler ran.
    pub(crate) fn frame_ran(
        &mut self,
        next_frame: Instant,
        next_ai: Option<Instant>,
        ai_pass: bool,
    ) {
        self.next_frame_deadline = Some(next_frame);
        self.next_ai_deadline = next_ai;
        self.unacknowledged_frames += 1;
        self.unacknowledged_ai_passes += u64::from(ai_pass);
        self.acknowledge();
    }

    pub(crate) fn work_started(&mut self) {
        self.work_in_flight += 1;
    }

    pub(crate) fn work_finished(&mut self) {
        self.work_in_flight = self.work_in_flight.saturating_sub(1);
        self.acknowledge();
    }

    fn acknowledge(&mut self) {
        if self.work_in_flight > 0 {
            return;
        }
        self.completed_frames = self
            .completed_frames
            .saturating_add(std::mem::take(&mut self.unacknowledged_frames));
        self.completed_ai_passes = self
            .completed_ai_passes
            .saturating_add(std::mem::take(&mut self.unacknowledged_ai_passes));
    }
}

#[derive(Debug, Clone)]
pub(crate) struct DebugAssistantPollPhase {
    pub session_token: String,
    pub last_poll_ms: Option<u64>,
    pub next_deadline: Instant,
}

impl World {
    /// Replace the one process-local actor used by the declarative visual
    /// review harness. The lookup is by stable template id; production worlds
    /// never call this method because the session command is debug-gated.
    pub(crate) fn replace_debug_actor_preview(
        &mut self,
        map_id: &str,
        template_id: &str,
        preview_slot: &str,
        x: u16,
        y: u16,
    ) -> Result<()> {
        let template = self
            .data
            .npc_templates
            .get(template_id)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("unknown debug actor template: {template_id}"))?;
        // The source ten-second lifecycle reinitializes living fixed/classed
        // NPCs on obstacles. A visual fixture must not spawn inside a wall and
        // repeatedly delete/heal its combat target. Preserve valid exact input;
        // otherwise resolve the source grid before replacing any existing actor.
        let (x, y) = if self.data.passability.is_passable(map_id, x, y, false) {
            (x, y)
        } else {
            self.data
                .passability
                .nearest_passable_point(map_id, x, y, false)
                .ok_or_else(|| anyhow::anyhow!("debug actor preview has no passable source cell"))?
        };
        let map = self
            .maps
            .get_mut(map_id)
            .ok_or_else(|| anyhow::anyhow!("unloaded debug actor map: {map_id}"))?;
        let spawn_id = format!("npc-spawn/debug-preview/{preview_slot}");
        let runtime_id = runtime_entity_id(&spawn_id);
        map.retire_debug_actor_target(&runtime_id);
        map.retain_npcs(|npc| npc.spawn_id != spawn_id);
        let npc = source_instance(
            template.clone(),
            &spawn_id,
            template.entity_kind,
            &template.chr_file,
            0,
            template.interaction,
            template.source_action,
            0,
            0,
            false,
            x,
            y,
            NpcSpawnProvenance::default(),
        );
        map.push_npc(npc);
        Ok(())
    }

    /// Mirror one real source dialogue provider onto a deterministic target
    /// map for browser task tests. Its character template and selected-client
    /// dialogue VM are cloned unchanged; only the map-qualified script lookup
    /// and process-local spawn coordinates are test-owned.
    ///
    /// All showcases load the map first: what they put on a map that nobody
    /// has entered yet would go when the first player loads its population.
    pub(crate) fn replace_debug_dialogue_showcase(
        &mut self,
        source_map: &str,
        map_id: &str,
        name: &str,
        x: u16,
        y: u16,
    ) -> Result<NpcView> {
        self.ensure_map_populated(map_id);
        let template = self
            .data
            .npc_templates
            .values()
            .filter(|template| {
                template.name == name
                    && template.entity_kind == EntityKind::FriendlyNpc
                    && template.interaction == EntityInteraction::Talk
            })
            .min_by_key(|template| {
                (
                    !template.template_id.contains(source_map),
                    template.template_id.as_str(),
                )
            })
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("missing debug dialogue provider template: {name}"))?;
        let (x, y) = self
            .data
            .passability
            .nearest_passable_point(map_id, x, y, false)
            .ok_or_else(|| anyhow::anyhow!("debug dialogue provider is not source-passable"))?;
        let source_script_id = format!("talk/{source_map}/{name}.txt");
        let alias_script_id = format!("talk/{map_id}/{name}.txt");
        let has_script = |id: &str| {
            let catalogue = self.data.task_ir.as_ref();
            catalogue.is_some_and(|catalogue| catalogue.script(id).is_some())
        };
        // Somebody of the target map may have the same name.
        let mirrored = source_map != map_id && has_script(&source_script_id);
        if mirrored || !has_script(&alias_script_id) {
            self.try_data_mut()
                .ok_or_else(|| {
                    anyhow::anyhow!("game data is shared; cannot install a debug dialogue alias")
                })?
                .task_ir
                .as_mut()
                .ok_or_else(|| anyhow::anyhow!("task IR catalogue is unavailable"))?
                .install_debug_client_script_alias(&source_script_id, &alias_script_id)?;
        }

        let map = self
            .maps
            .get_mut(map_id)
            .ok_or_else(|| anyhow::anyhow!("unloaded debug dialogue map: {map_id}"))?;
        let spawn_id = format!("npc-spawn/debug-dialogue-showcase/{name}");
        let removed_ids = map
            .npcs
            .extract_if(.., |npc| npc.spawn_id == spawn_id)
            .map(|npc| npc.id)
            .collect::<Vec<_>>();
        let npc = source_instance(
            template.clone(),
            &spawn_id,
            EntityKind::FriendlyNpc,
            &template.chr_file,
            0,
            EntityInteraction::Talk,
            template.source_action,
            0,
            0,
            false,
            x,
            y,
            NpcSpawnProvenance::default(),
        );
        let view = npc_view(&npc);
        map.push_npc(npc);
        for id in removed_ids {
            map.broadcast(S2cMsg::NpcDespawned { id });
        }
        map.broadcast(S2cMsg::NpcSpawned { npc: view.clone() });
        Ok(view)
    }

    /// Select source rows without losing the catalogue index used by the
    /// resource action contract and deterministic debug entity id.
    pub(super) fn debug_resource_showcase_selection(
        names: &[String],
        focus_index: usize,
        full_catalogue: bool,
    ) -> Result<Vec<(usize, String)>> {
        anyhow::ensure!(
            focus_index < names.len(),
            "debug resource index out of range"
        );
        if full_catalogue {
            Ok(names.iter().cloned().enumerate().collect())
        } else {
            Ok(vec![(focus_index, names[focus_index].clone())])
        }
    }

    /// Resource fixtures replace map content, never actors owned by a player.
    /// Pets and summons share `MapInstance::npcs` with ordinary map actors, so
    /// an unconditional drain silently deletes them from a sustained Assistant
    /// run even though their equipped/summoned state remains authoritative.
    pub(super) fn debug_resource_showcase_replaces(entity_kind: EntityKind) -> bool {
        !matches!(entity_kind, EntityKind::Pet | EntityKind::Summon)
    }

    pub(super) fn debug_resource_showcase_focus_offset(
        focus_direction: u8,
        at_origin: bool,
    ) -> Result<(i32, i32)> {
        if at_origin {
            return Ok((0, 0));
        }
        const FOCUS_OFFSETS: [(i32, i32); 8] = [
            (0, 32),
            (-64, 32),
            (-64, 0),
            (-64, -32),
            (0, -32),
            (64, -32),
            (64, 0),
            (64, 32),
        ];
        FOCUS_OFFSETS
            .get(usize::from(focus_direction))
            .copied()
            .ok_or_else(|| anyhow::anyhow!("debug resource direction out of range"))
    }

    /// Replace one map's NPC rows with either the complete selected-source
    /// catalogue for visual review, or only the focused source row for routine
    /// browser E2E. The focused mode avoids decoding dozens of unrelated actor
    /// atlases while preserving the production resource action path.
    pub(crate) fn replace_debug_resource_showcase(
        &mut self,
        map_id: &str,
        origin_x: u16,
        origin_y: u16,
        interaction: EntityInteraction,
        focus_index: usize,
        focus_direction: u8,
        focus_at_origin: bool,
        full_catalogue: bool,
    ) -> Result<Vec<NpcView>> {
        self.ensure_map_populated(map_id);
        let names = self.source_gathering.resource_names(interaction);
        anyhow::ensure!(!names.is_empty(), "empty debug resource category");
        let selected =
            Self::debug_resource_showcase_selection(&names, focus_index, full_catalogue)?;
        let (focus_dx, focus_dy) =
            Self::debug_resource_showcase_focus_offset(focus_direction, focus_at_origin)?;
        if !focus_at_origin {
            debug_assert_eq!(
                crate::movement::source_direction_from_vector(focus_dx, focus_dy),
                focus_direction
            );
        }

        let templates = selected
            .into_iter()
            .map(|(source_index, name)| {
                let template_id = template_id_for_name(&name);
                self.data
                    .npc_templates
                    .get(&template_id)
                    .cloned()
                    .map(|template| (source_index, name, template))
                    .ok_or_else(|| anyhow::anyhow!("missing resource template {template_id}"))
            })
            .collect::<Result<Vec<_>>>()?;
        let map = self
            .maps
            .get_mut(map_id)
            .ok_or_else(|| anyhow::anyhow!("unloaded debug resource map: {map_id}"))?;
        let removed_ids = map
            .npcs
            .extract_if(.., |npc| {
                Self::debug_resource_showcase_replaces(npc.entity_kind)
            })
            .map(|npc| npc.id)
            .collect::<Vec<_>>();
        let columns = if templates.len() <= 24 { 6_i32 } else { 9_i32 };
        let item_count = i32::try_from(templates.len()).unwrap_or(i32::MAX);
        let row_count = (item_count + columns - 1) / columns;
        let base_x = i32::from(origin_x) - ((columns - 1) * 112) / 2;
        let base_y = i32::from(origin_y) - ((row_count - 1) * 96) / 2;

        for (placement_index, (source_index, name, template)) in templates.into_iter().enumerate() {
            let placement_index = i32::try_from(placement_index).unwrap_or(i32::MAX);
            let mut x = base_x + (placement_index % columns) * 112;
            let mut y = base_y + (placement_index / columns) * 96;
            if source_index == focus_index {
                x = i32::from(origin_x) + focus_dx;
                y = i32::from(origin_y) + focus_dy;
            } else if (x - i32::from(origin_x)).abs() < 150 && (y - i32::from(origin_y)).abs() < 90
            {
                y += 224;
            }
            let x = x.clamp(0, i32::from(u16::MAX)) as u16;
            let y = y.clamp(0, i32::from(u16::MAX)) as u16;
            let spawn_id = format!(
                "npc-spawn/debug-resource-showcase/{}/{source_index:03}",
                match interaction {
                    EntityInteraction::Dig => "dig",
                    EntityInteraction::Gather => "gather",
                    EntityInteraction::Item => "peel",
                    _ => unreachable!("validated resource interaction"),
                }
            );
            let mut npc = source_instance(
                template.clone(),
                &spawn_id,
                if interaction == EntityInteraction::Item {
                    EntityKind::Enemy
                } else {
                    template.entity_kind
                },
                &template.chr_file,
                0,
                if interaction == EntityInteraction::Item {
                    template.interaction
                } else {
                    interaction
                },
                if interaction == EntityInteraction::Item {
                    template.source_action
                } else {
                    match interaction {
                        EntityInteraction::Dig => 4,
                        EntityInteraction::Gather => 5,
                        _ => unreachable!("validated resource interaction"),
                    }
                },
                0,
                0,
                false,
                x,
                y,
                NpcSpawnProvenance::default(),
            );
            Arc::make_mut(&mut npc.template).name = name;
            npc.active_ai = false;
            if interaction == EntityInteraction::Item {
                npc.hp = 0;
                npc.state = EntityState::Dead;
                npc.relive_timer = 3_600;
            }
            map.push_npc(npc);
        }

        for id in removed_ids {
            map.broadcast(S2cMsg::NpcDespawned { id });
        }
        let views = map
            .npcs
            .iter()
            .filter(|npc| {
                npc.spawn_id
                    .starts_with("npc-spawn/debug-resource-showcase/")
            })
            .map(npc_view)
            .collect::<Vec<_>>();
        for npc in &views {
            map.broadcast(S2cMsg::NpcSpawned { npc: npc.clone() });
        }
        Ok(views)
    }

    /// Remove only resource showcase rows without restoring the map's ordinary
    /// population. This lets a continuously running Assistant exhaust its
    /// higher-priority resource work and proceed to a subsequently arranged
    /// combat target without deleting the player's pet or summon.
    pub(crate) fn clear_debug_resource_showcase(
        &mut self,
        map_id: &str,
    ) -> Result<MapNpcResetOutcome> {
        let map = self
            .maps
            .get(map_id)
            .ok_or_else(|| anyhow::anyhow!("unloaded debug resource map: {map_id}"))?;
        let removed_ids = map
            .npcs
            .iter()
            .filter(|npc| {
                npc.spawn_id
                    .starts_with("npc-spawn/debug-resource-showcase/")
            })
            .map(|npc| npc.id.clone())
            .collect::<HashSet<_>>();

        self.pending_npc_hits
            .retain(|pending| !removed_ids.contains(&pending.hit.npc_id));
        for player in self.online.values_mut() {
            crate::player_targets::clear_removed_npc_targets(player, &removed_ids);
        }

        let map = self
            .maps
            .get_mut(map_id)
            .expect("debug resource map was validated");
        map.retain_npcs(|npc| !removed_ids.contains(&npc.id));
        map.npc_routes
            .retain(|actor_id, _| !removed_ids.contains(actor_id));
        for owned in &mut map.npcs {
            if removed_ids.contains(&owned.owned_target_id) {
                owned.owned_target_id.clear();
                owned.target_player.clear();
                owned.target_kind = NpcTargetKind::Player;
                owned.active_ai = false;
            }
        }
        for id in &removed_ids {
            map.broadcast(S2cMsg::NpcDespawned { id: id.clone() });
        }

        Ok(MapNpcResetOutcome {
            maps: vec![map_id.to_string()],
            removed: removed_ids.len(),
            spawned: 0,
        })
    }

    /// Replace unrelated enemy rows with a compact deterministic set of real
    /// source monster instances. Fixed task/dialogue NPCs remain untouched.
    /// This is reachable only from the debug-simulation HTTP router.
    pub(crate) fn replace_debug_combat_showcase(
        &mut self,
        map_id: &str,
        name: &str,
        origin_x: u16,
        origin_y: u16,
        count: usize,
        reset: bool,
    ) -> Result<Vec<NpcView>> {
        anyhow::ensure!(
            (1..=128).contains(&count),
            "debug combat count out of range"
        );
        self.ensure_map_populated(map_id);
        let template_id = template_id_for_name(name);
        let template = self
            .data
            .npc_templates
            .get(&template_id)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("missing combat template {template_id}"))?;
        anyhow::ensure!(
            template.entity_kind == EntityKind::Enemy,
            "debug combat actor is not an enemy: {template_id}"
        );
        const COLUMNS: i32 = 8;
        const X_SPACING: i32 = 112;
        const Y_SPACING: i32 = 72;
        let row_count = (i32::try_from(count).unwrap_or(i32::MAX) + COLUMNS - 1) / COLUMNS;
        let base_x = i32::from(origin_x) - ((COLUMNS - 1) * X_SPACING) / 2;
        let base_y = i32::from(origin_y) - ((row_count - 1) * Y_SPACING) / 2;
        let mut positions = Vec::with_capacity(count);
        let mut occupied = if reset {
            std::collections::BTreeSet::new()
        } else {
            self.maps
                .get(map_id)
                .ok_or_else(|| anyhow::anyhow!("unloaded debug combat map: {map_id}"))?
                .npcs
                .iter()
                .filter(|npc| npc.spawn_id.starts_with("npc-spawn/debug-combat-showcase/"))
                .map(|npc| (npc.x, npc.y))
                .collect()
        };
        for index in 0..count {
            let index_i32 = i32::try_from(index).unwrap_or(i32::MAX);
            let candidate_x =
                (base_x + (index_i32 % COLUMNS) * X_SPACING).clamp(0, i32::from(u16::MAX)) as u16;
            let candidate_y =
                (base_y + (index_i32 / COLUMNS) * Y_SPACING).clamp(0, i32::from(u16::MAX)) as u16;
            let nearest = self
                .data.passability
                .nearest_passable_point(map_id, candidate_x, candidate_y, false)
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "debug combat position is not source-passable: {map_id}/{candidate_x}/{candidate_y}"
                    )
                })?;
            let mut selected = None;
            for radius in 0_i32..=24 {
                for dy in -radius..=radius {
                    for dx in -radius..=radius {
                        if dx.abs().max(dy.abs()) != radius {
                            continue;
                        }
                        let x =
                            (i32::from(nearest.0) + dx * 64).clamp(0, i32::from(u16::MAX)) as u16;
                        let y =
                            (i32::from(nearest.1) + dy * 32).clamp(0, i32::from(u16::MAX)) as u16;
                        if !occupied.contains(&(x, y))
                            && self.data.passability.is_passable(map_id, x, y, false)
                        {
                            selected = Some((x, y));
                            break;
                        }
                    }
                    if selected.is_some() {
                        break;
                    }
                }
                if selected.is_some() {
                    break;
                }
            }
            let selected = selected.ok_or_else(|| {
                anyhow::anyhow!(
                    "debug combat position has no unique passable neighbour: {map_id}/{candidate_x}/{candidate_y}"
                )
            })?;
            occupied.insert(selected);
            positions.push(selected);
        }

        let map = self
            .maps
            .get_mut(map_id)
            .ok_or_else(|| anyhow::anyhow!("unloaded debug combat map: {map_id}"))?;
        let removed_ids = if reset {
            map.npcs
                .extract_if(.., |npc| npc.entity_kind == EntityKind::Enemy)
                .map(|npc| npc.id)
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        for (index, (x, y)) in positions.into_iter().enumerate() {
            let spawn_id = format!("npc-spawn/debug-combat-showcase/{name}/{index:03}");
            let mut npc = source_instance(
                template.clone(),
                &spawn_id,
                EntityKind::Enemy,
                &template.chr_file,
                (index % 8) as u8,
                template.interaction,
                template.source_action,
                0,
                0,
                false,
                x,
                y,
                NpcSpawnProvenance::default(),
            );
            npc.active_ai = false;
            map.push_npc(npc);
        }

        for id in removed_ids {
            map.broadcast(S2cMsg::NpcDespawned { id });
        }
        let views = map
            .npcs
            .iter()
            .filter(|npc| {
                npc.spawn_id
                    .starts_with(&format!("npc-spawn/debug-combat-showcase/{name}/"))
            })
            .map(npc_view)
            .collect::<Vec<_>>();
        for npc in &views {
            map.broadcast(S2cMsg::NpcSpawned { npc: npc.clone() });
        }
        Ok(views)
    }

    /// Relocate one debug combat actor while preserving its source identity.
    ///
    /// This is only reachable through the debug-simulation router. Clearing
    /// an actor-owned route prevents an old NPC path from overwriting the new
    /// authoritative point before the assistant observes it.
    pub(crate) fn relocate_debug_combat_showcase(
        &mut self,
        map_id: &str,
        name: &str,
        index: usize,
        x: u16,
        y: u16,
    ) -> Result<NpcView> {
        let (x, y) = self
            .data
            .passability
            .nearest_passable_point(map_id, x, y, false)
            .ok_or_else(|| {
                anyhow::anyhow!("debug combat relocation is not source-passable: {map_id}/{x}/{y}")
            })?;
        let spawn_id = format!("npc-spawn/debug-combat-showcase/{name}/{index:03}");
        let map = self
            .maps
            .get_mut(map_id)
            .ok_or_else(|| anyhow::anyhow!("unloaded debug combat map: {map_id}"))?;
        let npc = map
            .npcs
            .iter_mut()
            .find(|npc| npc.spawn_id == spawn_id)
            .ok_or_else(|| anyhow::anyhow!("missing debug combat actor: {spawn_id}"))?;
        npc.x = x;
        npc.y = y;
        npc.home_x = x;
        npc.home_y = y;
        npc.state = EntityState::Stand;
        let id = npc.id.clone();
        let view = npc_view(npc);
        map.npc_routes.remove(&id);
        map.broadcast(S2cMsg::NpcChanged { npc: view.clone() });
        Ok(view)
    }
}
