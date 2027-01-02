use super::*;

impl World {
    fn take_owned_summon(&mut self, owner_name: &str) -> Option<(String, NpcInstance)> {
        if let Some(map_id) = self.owned_summon_maps.remove(owner_name) {
            if let Some(map) = self.maps.get_mut(&map_id) {
                if let Some(summon) = map.take_owned_summon(owner_name) {
                    return Some((map_id, summon));
                }
            }
        }
        #[cfg(test)]
        for (map_id, map) in &mut self.maps {
            if map.npc_index.is_dirty(map.npcs.len()) {
                if let Some(summon) = map.take_owned_summon(owner_name) {
                    return Some((map_id.clone(), summon));
                }
            }
        }
        None
    }

    fn take_owned_pet(&mut self, owner_name: &str) -> Option<(String, NpcInstance)> {
        if let Some(map_id) = self.owned_pet_maps.remove(owner_name) {
            if let Some(map) = self.maps.get_mut(&map_id) {
                if let Some(pet) = map.take_owned_pet(owner_name) {
                    return Some((map_id, pet));
                }
            }
        }
        #[cfg(test)]
        for (map_id, map) in &mut self.maps {
            if map.npc_index.is_dirty(map.npcs.len()) {
                if let Some(pet) = map.take_owned_pet(owner_name) {
                    return Some((map_id.clone(), pet));
                }
            }
        }
        None
    }

    /// Rebuild the selected server's embedded `KsSpc::m_Pet` projection from
    /// durable equipment slot 9 after the owning player transaction commits.
    ///
    /// The source has no independent pet record: a living equipped item
    /// creates the one map entity, while unequip/death removes it. Runtime
    /// identity is stable by owner exactly like `NM_PET_*`; the private item
    /// instance remains the durable identity used to decide replacement.
    pub(crate) fn sync_owned_pet(&mut self, player: &PlayerState) -> bool {
        let equipped = player.inventory.equip[9]
            .as_ref()
            .filter(|item| item.kind == 8 && item.pet_life > 0);
        let runtime = equipped.and_then(|item| {
            let definition = self.data.items.definition(&item.name)?;
            let visual = self.data.pets.runtime_visual(&definition.id)?;
            let mut stats = crate::equipment::EffectiveItemStats::from_source(
                item,
                definition,
                self.data.items.pet_mount_rules(),
            );
            let faith_scale = item.pet_faith.saturating_add(50);
            for index in 0..=1 {
                stats.attack[index] = stats.attack[index].saturating_mul(faith_scale) / 100;
                stats.defend[index] = stats.defend[index].saturating_mul(faith_scale) / 100;
            }
            // GetPetValue copies the raw m_PetLevel; the faith > 150 discount
            // only lowers the item's equip requirement (KsItem.cpp:268-272).
            let level = item.pet_level.max(1);
            let (visual_chr, transmog_skin) = (!player.cosmetics.pet_skin_override.is_empty())
                .then(|| {
                    self.data
                        .pets
                        .runtime_visual_by_name(&player.cosmetics.pet_skin_override)
                        .map(|v| (v.chr_file, player.cosmetics.pet_skin_override.clone()))
                })
                .flatten()
                .unwrap_or_else(|| (visual.chr_file.clone(), String::new()));
            let pet_species = definition.name.clone();
            // Original 2004 Windows archive omitted `\Npc\动物\105站立.Img` (`no_draw=true`
            // for 高乐 / 极品高乐). Fall back to `/char/动物/110.chr` (humanoid mascot spirit)
            // so summoned 高乐 / 极品高乐 renders visibly beside the player instead of an
            // invisible nameplate-only entity.
            let chr_file = if visual_chr.eq_ignore_ascii_case("/char/动物/105.chr") {
                "/char/动物/110.chr".to_owned()
            } else {
                visual_chr
            };
            let template = NpcTemplate {
                template_id: format!("pet-template/{}/{}", definition.id, item.source_instance_id),
                npc_list_backed: false,
                entity_kind: EntityKind::Pet,
                chr_file,
                death_script: String::new(),
                interaction: EntityInteraction::Unspecified,
                source_action: 0,
                source_type: 0,
                source_class: u8::try_from(item.item_class).unwrap_or(0),
                source_wu_xing: item.wu_xing as u8,
                fixed_position: false,
                name: if item.pet_name.is_empty() {
                    definition.name.clone()
                } else {
                    item.pet_name.clone()
                },
                level,
                life_max: stats.life,
                accuracy: stats.accuracy,
                dodge: stats.dodge,
                phys_atk: stats.attack[0],
                phys_def: stats.defend[0],
                magic_atk: stats.attack[1],
                magic_def: stats.defend[1],
                fire_atk: stats.attack[2],
                fire_def: stats.defend[2],
                lightning_atk: stats.attack[3],
                lightning_def: stats.defend[3],
                ice_atk: stats.attack[4],
                ice_def: stats.defend[4],
                poison_atk: stats.attack[5],
                poison_def: stats.defend[5],
                element: item.wu_xing,
                speed: visual.speed,
                flying: visual.flying,
                attack_interval_secs: 1,
                magic_count: 0,
                magic_level: 1,
                magic_interval_secs: 0,
                magic_files: Vec::new(),
                behavior: visual.behavior,
                source_respawn_secs: 0,
                respawn_secs: 0,
                min_drop_count: 0,
                max_drop_count: 0,
                immune_slow: false,
                immune_fixup: false,
                immune_faint: false,
                exp_reward: 0,
                drop_table: String::new(),
            };
            Some((item.clone(), template, pet_species, transmog_skin))
        });
        let old = self.take_owned_pet(&player.name);
        let Some((item, template, pet_species, transmog_skin)) = runtime else {
            if let Some((map_id, pet)) = old {
                if let Some(map) = self.maps.get(&map_id) {
                    map.broadcast(S2cMsg::NpcDespawned { id: pet.id });
                }
                return true;
            }
            return false;
        };

        let same_instance = old.as_ref().is_some_and(|(_, pet)| {
            pet.template.template_id == template.template_id
                && pet.spawn_id == format!("pet/{}", player.name)
        });
        let same_map_instance = old
            .as_ref()
            .is_some_and(|(map_id, _)| same_instance && map_id == &player.map);
        // A living item behind a corpse of the same instance: the pet was
        // revived where it fell (宠物自动复活卷轴). Clients replace the corpse
        // through despawn + spawn, as for a relived map NPC.
        let revived = same_map_instance
            && old
                .as_ref()
                .is_some_and(|(_, pet)| pet.state == EntityState::Dead || pet.hp <= 0);
        let (x, y, direction, state, target) = if revived {
            let (_, pet) = old.as_ref().expect("same-map pet");
            (
                pet.x,
                pet.y,
                pet.direction,
                EntityState::Stand,
                String::new(),
            )
        } else if same_map_instance {
            let (_, pet) = old.as_ref().expect("same-map pet");
            (
                pet.x,
                pet.y,
                pet.direction,
                pet.state,
                pet.owned_target_id.clone(),
            )
        } else {
            // Close follow (`owned_follow`): a pet arriving with its owner
            // lands on the `FlyToSpc` cell beside the owner.
            let (x, y) = source_owned_warp_destination(
                &player.map,
                player.x,
                player.y,
                player.move_direction,
                &self.data.passability,
            )
            .unwrap_or((player.x.saturating_sub(64), player.y.saturating_sub(32)));
            (
                x,
                y,
                player.move_direction,
                EntityState::Stand,
                String::new(),
            )
        };
        if let Some((old_map, old_pet)) = old {
            if !same_instance || old_map != player.map || revived {
                if let Some(map) = self.maps.get(&old_map) {
                    map.broadcast(S2cMsg::NpcDespawned { id: old_pet.id });
                }
            }
        }
        let Some(map) = self.maps.get_mut(&player.map) else {
            return false;
        };
        let chr_file = template.chr_file.clone();
        let mut pet = source_instance(
            template,
            &format!("pet/{}", player.name),
            EntityKind::Pet,
            &chr_file,
            direction,
            EntityInteraction::Unspecified,
            0,
            0,
            0,
            false,
            x,
            y,
            NpcSpawnProvenance::default(),
        );
        pet.owner_name = player.name.clone();
        pet.pet_species = pet_species;
        pet.transmog_skin = transmog_skin;
        pet.hp = item.pet_life.min(pet.template.life_max).max(0);
        pet.state = state;
        pet.owned_target_id = target;
        let view = npc_view(&pet);
        map.push_npc(pet);
        map.broadcast(if same_map_instance && !revived {
            S2cMsg::NpcChanged { npc: view }
        } else {
            S2cMsg::NpcSpawned { npc: view }
        });
        self.owned_pet_maps
            .insert(player.name.clone(), player.map.clone());
        true
    }

    pub(crate) fn remove_owned_pet(&mut self, owner_name: &str) -> bool {
        let Some((map_id, pet)) = self.take_owned_pet(owner_name) else {
            return false;
        };
        if let Some(map) = self.maps.get(&map_id) {
            map.broadcast(S2cMsg::NpcDespawned { id: pet.id });
        }
        true
    }

    /// Destroy the one connection-transient source summon. This is called
    /// only after the authenticated session token wins disconnect ownership.
    pub(crate) fn remove_owned_summon(&mut self, owner_name: &str) -> bool {
        let Some((map_id, summon)) = self.take_owned_summon(owner_name) else {
            return false;
        };
        if let Some(map) = self.maps.get(&map_id) {
            map.broadcast(S2cMsg::NpcDespawned { id: summon.id });
        }
        true
    }

    /// Mirror the local `RecvSpcDie` mutation after the owner's durable death
    /// commits. The source keeps the embedded summon slot and its life/state,
    /// but clears its current combat object so a queued or retained attack
    /// cannot outlive the owner.
    pub(crate) fn clear_owned_summon_target_on_owner_death(
        &mut self,
        owner_name: &str,
        map_id: &str,
    ) -> bool {
        let Some(map) = self.maps.get_mut(map_id) else {
            return false;
        };
        let Some(index) = map.npc_index.find_summon_mut(&map.npcs, owner_name) else {
            return false;
        };
        let summon = &mut map.npcs[index];
        let changed = !summon.owned_target_id.is_empty();
        summon.owned_target_id.clear();
        changed
    }

    /// Mirror `DelFromNpcList` after a character death has durably committed.
    ///
    /// The selected server removes the dead character's accumulated entry
    /// from every wounded, living map NPC. Merely leaving the map or
    /// disconnecting does not call this routine, so those stale entries stay
    /// in `m_SpcList` and can still retain the maximum-damage position while
    /// being ineligible for delivery at kill time.
    pub(crate) fn remove_player_contributions_on_death(
        &mut self,
        player_name: &str,
        map_id: &str,
    ) -> usize {
        let Some(map) = self.maps.get_mut(map_id) else {
            return 0;
        };
        let mut removed = 0;
        for npc in &mut map.npcs {
            if npc.state == EntityState::Dead || npc.hp == npc.template.life_max {
                continue;
            }
            let before = npc.contributions.len();
            npc.contributions
                .retain(|entry| entry.player_name != player_name);
            removed += before.saturating_sub(npc.contributions.len());
        }
        removed
    }

    /// Replace `KsSpc::m_Summon` after the enclosing source task has crossed
    /// its save boundary. A same-map replacement is one summon-new packet
    /// with the stable owner identity; it is not a delete/new pair.
    pub(super) fn replace_owned_summon(&mut self, intent: crate::summons::SourceSummonIntent) {
        let Some(owner) = self.online.get(&intent.owner_name).cloned() else {
            return;
        };
        let destination_map = owner.map.clone();
        let (x, y, direction) = if destination_map == intent.map_id {
            (intent.x, intent.y, intent.direction)
        } else {
            // A future script may summon and then travel in one transaction.
            // The source slot follows its owner; do not publish an orphan on
            // the already-left invocation map.
            (
                owner.x.saturating_sub(32),
                owner.y.saturating_sub(16),
                owner.move_direction,
            )
        };

        while let Some((old_map, old)) = self.take_owned_summon(&intent.owner_name) {
            if old_map != destination_map {
                if let Some(map) = self.maps.get(&old_map) {
                    map.broadcast(S2cMsg::NpcDespawned { id: old.id });
                }
            }
        }

        let Some(map) = self.maps.get_mut(&destination_map) else {
            tracing::warn!(
                owner = %intent.owner_name,
                map = %destination_map,
                "source Summon requested an unloaded owner map"
            );
            return;
        };
        let spawn_id = format!("summon/{}", intent.owner_name);
        let chr_file = intent.template.chr_file.clone();
        let mut summon = source_instance(
            intent.template,
            &spawn_id,
            EntityKind::Summon,
            &chr_file,
            direction,
            EntityInteraction::Unspecified,
            0,
            0,
            0,
            false,
            x,
            y,
            NpcSpawnProvenance::default(),
        );
        let owner_name = intent.owner_name;
        summon.owner_name = owner_name.clone();
        let event = S2cMsg::NpcSpawned {
            npc: npc_view(&summon),
        };
        map.push_npc(summon);
        map.broadcast(event);
        self.owned_summon_maps.insert(owner_name, destination_map);
    }

    /// Move the living runtime slot with its owner after a committed map
    /// transition. The selected client retains coordinates across LeaveMap,
    /// then performs its exact >800/>600 FlyToSpc check on the new map.
    pub(crate) fn transition_owned_summon(
        &mut self,
        owner_name: &str,
        destination_map: &str,
        owner_x: u16,
        owner_y: u16,
        owner_direction: u8,
    ) {
        let Some((old_map, mut summon)) = self.take_owned_summon(owner_name) else {
            return;
        };
        if let Some(map) = self.maps.get(&old_map) {
            map.broadcast(S2cMsg::NpcDespawned {
                id: summon.id.clone(),
            });
        }
        // `NpcInstance::is_alive` also treats a nonzero map-NPC relive timer as
        // dead. The source summon slot is not a reliving map NPC: LeaveMap and
        // nearby introductions gate it on current life instead. Preserve a
        // living summon even if unrelated lifecycle state is nonzero.
        if summon.hp == 0 {
            return;
        }

        // Close follow (`owned_follow`): the summon always lands beside its
        // owner on the new map. The original kept its old coordinates unless
        // they were more than 800 x 600 from the owner's landing point.
        if let Some((candidate_x, candidate_y)) = source_owned_warp_destination(
            destination_map,
            owner_x,
            owner_y,
            owner_direction,
            &self.data.passability,
        ) {
            summon.x = candidate_x;
            summon.y = candidate_y;
            summon.home_x = candidate_x;
            summon.home_y = candidate_y;
            summon.state = EntityState::Stand;
        }

        let Some(map) = self.maps.get_mut(destination_map) else {
            return;
        };
        let owner_name = summon.owner_name.clone();
        let event = S2cMsg::NpcSpawned {
            npc: npc_view(&summon),
        };
        map.push_npc(summon);
        map.broadcast(event);
        if !owner_name.is_empty() {
            self.owned_summon_maps
                .insert(owner_name, destination_map.to_string());
        }
    }
}
