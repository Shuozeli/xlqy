use super::*;

impl PlayerTaskHost<'_> {
    pub(super) fn invoke_items_rewards(
        &mut self,
        instruction: &IrInstruction,
        variables: &mut SourceVarList,
    ) -> Result<HostControl> {
        match instruction.host_name.as_str() {
            "DropItem" => {
                let section = source_scanned_string_argument(instruction, 0, false)?;
                let maps = self
                    .maps
                    .ok_or_else(|| anyhow!("DropItem requires the authoritative world maps"))?;
                if !maps.contains_key(&self.player.map) {
                    // `SpcDropItem` returns before looking up the section when
                    // the character has no current `KsMap`.
                    return Ok(HostControl::Continue);
                }
                let drops = self
                    .drops
                    .as_deref_mut()
                    .ok_or_else(|| anyhow!("DropItem requires the source drop catalogue"))?;
                if !drops.has_player_section(&section) {
                    // `SpcDropItem` returns silently when `DropItem.txt` has no
                    // exact section with this name.
                    return Ok(HostControl::Continue);
                }
                let items = self
                    .items
                    .ok_or_else(|| anyhow!("DropItem requires the source item catalogue"))?;
                let mut rng = rand::thread_rng();
                let Some(item_name) = drops.roll_player(&section, &mut rng) else {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("没有物品").into());
                    return Ok(HostControl::Continue);
                };
                let effective_item_name = if REMOVED_V3_SHARD_ITEMS.contains(&item_name.as_str()) {
                    xlqy3_shared::tr!("强化宝石")
                } else {
                    item_name.as_str()
                };
                let item = items.new_player_script_drop_slot(effective_item_name, &mut rng)?;
                // `SpcDropItem` (GameServer GameMain.cpp:5743-5753) appends to
                // an empty `m_PickItem` and sends `NM_SPC_GET_ITEM`; the client's
                // `RecvSpcGetItem` (GameClient GameMain.cpp:2355-2376) merges it
                // into the carry bag, else places it in a free slot, and only a
                // full bag leaves it on the cursor (or destroys it while the
                // assistant runs). Never hand an opened 药包 straight to the
                // cursor. A non-empty `m_PickItem` (a held or hidden pick node)
                // drops the item at the player's feet instead.
                if self.player.inventory.cursor.is_none()
                    && self.player.inventory.pending_pick_items.is_empty()
                {
                    crate::inventory::receive_source_item(&mut self.player.inventory, items, item)
                        .map_err(|error| anyhow!("DropItem receipt rejected: {error}"))?;
                    self.mutated = true;
                    self.effects.inventory_changed = true;
                } else {
                    let x = (i32::from(self.player.x) + rng.gen_range(-64..=64))
                        .clamp(0, i32::from(u16::MAX)) as u16;
                    let y = (i32::from(self.player.y) + rng.gen_range(-32..=32))
                        .clamp(0, i32::from(u16::MAX)) as u16;
                    self.world_actions.push(TaskWorldAction::DropFloorItem {
                        map_id: self.player.map.clone(),
                        item,
                        x,
                        y,
                        owner: self.player.name.clone(),
                    });
                }
            }
            "GiveItem" => {
                let items = self
                    .items
                    .ok_or_else(|| anyhow!("GiveItem requires the source item catalogue"))?;
                let name = source_string_argument(instruction, 0)?;
                // User decision 2026-11-19 ("飞升礼包都干掉"): the 飞升丹 scripts keep
                // their next 飞升丹 / 强化宝石 grants but no longer hand out the
                // 飞升礼包 boxes (their 经验丹 grants are removed at load since
                // 2026-11-22, `ascension_exp_pills`).
                if !REMOVED_ASCENSION_PACKS.contains(&name) {
                    let effective_name = if REMOVED_V3_SHARD_ITEMS.contains(&name) {
                        xlqy3_shared::tr!("强化宝石")
                    } else {
                        name
                    };
                    let quantity =
                        u16::try_from(argument_integer_or(instruction, 1, variables, 1)?)
                            .context("GiveItem quantity outside u16")?;
                    let mut item = items.new_source_slot(effective_name, quantity)?;
                    item.bound = argument_integer_or(instruction, 2, variables, 0)? != 0;
                    apply_task_item_profile(&mut item, &self.item_profile);
                    self.receive_script_reward_item(items, item, "GiveItem")?;
                    self.mutated = true;
                    self.effects.inventory_changed = true;
                }
            }
            "GiveItemToAll" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "GiveItemToAll is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    (1..=3).contains(&instruction.arguments.len()),
                    "GiveItemToAll requires one to three source arguments"
                );
                let items = self
                    .items
                    .ok_or_else(|| anyhow!("GiveItemToAll requires the source item catalogue"))?;
                let online = self
                    .online_players
                    .ok_or_else(|| anyhow!("GiveItemToAll requires the accepted-link snapshot"))?;
                // GmFuncGiveItemToAll initializes Num=1 and Bind=1 before
                // replaying the shared scanner. Name[100] is nevertheless
                // filled by GetParamStr(Name, 20), so only 19 CP936 bytes are
                // copied and the remaining arguments continue from that same
                // capped cursor.
                let name = source_scanned_string_argument(instruction, 0, false)?;
                let quantity = i32::try_from(source_scanned_integer_or(instruction, 1, 1))
                    .context("GiveItemToAll quantity outside source integer")?;
                anyhow::ensure!(
                    (1..=i32::from(crate::items::SOURCE_STACK_LIMIT)).contains(&quantity),
                    "unsupported selected GiveItemToAll quantity {quantity}"
                );
                let quantity =
                    u16::try_from(quantity).expect("validated source global item quantity");
                let bound = source_scanned_integer_or(instruction, 2, 1) != 0;
                // Validate the selected identity even if no admitted
                // connection happens to exist at this instant.
                items
                    .definition(&name)
                    .ok_or_else(|| anyhow!("GiveItemToAll references unknown item '{name}'"))?;

                let recipients = online
                    .players
                    .iter()
                    .map(|player| TaskGlobalItemRecipient {
                        name: player.name.clone(),
                        receive: true,
                        connected: true,
                    })
                    .collect::<Vec<_>>();
                let grant = TaskGlobalItemGrant {
                    name: name.clone(),
                    quantity,
                    bound,
                    cash_shop: self.item_profile.cash_shop,
                    expires_at_day: self.item_profile.expires_at_day,
                };
                let mut actor_audit = None;
                if recipients
                    .iter()
                    .any(|recipient| recipient.name == self.player.name)
                {
                    let mut item = items.new_source_slot(&name, quantity)?;
                    item.bound = bound;
                    apply_task_item_profile(&mut item, &self.item_profile);
                    actor_audit = source_item_audit_from_slot(
                        xlqy3_shared::tr!("任务奖励"),
                        &self.player.name,
                        &item,
                    );
                    crate::inventory::receive_source_item(&mut self.player.inventory, items, item)
                        .map_err(|error| anyhow!("GiveItemToAll actor grant rejected: {error}"))?;
                    self.mutated = true;
                    self.effects.inventory_changed = true;
                }
                self.world_actions
                    .push(TaskWorldAction::GlobalItem(TaskGlobalItemIntent {
                        recipients,
                        grant,
                        actor_name: self.player.name.clone(),
                        actor_audit,
                        owner_scope: TaskGlobalItemOwnerScope::AcceptedConnections,
                    }));
            }
            "AddItemToGroup" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "AddItemToGroup is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 2,
                    "AddItemToGroup requires map and item arguments"
                );
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("AddItemToGroup requires the immutable world snapshot")
                })?;
                // The wrapper scans both capped strings through one source
                // cursor before calling TMainForm::AddItemToGroup.
                let scanned = source_capped_strings(instruction, &[20, 20])?;
                let map_query = scanned.first().cloned().unwrap_or_default();
                let item_name = scanned.get(1).cloned().unwrap_or_default();
                let Some(map_id) = self
                    .portals
                    .ok_or_else(|| anyhow!("AddItemToGroup requires the source map catalogue"))?
                    .resolve_loaded_map_name(&map_query)
                    .map(str::to_string)
                else {
                    // GetMapByName returns null and the source host is silent.
                    return Ok(HostControl::Continue);
                };
                let Some(guild_name) = self.script_guild_name.as_deref() else {
                    // GmGroup is null when GetSpcGroup did not retain a guild.
                    return Ok(HostControl::Continue);
                };
                let guild = online.guilds.get(guild_name).ok_or_else(|| {
                    anyhow!("AddItemToGroup retained guild '{guild_name}' disappeared")
                })?;
                let items = self
                    .items
                    .ok_or_else(|| anyhow!("AddItemToGroup requires the source item catalogue"))?;
                items.definition(&item_name).ok_or_else(|| {
                    anyhow!("AddItemToGroup references unknown item '{item_name}'")
                })?;
                let map_players = online.map_players.get(&map_id).cloned().unwrap_or_default();
                let map_names: HashSet<&str> = map_players
                    .iter()
                    .map(|player| player.name.as_str())
                    .collect();
                let connected_names: HashSet<&str> = online
                    .players
                    .iter()
                    .map(|player| player.name.as_str())
                    .collect();
                // Windows walks KmSecNode insertion order, then performs an
                // exact map-list name lookup. Do not derive this from the
                // HashMap-backed member-place projection.
                let recipients = guild
                    .members
                    .iter()
                    .filter(|name| map_names.contains(name.as_str()))
                    .map(|name| TaskGlobalItemRecipient {
                        name: name.clone(),
                        receive: true,
                        connected: connected_names.contains(name.as_str()),
                    })
                    .collect::<Vec<_>>();
                if recipients.is_empty() {
                    return Ok(HostControl::Continue);
                }
                let grant = TaskGlobalItemGrant {
                    name: item_name.clone(),
                    quantity: 1,
                    bound: true,
                    cash_shop: self.item_profile.cash_shop,
                    // SetItemDate(0) explicitly clears the source date.
                    expires_at_day: 0,
                };
                let mut actor_audit = None;
                if recipients
                    .iter()
                    .any(|recipient| recipient.name == self.player.name)
                {
                    let mut item = items.new_source_slot(&item_name, 1)?;
                    item.bound = true;
                    apply_task_item_profile(&mut item, &self.item_profile);
                    actor_audit = source_item_audit_from_slot(
                        xlqy3_shared::tr!("任务奖励"),
                        &self.player.name,
                        &item,
                    );
                    crate::inventory::receive_source_item(&mut self.player.inventory, items, item)
                        .map_err(|error| anyhow!("AddItemToGroup actor grant rejected: {error}"))?;
                    self.mutated = true;
                    self.effects.inventory_changed = true;
                }
                self.world_actions
                    .push(TaskWorldAction::GlobalItem(TaskGlobalItemIntent {
                        recipients,
                        grant,
                        actor_name: self.player.name.clone(),
                        actor_audit,
                        owner_scope: TaskGlobalItemOwnerScope::MapPlayers { map_id },
                    }));
            }
            "BuyItemForMap" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "BuyItemForMap is registered only by the selected server VM"
                );
                let maps = self.maps.ok_or_else(|| {
                    anyhow!("BuyItemForMap requires the authoritative world maps")
                })?;
                if !maps.contains_key(&self.player.map) {
                    // The source returns before scanning when `GmSpc->m_Map`
                    // is null.
                    return Ok(HostControl::Continue);
                }
                anyhow::ensure!(
                    instruction.arguments.len() == 3,
                    "BuyItemForMap requires the exact three selected arguments"
                );
                let items = self
                    .items
                    .ok_or_else(|| anyhow!("BuyItemForMap requires the source item catalogue"))?;
                let online = self.online_players.ok_or_else(|| {
                    anyhow!("BuyItemForMap requires the source map-player snapshot")
                })?;
                let name = source_scanned_string_argument(instruction, 0, false)?;
                let cost = i32::try_from(source_scanned_integer_or(instruction, 1, 0))
                    .context("BuyItemForMap cost outside source integer")?;
                let quantity = i32::try_from(source_scanned_integer_or(instruction, 2, 1))
                    .context("BuyItemForMap quantity outside source integer")?;
                anyhow::ensure!(
                    matches!(name.as_str(), "红包" | "喜糖" | "喜球")
                        && cost == 30
                        && quantity == 1,
                    "unsupported selected BuyItemForMap call ({name:?}, {cost}, {quantity})"
                );
                items
                    .definition(&name)
                    .ok_or_else(|| anyhow!("BuyItemForMap references unknown item '{name}'"))?;

                let map_players = online
                    .map_players
                    .get(&self.player.map)
                    .cloned()
                    .unwrap_or_default();
                anyhow::ensure!(
                    map_players
                        .iter()
                        .any(|recipient| recipient.name == self.player.name),
                    "BuyItemForMap actor is absent from the source map-player list"
                );
                let connected = online
                    .players
                    .iter()
                    .map(|player| player.name.as_str())
                    .collect::<HashSet<_>>();
                let recipients = map_players
                    .iter()
                    .map(|recipient| TaskGlobalItemRecipient {
                        name: recipient.name.clone(),
                        receive: recipient.teammate_query.carry_items.len() < Inventory::BAG_SLOTS,
                        connected: connected.contains(recipient.name.as_str()),
                    })
                    .collect::<Vec<_>>();
                let recipient_count = i32::try_from(recipients.len())
                    .context("BuyItemForMap player count outside source integer")?;
                let required = cost.wrapping_mul(quantity).wrapping_mul(recipient_count);
                anyhow::ensure!(
                    required >= 0,
                    "unsupported selected BuyItemForMap negative total {required}"
                );
                let required = u64::try_from(required).expect("validated map item cost");
                if self.player.gold < required {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("你带的钱不够").into());
                    return Ok(HostControl::Continue);
                }

                let before_gold = self.player.gold;
                self.player.gold -= required;
                self.mutated |= self.player.gold != before_gold;
                // `AddSpcGold` publishes its packet even for a zero delta.
                self.effects.gold_changed = true;

                let grant = TaskGlobalItemGrant {
                    name: name.clone(),
                    quantity: u16::try_from(quantity).expect("selected map item quantity"),
                    bound: true,
                    cash_shop: false,
                    expires_at_day: 0,
                };
                let actor_recipient = recipients
                    .iter()
                    .find(|recipient| recipient.name == self.player.name)
                    .expect("validated map item actor");
                let mut actor_audit = None;
                if actor_recipient.receive {
                    anyhow::ensure!(
                        self.player.inventory.bag.iter().flatten().count() < Inventory::BAG_SLOTS,
                        "BuyItemForMap actor carry count changed during one VM advance"
                    );
                    let mut item = items.new_source_slot(&name, grant.quantity)?;
                    item.bound = true;
                    actor_audit = source_item_audit_from_slot(
                        xlqy3_shared::tr!("任务奖励"),
                        &self.player.name,
                        &item,
                    );
                    crate::inventory::receive_source_item(&mut self.player.inventory, items, item)
                        .map_err(|error| anyhow!("BuyItemForMap actor grant rejected: {error}"))?;
                    self.mutated = true;
                    self.effects.inventory_changed = true;
                } else {
                    self.effects
                        .system_messages
                        .push(xlqy3_shared::tr!("物品栏已满").into());
                }
                self.world_actions
                    .push(TaskWorldAction::GlobalItem(TaskGlobalItemIntent {
                        recipients,
                        grant,
                        actor_name: self.player.name.clone(),
                        actor_audit,
                        owner_scope: TaskGlobalItemOwnerScope::MapPlayers {
                            map_id: self.player.map.clone(),
                        },
                    }));
            }
            "AddManageTime" => {
                anyhow::ensure!(
                    self.persist_current_time,
                    "AddManageTime is registered only by the selected server VM"
                );
                anyhow::ensure!(
                    instruction.arguments.len() == 1,
                    "AddManageTime requires one source hour value"
                );
                let hours = i32::try_from(source_scanned_integer_or(instruction, 0, 0))
                    .context("AddManageTime value outside source integer")?;
                anyhow::ensure!(
                    matches!(hours, 1 | 24),
                    "unsupported selected AddManageTime value {hours}"
                );
                // 3.0 has no 离线托管: the item says so and stays in the bag.
                if let Some(item_use) = self.item_use.as_mut() {
                    item_use.consume = false;
                }
                self.effects.system_messages.push(
                    xlqy3_shared::tr!("离线托管已取消，这个物品不能再使用").into(),
                );
            }
            "GiveAwardItem" => {
                let items = self
                    .items
                    .ok_or_else(|| anyhow!("GiveAwardItem requires the source item catalogue"))?;
                // GmFuncGiveAwardItem initializes these scanner defaults
                // before reading the selected source arguments. Its fourth
                // shipped argument is deliberately ignored.
                let interval = i32::try_from(source_scanned_integer_or(instruction, 0, 3_600))
                    .context("GiveAwardItem interval outside source integer")?;
                let name = source_scanned_string_argument(instruction, 1, false)?;
                let quantity_per_interval =
                    i32::try_from(source_scanned_integer_or(instruction, 2, 1))
                        .context("GiveAwardItem quantity outside source integer")?;
                anyhow::ensure!(
                    interval > 0 && quantity_per_interval > 0,
                    "GiveAwardItem requires positive interval and quantity"
                );

                let online = self
                    .player
                    .online_time_secs
                    .wrapping_sub(self.player.award_time_secs);
                let mut complete_intervals = online / interval;
                let maximum_intervals = 100 / quantity_per_interval;
                if complete_intervals > maximum_intervals {
                    complete_intervals = maximum_intervals;
                }
                if complete_intervals > 0 {
                    let quantity = complete_intervals
                        .checked_mul(quantity_per_interval)
                        .ok_or_else(|| anyhow!("GiveAwardItem quantity overflow"))?;
                    let mut item = items.new_source_slot(
                        &name,
                        u16::try_from(quantity)
                            .context("GiveAwardItem quantity outside web inventory")?,
                    )?;
                    item.bound = true;
                    apply_task_item_profile(&mut item, &self.item_profile);
                    self.receive_script_reward_item(items, item, "GiveAwardItem")?;
                    self.player.award_time_secs = self
                        .player
                        .award_time_secs
                        .wrapping_add(complete_intervals.wrapping_mul(interval));
                    self.mutated = true;
                    self.effects.inventory_changed = true;
                }
                self.effects.system_messages.push(xlqy3_shared::tr!(
                    "自从上次领奖后，你共在线{}小时{}分钟",
                    online / 3_600,
                    (online % 3_600) / 60
                ));
            }
            "GiveTaskItem" => {
                let items = self
                    .items
                    .ok_or_else(|| anyhow!("GiveTaskItem requires the source item catalogue"))?;
                let name = source_string_argument(instruction, 0)?;
                let item_class = i32::try_from(argument_integer_or(instruction, 1, variables, 0)?)
                    .context("GiveTaskItem class outside i32")?;
                let quality = i32::try_from(argument_integer_or(instruction, 2, variables, 0)?)
                    .context("GiveTaskItem quality outside i32")?;
                let appearance = u32::try_from(argument_integer_or(instruction, 3, variables, 0)?)
                    .context("GiveTaskItem appearance outside u32")?;
                let bound = argument_integer_or(instruction, 4, variables, 0)? != 0;
                let star = u8::try_from(argument_integer_or(instruction, 5, variables, 0)?)
                    .context("GiveTaskItem star outside u8")?;
                let mut item = items
                    .new_task_reward_slot(name, item_class, quality, appearance, bound, star)?;
                apply_task_item_profile(&mut item, &self.item_profile);
                self.receive_script_reward_item(items, item, "GiveTaskItem")?;
                self.mutated = true;
                self.effects.inventory_changed = true;
            }
            "AddEquipItem" => {
                let items = self
                    .items
                    .ok_or_else(|| anyhow!("AddEquipItem requires the source item catalogue"))?;
                let name = source_string_argument(instruction, 0)?;
                let mut item = items.new_source_slot(name, 1)?;
                item.bound = argument_integer_or(instruction, 1, variables, 0)? != 0;
                let slot = crate::equipment::default_slot_for_kind(item.kind)
                    .ok_or_else(|| anyhow!("AddEquipItem references a non-equipment item"))?;
                let destination = self
                    .player
                    .inventory
                    .equip
                    .get_mut(usize::from(slot))
                    .ok_or_else(|| anyhow!("AddEquipItem destination slot is unavailable"))?;
                anyhow::ensure!(
                    destination.is_none(),
                    "AddEquipItem destination slot is occupied"
                );
                *destination = Some(item);
                self.mutated = true;
                self.effects.inventory_changed = true;
                self.effects.attributes_changed = true;
            }
            // 鉴定符: nothing is ever unidentified in 3.0.
            "CheckItem" => {}
            "RepairItem" => {
                // GetParamInt has a zero default. The free-symbol scripts pass
                // one; the paid scroll/symbol scripts omit the argument.
                let free = source_scanned_integer_or(instruction, 0, 0) != 0;
                let items = self.items.ok_or_else(|| {
                    anyhow!(
                        "{} requires the source item catalogue",
                        instruction.host_name
                    )
                })?;
                let outcome = crate::item_services::repair_all_by_script(self.player, items, free)
                .map_err(|error| anyhow!("{} rejected: {error}", instruction.host_name))?;
                if outcome.changed > 0 {
                    self.mutated = true;
                    self.effects.inventory_changed = true;
                    self.effects.gold_changed |= outcome.spent > 0;
                }
                // RepairAllItem marks NewState before its affordability test;
                // this may deliberately publish an unchanged rebuilt state.
                self.effects.attributes_changed |= outcome.equipment_changed;
            }
            "OpenEquipmentUpgrade" => {
                self.effects.equipment_upgrade_opened = true;
            }
            ouyezi_enhance::PROMPT_HOST => {
                let items = self.items.ok_or_else(|| {
                    anyhow!("PromptEnhanceItem requires the source item catalogue")
                })?;
                let crafting = self.crafting.ok_or_else(|| {
                    anyhow!("PromptEnhanceItem requires the source crafting catalogue")
                })?;
                let prompt = crafting.enhance_source_equipment_prompt(&*self.player, items)?;
                self.effects.enhance_prompt =
                    Some(prompt.map(|prompt| prompt.sentence()).unwrap_or_default());
            }
            "EnhanceItem" => {
                let items = self
                    .items
                    .ok_or_else(|| anyhow!("EnhanceItem requires the source item catalogue"))?;
                let crafting = self
                    .crafting
                    .ok_or_else(|| anyhow!("EnhanceItem requires the source crafting catalogue"))?;
                let outcome = crafting.enhance_source_equipment(
                    self.player,
                    items,
                    crate::inventory::source_local_day(),
                    &mut rand::thread_rng(),
                )?;
                if outcome.changed {
                    let mut consumed = vec![xlqy3_shared::tr!("强化宝石×{}", outcome.gem_quantity)];
                    if outcome.luck_charm_consumed {
                        consumed.push(xlqy3_shared::tr!("强化幸运符×1").into());
                    }
                    if outcome.protection_charm_consumed {
                        consumed.push(xlqy3_shared::tr!("强化灵符×1").into());
                    }
                    if outcome.star_guard_consumed {
                        consumed.push(format!("{}×1", crate::crafting::STAR_GUARD_ITEM));
                    }
                    self.effects.craft_results.push(TaskCraftResultEffect {
                        ok: outcome.success == Some(true),
                        operation: "装备强化".into(),
                        output: outcome.item_name.clone(),
                        consumed,
                        reason: if outcome.success == Some(true) {
                            "enhanced".into()
                        } else {
                            "enhancement-failed".into()
                        },
                        gold: self.player.gold,
                        numen: self.player.numen,
                    });
                }
                self.effects.system_messages.extend(outcome.messages);
                if let Some(succeeded) = outcome.success {
                    let stars = (outcome.star_before, outcome.star_after);
                    let item = &outcome.item_name;
                    crate::player_log::upgrade(
                        self.player,
                        item,
                        succeeded,
                        stars,
                        outcome.gold_spent,
                    );
                }
                if outcome.changed {
                    self.mutated = true;
                    self.effects.inventory_changed = true;
                    self.effects.gold_changed |= outcome.gold_spent > 0;
                    self.effects.state_changed |= outcome.numen_spent != 0;
                }
                if let Some(text) = outcome.audit_detail {
                    self.world_actions.push(TaskWorldAction::AuditLog {
                        category: "装备强化".into(),
                        actor: self.player.name.clone(),
                        text,
                    });
                }
            }
            "UseItem" => {
                let value = source_use_item_value(instruction, variables)?;
                // `m_UseItem` starts as the selected source pointer. Zero
                // clears it and permanently cancels outer consumption;
                // positive values only synchronize an immediate Windows
                // client and never restore a pointer that was cleared.
                if value == 0 {
                    if let Some(item_use) = self.item_use.as_mut() {
                        item_use.consume = false;
                    }
                }
            }
            eight_immortals::WHICH_WEEK
            | eight_immortals::BEGIN
            | eight_immortals::HAND_IN
            | eight_immortals::GIVE_RING
            | eight_immortals::REPLACE
            | eight_immortals::EVER_DONE => return self.eight_immortals(instruction, variables),
            crate::daily_limits::ASK | crate::daily_limits::CLAIM => {
                self.ask_daily(instruction, variables)?;
            }
            quest_pieces::REPLACE => self.replace_quest_piece(instruction)?,
            couple_rewards::PAY_ONCE => self.pay_couple_reward_once(instruction, variables)?,
            couple_rewards::HAD_RING => self.had_wedding_ring(variables),
            couple_consent::ASK => self.ask_couple(instruction, variables)?,
            couple_consent::GIVE => self.agree_as_couple(instruction, variables)?,
            couple_consent::BOTH_AGREE => self.both_of_couple_agree(instruction, variables)?,
            masters::PAY => self.pay_release(instruction)?,
            divorce::WARN => self.warn_of_divorce(instruction, variables)?,
            two_person_quests::TELL => self.tell_two_person_quest(instruction)?,
            two_person_quests::TELL_WHO => self.tell_who_of_the_two(instruction)?,
            soul_exp::FIND_SOUL => {
                let mut find = instruction.clone();
                find.host_name = "GetItem".into();
                let control = self.invoke(&find, variables)?;
                if self.refuse_daily_soul() {
                    let (_, _, target) = source_get_item_arguments(&find, variables)?;
                    variables.insert(target, 0);
                }
                return Ok(control);
            }
            soul_exp::TAKE_SOUL => {
                let mut take = instruction.clone();
                take.host_name = "TakeItem".into();
                let control = self.invoke(&take, variables)?;
                self.reward_daily_soul()?;
                return Ok(control);
            }
            "TakeItem" => {
                let name = source_string_argument(instruction, 0)?;
                // The selected Windows host reads this field with
                // KsScript::GetParamInt, which scans the numeric prefix even
                // when a source typo leaves a trailing quote.  The original
                // 杭州画舫 reward contains exactly `TakeItem("柳府腰牌",1")`.
                // All selected TakeItem quantities are literal source values,
                // so replay the host scanner instead of requiring typed IR.
                let quantity = u16::try_from(source_scanned_integer_or(instruction, 1, 1))
                    .context("TakeItem quantity outside u16")?;
                let today = crate::inventory::source_local_day();
                // Intentional fix (item_origin.rs): take the exact quick-bar
                // stack the item session started from before the source
                // backpack-only search.
                if let Some(index) = item_origin::quick_origin_slot(
                    self.player,
                    self.item_origin.as_deref(),
                    &name,
                    u64::from(quantity),
                    today,
                ) {
                    if self.item_use.as_ref().is_some_and(|item_use| {
                        item_use.consume
                            && item_use.container == ItemContainer::Quick
                            && usize::from(item_use.slot) == index
                    }) {
                        return Ok(HostControl::Continue);
                    }
                    let slot = &mut self.player.inventory.quick[index];
                    let item = slot.as_mut().expect("located quick origin item");
                    item.quantity -= quantity;
                    if item.quantity == 0 {
                        let source_instance_id = item.source_instance_id;
                        *slot = None;
                        self.player
                            .inventory
                            .note_source_item_removed(source_instance_id);
                    }
                    crate::player_log::handed_over(self.player, &name, quantity);
                    self.mutated = true;
                    self.effects.inventory_changed = true;
                    return Ok(HostControl::Continue);
                }
                // The caller takes one of the stack that is being used.
                if quantity == 1
                    && self.item_use.as_ref().is_some_and(|used| {
                        used.consume
                            && used.container == ItemContainer::Bag
                            && used.expected_item.name == name
                    })
                {
                    return Ok(HostControl::Continue);
                }
                if carried::take(self.player, &name, quantity, today) {
                    crate::player_log::handed_over(self.player, &name, quantity);
                    self.mutated = true;
                    self.effects.inventory_changed = true;
                }
            }
            _ => unreachable!("unrouted host {}", instruction.host_name),
        }
        Ok(HostControl::Continue)
    }
}
