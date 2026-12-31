use super::*;

impl V3RuntimeService {
    /// Record completed 0%-tax stall sales volume for the seller and unlock
    /// economic titles (`stall_100m` / `wealth_1b`) when thresholds are reached.
    pub fn record_stall_sale(
        &mut self,
        seller: &mut PlayerState,
        sale_amount: u64,
        now_ms: u64,
    ) -> Vec<TitleUnlockOutcome> {
        self.ensure_player_record(seller);
        if let Some(rec) = self.players.get_mut(&seller.name) {
            rec.titles.progress.stall_sales_total = rec
                .titles
                .progress
                .stall_sales_total
                .saturating_add(sale_amount);
            self.unsaved.record(rec);
        }
        self.sync_player_titles(seller, now_ms)
    }

    /// Authoritatively move a V3 Infinite Equipment Bag item (`ListEquipToStall`)
    /// or tradable V3 Infinite Vault stack item (`ListStackToStall`) onto the
    /// player's live `inventory.sale` stall grid, carrying innate affixes and
    /// live ticking 24h enchant / pet-bound 灵泉 metadata into buyer tooltips.
    pub fn handle_stall_list_action(
        &mut self,
        player: &mut PlayerState,
        catalogue: &crate::items::ItemCatalogue,
        now_ms: u64,
        action: V3ActionKind,
        param_str: &str,
        param_u64: u64,
    ) -> (V3StateWire, bool) {
        self.ensure_player_record(player);
        let name = player.name.clone();
        let mut ok = true;
        let mut message = String::new();
        let mut inventory_changed = false;

        if player.on_sale {
            ok = false;
            message =
                xlqy3_shared::tr!("摆摊中无法上架新物品，请先点击「收摊」后再调整摊位货品").into();
            return (self.build_wire_summary(player, now_ms, ok, message), false);
        }

        let Some(free_slot) = player.inventory.sale.iter().position(Option::is_none) else {
            ok = false;
            message = xlqy3_shared::tr!("我的摊位已满（最多 64 格），请先腾出空位").into();
            return (self.build_wire_summary(player, now_ms, ok, message), false);
        };

        match action {
            V3ActionKind::ListEquipToStall => {
                if let Some(rec) = self.players.get_mut(&name) {
                    if let Some(mut eq) = rec.bag.remove_equipment_by_uid(param_u64) {
                        if eq.item_uid == 0 || rec.bag.stalled_equips.contains_key(&eq.item_uid) {
                            eq.item_uid = rec.bag.alloc_uid();
                        }
                        let slot = gear::ordinary_equipment(catalogue, &eq, now_ms).filter(|_| {
                            let definition = catalogue.definition(&eq.name);
                            definition.is_some_and(|d| d.behavior.can_trade)
                        });
                        match slot {
                            Some(slot) => {
                                let eq_name = eq.name.clone();
                                rec.bag.stalled_equips.insert(eq.item_uid, eq);
                                player.inventory.sale[free_slot] = Some(slot);
                                self.unsaved.record(rec);
                                inventory_changed = true;
                                message = xlqy3_shared::tr!(
                                    "已将「{}」上架至摊位第 {} 格，请右键标价后摆摊",
                                    eq_name,
                                    free_slot + 1
                                );
                            }
                            None => {
                                rec.bag.add_equipment(eq);
                                ok = false;
                                message = xlqy3_shared::tr!("这件装备不能摆摊，只能回收").into();
                            }
                        }
                    } else {
                        ok = false;
                        message = xlqy3_shared::tr!("未在无限装备背包中找到该装备").into();
                    }
                }
            }
            V3ActionKind::ListStackToStall => {
                let item_name = param_str.trim();
                let tradable_def = catalogue
                    .definition(item_name)
                    .filter(|d| d.behavior.can_trade && d.kind.source_id != 14);
                if tradable_def.is_none() {
                    ok = false;
                    message = xlqy3_shared::tr!(
                        fmt "「{item_name}」为绑定或不可交易物品，无法摆摊上架"
                    );
                } else if let Some(rec) = self.players.get_mut(&name) {
                    if let Some(pos) = rec
                        .bag
                        .item_bag
                        .iter()
                        .position(|s| s.name == item_name && !s.bound && s.quantity > 0)
                    {
                        let avail = rec.bag.item_bag[pos].quantity;
                        let take = if param_u64 == 0 {
                            avail.min(99)
                        } else {
                            param_u64.min(avail).min(99)
                        };
                        let slot = hand_over::ordinary_slot(
                            catalogue,
                            &rec.bag.item_bag[pos],
                            take as u16,
                        );
                        match slot {
                            Some(slot) => {
                                rec.bag.item_bag[pos].quantity =
                                    rec.bag.item_bag[pos].quantity.saturating_sub(take);
                                if rec.bag.item_bag[pos].quantity == 0 {
                                    rec.bag.item_bag.remove(pos);
                                }
                                player.inventory.sale[free_slot] = Some(slot);
                                self.unsaved.record(rec);
                                inventory_changed = true;
                                message = xlqy3_shared::tr!(
                                    "已将「{}×{}」上架至摊位第 {} 格，请右键标价后摆摊",
                                    item_name,
                                    take,
                                    free_slot + 1
                                );
                            }
                            None => {
                                ok = false;
                                message = xlqy3_shared::tr!("无法构造摆摊物品实例").into();
                            }
                        }
                    } else {
                        ok = false;
                        message = xlqy3_shared::tr!(fmt "背包中没有可交易的「{item_name}」");
                    }
                }
            }
            _ => {
                ok = false;
                message = xlqy3_shared::tr!("不支持的摆摊上架操作").into();
            }
        }

        (
            self.build_wire_summary(player, now_ms, ok, message),
            inventory_changed,
        )
    }

    /// Reclaim a V3 equipment from `Sale` (or any lingering proxy in `Bag`):
    /// pops it from `stalled_equips`, removes the proxy `ItemSlot` from both
    /// `player.inventory.sale` and `player.inventory.bag`, and restores the exact
    /// `V3EquipmentItem` back into `equip_bag`.
    pub fn reclaim_stalled_equip(&mut self, player: &mut PlayerState, item_uid: u64) -> bool {
        if item_uid == 0 {
            return false;
        }
        self.ensure_player_record(player);
        let name = player.name.clone();
        let Some(rec) = self.players.get_mut(&name) else {
            return false;
        };
        let Some(eq) = rec.bag.stalled_equips.remove(&item_uid) else {
            return false;
        };
        for slot in player
            .inventory
            .sale
            .iter_mut()
            .chain(player.inventory.bag.iter_mut())
        {
            if slot.as_ref().is_some_and(|s| s.item_uid == item_uid) {
                *slot = None;
            }
        }
        rec.bag.add_equipment(eq);
        self.unsaved.record(rec);
        true
    }

    /// Prepare a 3.0 stalled-equipment purchase before anything changes:
    /// strips the temporary proxy `ItemSlot` from `buyer.inventory.bag` and
    /// builds updated `(buyer_v3, seller_v3)` snapshots with a fresh monotonic
    /// non-colliding UID for the buyer (without changing `self.players`).
    pub fn plan_stalled_equip_sale(
        &mut self,
        buyer: &mut PlayerState,
        seller: &PlayerState,
        item_uid: u64,
    ) -> Option<(V3PlayerRecord, V3PlayerRecord)> {
        if item_uid == 0 {
            return None;
        }
        self.ensure_player_record(buyer);
        self.ensure_player_record(seller);
        let mut seller_rec = self.players.get(&seller.name)?.clone();
        let mut eq = seller_rec.bag.stalled_equips.remove(&item_uid)?;
        let mut buyer_rec = self.players.get(&buyer.name)?.clone();
        // Always allocate a fresh UID inside buyer's own namespace (prevents
        // collision with buyer's equip_bag or stalled_equips across restarts).
        eq.item_uid = 0;
        buyer_rec.bag.add_equipment(eq);
        for slot in &mut buyer.inventory.bag {
            if slot.as_ref().is_some_and(|s| s.item_uid == item_uid) {
                *slot = None;
                break;
            }
        }
        Some((buyer_rec, seller_rec))
    }

    /// Move a stall's 3.0 equipment `item_uid` from the seller's to the
    /// buyer's bag, in memory. The caller saves both characters together.
    pub fn transfer_stalled_equip(
        &mut self,
        buyer: &mut PlayerState,
        seller: &PlayerState,
        item_uid: u64,
    ) -> bool {
        let Some((buyer_rec, seller_rec)) = self.plan_stalled_equip_sale(buyer, seller, item_uid)
        else {
            return false;
        };
        self.unsaved.record(&seller_rec);
        self.unsaved.record(&buyer_rec);
        self.players
            .insert(seller_rec.player_name.clone(), seller_rec);
        self.players
            .insert(buyer_rec.player_name.clone(), buyer_rec);
        true
    }

    /// 0%-tax traditional stall equipment transfer between two players.
    #[cfg(test)]
    pub fn buy_stall_equipment(
        &self,
        (buyer, buyer_money): (&mut V3PlayerRecord, &mut u64),
        (seller, seller_money): (&mut V3PlayerRecord, &mut u64),
        item_uid: u64,
        price: u64,
        now_ms: u64,
    ) -> Result<xlqy3_shared::v3::bag::StallTooltipView, String> {
        use xlqy3_shared::v3::bag::{build_equip_stall_tooltip, settle_v3_trade};
        let cfg = v3_config::current();
        let eq = seller
            .bag
            .equip_bag
            .iter()
            .find(|e| e.item_uid == item_uid)
            .ok_or_else(|| xlqy3_shared::tr!("摊位上未找到该装备").to_string())?
            .clone();
        let tooltip = build_equip_stall_tooltip(&eq, price, now_ms);
        settle_v3_trade(
            buyer_money,
            seller_money,
            price,
            cfg.economy.currency.stall_tax_bps,
            cfg.economy.currency.max_balance,
        )?;
        let transferred = seller.bag.remove_equipment_by_uid(item_uid).unwrap();
        buyer.bag.add_equipment(transferred);
        Ok(tooltip)
    }
}
