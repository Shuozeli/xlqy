use super::*;

impl PlayerTaskHost<'_> {
    pub(super) fn invoke_npc_pet(
        &mut self,
        instruction: &IrInstruction,
        variables: &mut SourceVarList,
    ) -> Result<HostControl> {
        match instruction.host_name.as_str() {
            "GetNpcNum" => {
                let (npc_name, target) = source_near_npc_arguments(instruction)?;
                let value = self.source_npc_present(&self.player.map, &npc_name, true)?;
                variables.insert(target, i64::from(value));
            }
            "CheckNpcPos" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 2,
                    "CheckNpcPos requires a name and result variable"
                );
                let npc_name = source_scanned_string_argument(instruction, 0, false)?;
                let target = argument_variable(instruction, 1)?.to_string();
                let maps = self
                    .maps
                    .ok_or_else(|| anyhow!("CheckNpcPos requires authoritative world maps"))?;
                // KmObjList::FindDispName stops at the first exact display
                // name. The client function then applies only its strict
                // 800-by-600 position rectangle; it does not inspect death or
                // action state and does not continue to later duplicates.
                let value = maps
                    .get(&self.player.map)
                    .and_then(|map| map.npcs.iter().find(|npc| npc.template.name == npc_name))
                    .is_some_and(|npc| {
                        npc.x.abs_diff(self.player.x) < 800 && npc.y.abs_diff(self.player.y) < 600
                    });
                variables.insert(target, i64::from(value));
            }
            "GetNpc" => {
                let npc_name = source_scanned_string_argument(instruction, 0, false)?;
                let target = argument_variable(instruction, 1)?.to_string();
                let value = self.source_npc_present(&self.player.map, &npc_name, false)?;
                variables.insert(target, i64::from(value));
            }
            "GetMapNpc" => {
                let map_query = source_scanned_string_argument(instruction, 0, false)?;
                let npc_name = source_scanned_string_argument(instruction, 1, false)?;
                let target = argument_variable(instruction, 2)?.to_string();
                let map_id = self
                    .portals
                    .ok_or_else(|| anyhow!("GetMapNpc requires the source map catalogue"))?
                    .resolve_source_map_name(&map_query);
                let value = match map_id {
                    Some(map_id) => self.source_npc_present(map_id, &npc_name, false)?,
                    None => false,
                };
                variables.insert(target, i64::from(value));
            }
            "SpcInTrap" => {
                let portals = self.portals.ok_or_else(|| {
                    anyhow!("SpcInTrap requires the source map-interaction catalogue")
                })?;
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    i64::from(portals.contains_trap(
                        &self.player.map,
                        self.player.x,
                        self.player.y,
                    )),
                );
            }
            "NpcAttack" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "NpcAttack requires one source NPC name"
                );
                // `GetParamStr` scans only quoted text. The one selected call
                // written as `NpcAttack($魔界守门犬)` therefore reaches NUL and
                // performs no lookup in the Windows client.
                let npc_name = instruction.arguments[0]
                    .string()
                    .map_or_else(String::new, |value| {
                        value.split('"').next().unwrap_or(value).to_string()
                    });
                if !npc_name.is_empty() {
                    self.world_actions.push(TaskWorldAction::NpcAttackPlayer {
                        map_id: self.player.map.clone(),
                        npc_name,
                        player_name: self.player.name.clone(),
                    });
                }
            }
            "HideNpc" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "HideNpc requires one source NPC name"
                );
                self.world_actions.push(TaskWorldAction::HideNpc {
                    map_id: self.player.map.clone(),
                    npc_name: source_string_argument(instruction, 0)?.to_string(),
                    player_name: self.player.name.clone(),
                });
            }
            "RandomNpcPos" => {
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "RandomNpcPos requires one source NPC name"
                );
                self.world_actions.push(TaskWorldAction::RandomizeNearNpc {
                    map_id: self.player.map.clone(),
                    npc_name: source_string_argument(instruction, 0)?.to_string(),
                    player_name: self.player.name.clone(),
                });
            }
            "GetBodyChange" => {
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    i64::from(self.player.cloth_appearance >> 8),
                );
                variables.insert(
                    argument_variable(instruction, 1)?.to_string(),
                    i64::from(self.player.cloth_appearance & 0xff),
                );
            }
            "ChangeBody" => {
                let body = argument_integer(instruction, 0, variables)?;
                let maximum = argument_integer(instruction, 1, variables)?;
                anyhow::ensure!(
                    (0..=255).contains(&body),
                    "ChangeBody body id is outside the source byte"
                );
                anyhow::ensure!(
                    (1..=255).contains(&maximum),
                    "ChangeBody cloth maximum is outside 1..=255"
                );
                let cloth = rand::thread_rng().gen_range(1..=maximum);
                self.set_source_body_appearance(((body as u16) << 8) | cloth as u16);
            }
            "SetBody" => {
                let body = argument_integer(instruction, 0, variables)?;
                let cloth = argument_integer(instruction, 1, variables)?;
                anyhow::ensure!(
                    (0..=255).contains(&body),
                    "SetBody body id is outside the source byte"
                );
                anyhow::ensure!(
                    (0..=255).contains(&cloth),
                    "SetBody cloth id is outside the source byte"
                );
                self.set_source_body_appearance(((body as u16) << 8) | cloth as u16);
            }
            "RevertBody" => self.revert_source_body()?,
            "GetItemNum" => {
                // The scripts only ask to see whether what they give fits, with
                // limits for the original 40-slot bag (`Equip.cpp:154`):
                // `$Num > 38` means "fewer than two free slots". They get the
                // number a 40-slot bag with as many free slots would show.
                let bag = &self.player.inventory.bag;
                let free = bag.iter().filter(|slot| slot.is_none()).count();
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    i64::try_from(Inventory::BAG_PAGE_SLOTS.saturating_sub(free))
                        .context("carried item count outside source integer")?,
                );
            }
            "GetCombItemNum" => {
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    i64::try_from(self.player.inventory.craft.iter().flatten().count())
                        .context("combination item count outside source integer")?,
                );
            }
            "GetPetFaith" | "GetPetLevel" | "CmpPetLevel" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "{} is a server-runtime source host",
                    instruction.host_name
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "{} requires one result variable",
                    instruction.host_name
                );
                let target = argument_variable(instruction, 0)?.to_string();
                let Some(item) = source_comb_item(self.player) else {
                    // The C++ wrappers leave the result VM variable untouched
                    // when m_CombItem is empty.
                    return Ok(HostControl::Continue);
                };
                let value = match instruction.host_name.as_str() {
                    "GetPetFaith" => i64::from(item.pet_faith),
                    "GetPetLevel" => i64::from(item.pet_level),
                    "CmpPetLevel" => i64::from(self.player.level) - i64::from(item.pet_level),
                    _ => unreachable!("matched pet query host"),
                };
                variables.insert(target, value);
            }
            "GetCombItemKind" => {
                if let Some(item) = source_comb_item(self.player) {
                    variables.insert(
                        argument_variable(instruction, 0)?.to_string(),
                        i64::from(item.kind),
                    );
                }
            }
            "GetItemName" => {
                let value = source_comb_item(self.player)
                    .map_or_else(String::new, |item| item.name.clone());
                variables.insert_text(argument_variable(instruction, 0)?.to_string(), value);
            }
            "GetItemClass" => {
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    source_comb_item(self.player).map_or(0, |item| i64::from(item.item_class)),
                );
            }
            "GetItemQuality" => {
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    source_comb_item(self.player).map_or(0, |item| i64::from(item.quality)),
                );
            }
            "GetItemMaster" => {
                if let Some(item) = source_comb_item(self.player) {
                    variables.insert(
                        argument_variable(instruction, 0)?.to_string(),
                        i64::from(item.bound),
                    );
                }
            }
            "GetItemStar" => {
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    source_comb_item(self.player).map_or(0, |item| i64::from(item.enchant)),
                );
            }
            "GetItemAppe" => {
                let flag = i32::try_from(argument_integer(instruction, 1, variables)?)
                    .context("GetItemAppe flag outside source integer")?
                    as u32;
                let present = source_comb_item(self.player)
                    .is_some_and(|item| item.appearance_flags & flag != 0);
                variables.insert(
                    argument_variable(instruction, 0)?.to_string(),
                    i64::from(present),
                );
            }
            "AddNpc" => {
                let npc_name = source_string_argument(instruction, 0)?.to_string();
                self.world_actions.push(TaskWorldAction::Spawn(
                    crate::death_scripts::SourceSpawnIntent {
                        npc_name,
                        count: 1,
                        location: crate::death_scripts::SourceSpawnLocation::AroundPlayer {
                            map_id: self.player.map.clone(),
                            x: self.player.x,
                            y: self.player.y,
                        },
                    },
                ));
            }
            "Summon" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "Summon is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 2,
                    "Summon requires one skill path and one source integer"
                );
                let source_path = source_scanned_string_argument(instruction, 0, false)?;
                let (encoded, _, had_errors) = encoding_rs::GBK.encode(&source_path);
                anyhow::ensure!(
                    !had_errors && encoded.len() <= 70,
                    "Summon skill path exceeds the source 70-byte scanner buffer"
                );
                // GmSummon initializes Level=1 before GetParamInt scans it.
                let level = i32::try_from(source_scanned_integer_or(instruction, 1, 1))
                    .context("Summon skill level outside source integer")?;
                let catalogue = self
                    .skills
                    .ok_or_else(|| anyhow!("Summon requires the source skill catalogue"))?;
                anyhow::ensure!(
                    !catalogue.summons.is_empty(),
                    "Summon requires the selected source summon catalogue"
                );
                let intent = catalogue.summons.resolve_intent(
                    &self.player.name,
                    self.player.level,
                    &self.player.map,
                    self.player.x,
                    self.player.y,
                    self.player.move_direction,
                    &source_path,
                    level,
                )?;
                self.world_actions
                    .push(TaskWorldAction::ReplaceSummon(intent));
            }
            "AddPosNpc" => {
                let npc_name = source_string_argument(instruction, 0)?.to_string();
                let x = u16::try_from(argument_integer(instruction, 1, variables)?)
                    .context("AddPosNpc x outside source coordinate range")?;
                let y = u16::try_from(argument_integer(instruction, 2, variables)?)
                    .context("AddPosNpc y outside source coordinate range")?;
                self.world_actions.push(TaskWorldAction::Spawn(
                    crate::death_scripts::SourceSpawnIntent {
                        npc_name,
                        count: 1,
                        location: crate::death_scripts::SourceSpawnLocation::FixedMap {
                            map_id: self.player.map.clone(),
                            x,
                            y,
                        },
                    },
                ));
            }
            "AddMapNpc" => {
                let map_id = source_string_argument(instruction, 0)?.to_string();
                let npc_name = source_string_argument(instruction, 1)?.to_string();
                let count =
                    u32::try_from(argument_integer_or(instruction, 2, variables, 1)?.max(0))
                        .context("AddMapNpc count outside u32")?;
                self.world_actions.push(TaskWorldAction::Spawn(
                    crate::death_scripts::SourceSpawnIntent {
                        npc_name,
                        count,
                        location: crate::death_scripts::SourceSpawnLocation::RandomMap { map_id },
                    },
                ));
            }
            "AddMapNpcPos" => {
                let map_id = source_string_argument(instruction, 0)?.to_string();
                let npc_name = source_string_argument(instruction, 1)?.to_string();
                let x = u16::try_from(argument_integer_or(instruction, 2, variables, 320)?)
                    .context("AddMapNpcPos x outside source coordinate range")?;
                let y = u16::try_from(argument_integer_or(instruction, 3, variables, 240)?)
                    .context("AddMapNpcPos y outside source coordinate range")?;
                self.world_actions.push(TaskWorldAction::Spawn(
                    crate::death_scripts::SourceSpawnIntent {
                        npc_name,
                        count: 1,
                        location: crate::death_scripts::SourceSpawnLocation::FixedMap {
                            map_id,
                            x,
                            y,
                        },
                    },
                ));
            }
            "DeleteNpc" => {
                self.world_actions.push(TaskWorldAction::DeleteNpcs {
                    map_id: self.player.map.clone(),
                    npc_name: source_string_argument(instruction, 0)?.to_string(),
                });
            }
            "DelMapNpc" => {
                self.world_actions.push(TaskWorldAction::DeleteNpcs {
                    map_id: source_string_argument(instruction, 0)?.to_string(),
                    npc_name: source_string_argument(instruction, 1)?.to_string(),
                });
            }
            "SetItemName" => {
                let name = source_string_argument(instruction, 0)?;
                if let Some(current) = source_comb_item(self.player) {
                    let items = self
                        .items
                        .ok_or_else(|| anyhow!("SetItemName requires the source item catalogue"))?;
                    let definition = items
                        .definition(name)
                        .ok_or_else(|| anyhow!("SetItemName references unknown item '{name}'"))?;
                    if let Some(current) = items.definition(&current.name) {
                        gear_class::ensure_same_class(current, definition)?;
                    }
                    let item = source_comb_item_mut(self.player).expect("checked combination item");
                    item.name = name.to_string();
                    reload_source_comb_item(item, definition)?;
                    self.mark_comb_item_mutated();
                }
            }
            "AddItemClass" => {
                let delta = i32::try_from(argument_integer(instruction, 0, variables)?)
                    .context("AddItemClass value outside source integer")?;
                if let Some(definition) = source_comb_item_definition(self.player, self.items)? {
                    let item = source_comb_item_mut(self.player).expect("located combination item");
                    let next = item
                        .item_class
                        .checked_add(delta)
                        .context("AddItemClass overflow")?;
                    if next <= 3 {
                        item.item_class = next;
                        reload_source_comb_item(item, definition)?;
                        self.mark_comb_item_mutated();
                    }
                }
            }
            "AddPetFaith" | "SetPetFaith" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "{} is registered only by the selected server VM",
                    instruction.host_name
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "{} requires one source integer",
                    instruction.host_name
                );
                let value = i32::try_from(source_scanned_integer_or(instruction, 0, 0))
                    .context("pet faith outside source integer")?;
                let Some(item) = source_comb_item(self.player) else {
                    return Ok(HostControl::Continue);
                };
                if !source_pet_item_kind(item) {
                    return Ok(HostControl::Continue);
                }
                let item = source_comb_item_mut(self.player).expect("checked pet item");
                item.pet_faith = if instruction.host_name == "SetPetFaith" {
                    value
                } else {
                    item.pet_faith.wrapping_add(value)
                };
                let definition = self
                    .items
                    .ok_or_else(|| anyhow!("pet faith mutation requires the source catalogue"))?
                    .definition(&item.name)
                    .ok_or_else(|| {
                        anyhow!(
                            "pet item '{}' is absent from the source catalogue",
                            item.name
                        )
                    })?;
                reload_source_comb_item(item, definition)?;
                self.mark_comb_item_mutated();
            }
            "AddPetExp" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "AddPetExp is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "AddPetExp requires one source integer"
                );
                let value = i64::from(
                    i32::try_from(source_scanned_integer_or(instruction, 0, 0))
                        .context("pet experience outside source integer")?,
                );
                let Some(item) = source_comb_item(self.player) else {
                    return Ok(HostControl::Continue);
                };
                if !source_pet_item_kind(item) {
                    return Ok(HostControl::Continue);
                }
                let item = source_comb_item_mut(self.player).expect("checked pet item");
                item.pet_exp = item
                    .pet_exp
                    .checked_add(value)
                    .context("pet experience overflow")?;
                while item.pet_exp >= source_pet_exp_threshold(item)? {
                    item.pet_level = item
                        .pet_level
                        .checked_add(1)
                        .context("pet level overflow")?;
                    if item.pet_faith < 150 {
                        item.pet_faith += 1;
                    }
                }
                let definition = self
                    .items
                    .ok_or_else(|| {
                        anyhow!("pet experience mutation requires the source catalogue")
                    })?
                    .definition(&item.name)
                    .ok_or_else(|| {
                        anyhow!(
                            "pet item '{}' is absent from the source catalogue",
                            item.name
                        )
                    })?;
                reload_source_comb_item(item, definition)?;
                self.mark_comb_item_mutated();
            }
            "SetPetLevel" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "SetPetLevel is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "SetPetLevel requires one source integer"
                );
                let value = source_scanned_integer_or(instruction, 0, 0);
                let level = u8::try_from(value).context("pet level outside source byte")?;
                let Some(item) = source_comb_item(self.player) else {
                    return Ok(HostControl::Continue);
                };
                if !source_pet_item_kind(item) {
                    return Ok(HostControl::Continue);
                }
                let item = source_comb_item_mut(self.player).expect("checked pet item");
                item.pet_level = level;
                item.pet_exp = source_pet_exp_threshold(item)?;
                let definition = self
                    .items
                    .ok_or_else(|| anyhow!("pet level mutation requires the source catalogue"))?
                    .definition(&item.name)
                    .ok_or_else(|| {
                        anyhow!(
                            "pet item '{}' is absent from the source catalogue",
                            item.name
                        )
                    })?;
                reload_source_comb_item(item, definition)?;
                self.mark_comb_item_mutated();
            }
            "RelivePet" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "RelivePet is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "RelivePet requires one source integer"
                );
                let percent = i32::try_from(source_scanned_integer_or(instruction, 0, 0))
                    .context("pet revival percentage outside source integer")?;
                let items = self
                    .items
                    .ok_or_else(|| anyhow!("RelivePet requires the source item catalogue"))?;
                let mut revived = false;
                for index in self.player.inventory.source_ordered_bag_indices() {
                    if let Some(item) = self
                        .player
                        .inventory
                        .bag
                        .get_mut(index)
                        .and_then(Option::as_mut)
                    {
                        revived |= source_relive_pet_item(item, percent, items)?;
                    }
                }
                for index in self.player.inventory.source_ordered_quick_indices() {
                    if let Some(item) = self
                        .player
                        .inventory
                        .quick
                        .get_mut(index)
                        .and_then(Option::as_mut)
                    {
                        revived |= source_relive_pet_item(item, percent, items)?;
                    }
                }
                for item in self.player.inventory.equip.iter_mut().flatten() {
                    revived |= source_relive_pet_item(item, percent, items)?;
                }
                if revived {
                    self.mutated = true;
                    self.effects.inventory_changed = true;
                }
            }
            "SetItemClass" => {
                let value = i32::try_from(argument_integer(instruction, 0, variables)?)
                    .context("SetItemClass value outside source integer")?;
                if let Some(definition) = source_comb_item_definition(self.player, self.items)? {
                    let item = source_comb_item_mut(self.player).expect("located combination item");
                    item.item_class = value;
                    if item.kind == 8 {
                        let level = i64::from(item.pet_level);
                        item.pet_exp = level
                            .checked_mul(level)
                            .and_then(|value| value.checked_mul(level))
                            .and_then(|value| value.checked_mul(i64::from(item.item_class) + 1))
                            .context("SetItemClass pet experience overflow")?;
                    }
                    reload_source_comb_item(item, definition)?;
                    self.mark_comb_item_mutated();
                }
            }
            "SetItemQuality" => {
                let value = i32::try_from(argument_integer(instruction, 0, variables)?)
                    .context("SetItemQuality value outside source integer")?;
                if let Some(definition) = source_comb_item_definition(self.player, self.items)? {
                    let item = source_comb_item_mut(self.player).expect("located combination item");
                    item.quality = value;
                    reload_source_comb_item(item, definition)?;
                    self.mark_comb_item_mutated();
                }
            }
            "SetItemMaster" => {
                let value = argument_integer(instruction, 0, variables)? != 0;
                if let Some(definition) = source_comb_item_definition(self.player, self.items)? {
                    let item = source_comb_item_mut(self.player).expect("located combination item");
                    item.bound = value;
                    reload_source_comb_item(item, definition)?;
                    self.mark_comb_item_mutated();
                }
            }
            "AddItemAppe" => {
                let value = i32::try_from(argument_integer(instruction, 0, variables)?)
                    .context("AddItemAppe value outside source integer")?
                    as u32;
                if let Some(definition) = source_comb_item_definition(self.player, self.items)? {
                    let item = source_comb_item_mut(self.player).expect("located combination item");
                    item.appearance_flags |= value;
                    reload_source_comb_item(item, definition)?;
                    self.mark_comb_item_mutated();
                }
            }
            "SetItemWuXing" => {
                let value = source_wu_xing(argument_integer(instruction, 0, variables)?)?;
                if let Some(item) = source_comb_item_mut(self.player) {
                    item.wu_xing = value;
                    self.mark_comb_item_mutated();
                }
            }
            "RandItemWuXing" => {
                if let Some(item) = source_comb_item_mut(self.player) {
                    item.wu_xing = source_wu_xing(rand::thread_rng().gen_range(1..=5))?;
                    self.mark_comb_item_mutated();
                }
            }
            "TurnItemWuXing" => {
                if let Some(item) = source_comb_item_mut(self.player) {
                    item.wu_xing = turn_source_wu_xing(item.wu_xing);
                    self.mark_comb_item_mutated();
                }
            }
            "SetItemDate" => {
                let days = i32::try_from(argument_integer_or(instruction, 0, variables, 0)?)
                    .context("SetItemDate value outside i32")?;
                anyhow::ensure!(days >= 0, "SetItemDate cannot use a negative duration");
                self.item_profile.expires_at_day = if days == 0 {
                    0
                } else {
                    crate::inventory::source_local_day()
                        .checked_add(days)
                        .ok_or_else(|| anyhow!("SetItemDate would overflow the source date"))?
                };
            }
            "AddItemDate" => {
                let threshold = source_scanned_string_argument(instruction, 0, false)?;
                let days = i32::try_from(source_scanned_integer_or(instruction, 1, 0))
                    .context("AddItemDate value outside source integer")?;
                let now = chrono::Local::now().naive_local();
                let old = if self.player.task_state.source_day == 0 {
                    // RecvCharData supplies this exact fallback when Task/日期
                    // is absent or shorter than eight bytes.
                    chrono::NaiveDate::from_ymd_opt(2000, 1, 1)
                        .expect("valid source fallback date")
                        .and_time(chrono::NaiveTime::MIN)
                } else {
                    crate::inventory::date_from_day_number(self.player.task_state.source_day)
                        .map(|date| date.and_time(chrono::NaiveTime::MIN))
                        .unwrap_or(now)
                };
                let then = source_date_time_or(&threshold, now);
                if old < then {
                    let shifted =
                        crate::inventory::shift_source_item_dates(&mut self.player.inventory, days)
                            .map_err(|error| anyhow!("AddItemDate rejected: {error}"))?;
                    if shifted != 0 {
                        self.mutated = true;
                        self.effects.inventory_changed = true;
                    }
                }
            }
            "SetItemFlag" => {
                self.item_profile.cash_shop =
                    argument_integer_or(instruction, 0, variables, 0)? != 0;
            }
            _ => unreachable!("unrouted host {}", instruction.host_name),
        }
        Ok(HostControl::Continue)
    }
}
