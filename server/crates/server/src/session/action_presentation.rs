use super::*;

pub(super) fn interrupt_basic_attack_for_skill(player: &mut PlayerState) {
    clear_basic_attack(player);
}


pub(super) fn interrupt_pending_resource_action(player: &mut PlayerState, reason: &str) -> Option<S2cMsg> {
    let pending = player.pending_resource_action.take()?;
    Some(correlate_skill_action(
        rejected_player_action(
            player,
            ActionKind::Interact,
            &pending.npc_id,
            if pending.treasure {
                xlqy3_shared::tr!("打开宝箱")
            } else {
                ""
            },
            reason,
        ),
        &pending.skill_id,
        0,
    ))
}


pub(super) fn basic_attack_ability(action: u8) -> &'static str {
    if action == 14 {
        xlqy3_shared::tr!("攻02")
    } else if action == SOURCE_NPC_ATTACK_ACTION {
        xlqy3_shared::tr!("攻击")
    } else {
        xlqy3_shared::tr!("攻01")
    }
}

pub(super) fn entity_target_reason(error: EntityTargetError) -> &'static str {
    match error {
        EntityTargetError::UnknownMap | EntityTargetError::UnknownOrCrossMapEntity => {
            "invalid-target"
        }
        EntityTargetError::WrongKind | EntityTargetError::WrongInteraction => "not-hostile",
        EntityTargetError::InvalidState => "invalid-state",
        EntityTargetError::OutOfRange => "out-of-range",
        EntityTargetError::BlockedPath => "blocked-path",
    }
}

pub(super) fn empty_guild_info() -> S2cMsg {
    S2cMsg::GuildInfo {
        revision: 0,
        scope: xlqy3_shared::models::GuildViewScope::Own,
        name: String::new(),
        master: String::new(),
        level: 0,
        exp: 0,
        fame: 0,
        money: 0,
        members: Vec::new(),
        notices: Vec::new(),
    }
}

pub(super) fn guild_command_result(
    client_request_id: u64,
    operation: xlqy3_shared::models::GuildOperation,
    ok: bool,
    reason: impl Into<String>,
    guild_revision: u64,
) -> S2cMsg {
    S2cMsg::GuildCommandResult {
        client_request_id,
        operation,
        ok,
        reason: reason.into(),
        guild_revision,
    }
}

pub(super) fn guild_revision_error(expected_revision: u64, current_revision: u64) -> Option<String> {
    (expected_revision != 0 && expected_revision != current_revision).then(|| {
        xlqy3_shared::tr!(fmt "帮派状态已更新：期望版本 {expected_revision}，当前版本 {current_revision}")
    })
}

/// `SetSpcTitle` (`GameMain.cpp:10203`) sends the label to everyone on the map,
/// not just its owner. `KmMpc::DrawMenpai` reads it off the nearby-actor record,
/// so a guild rename or 称号 edit has to repaint that record for observers.
pub(super) fn republish_guild_label(world: &mut crate::world::World, target_name: &str) {
    let Some(target) = world.online.get(target_name).cloned() else {
        return;
    };
    let view = crate::world::player_view(&target, &world.data);
    if let Some(map) = world.maps.get(&target.map) {
        map.broadcast(xlqy3_shared::models::S2cMsg::NpcChanged { npc: view });
    }
}

pub(super) fn queue_guild_projection(
    world: &mut crate::world::World,
    target_name: &str,
    guild_name: String,
    guild_place: String,
    guild_title: String,
) {
    if let Some(target) = world.online.get_mut(target_name) {
        target.guild_name.clone_from(&guild_name);
        target.guild_place.clone_from(&guild_place);
        target.guild_title.clone_from(&guild_title);
    }
    // `SetSpcTitle` repaints the actor label for everyone nearby, so a changed
    // label must reach the map and not only the owning session.
    republish_guild_label(world, target_name);
    world.mailboxes.remote_recall.post(
        target_name,
        crate::world::RemoteRecallSessionEvent::GuildProjection(
            crate::world::GuildProjectionSessionEvent {
                guild_name,
                guild_place,
                guild_title,
            },
        ),
    );
}

pub(crate) fn visible_appearance_poses(
    online: &HashMap<String, PlayerState>,
    visible: &[xlqy3_shared::models::NpcView],
) -> Vec<S2cMsg> {
    let visible_ids = visible
        .iter()
        .map(|npc| npc.id.as_str())
        .collect::<HashSet<_>>();
    let mut poses = online
        .values()
        .filter(|candidate| candidate.appearance_action != 0)
        .filter_map(|candidate| {
            let id = crate::world::player_entity_id(&candidate.name);
            visible_ids
                .contains(id.as_str())
                .then(|| S2cMsg::PlayerStand {
                    id,
                    x: candidate.x,
                    y: candidate.y,
                    direction: candidate.move_direction,
                    appearance_action: candidate.appearance_action,
                    contact_name: String::new(),
                })
        })
        .collect::<Vec<_>>();
    poses.sort_by(|left, right| match (left, right) {
        (S2cMsg::PlayerStand { id: left, .. }, S2cMsg::PlayerStand { id: right, .. }) => {
            left.cmp(right)
        }
        _ => std::cmp::Ordering::Equal,
    });
    poses
}


#[cfg(test)]
pub(super) async fn enter_stand_state(player: &mut PlayerState, w: &crate::world::SharedWorld, direction: u8) {
    enter_stand_state_in(player, &mut *w.lease().await, direction)
}

pub(super) fn enter_stand_state_in(player: &mut PlayerState, w: &mut crate::world::World, direction: u8) {
    clear_basic_attack(player);
    cancel_pending_skill_cast(player);
    let interrupted_resource = interrupt_pending_resource_action(player, "interrupted-by-action");
    movement::stand(player, direction);
    player.entity_state = EntityState::Stand;
    player.appearance_action = 0;
    if let Some(online) = w.online.get_mut(&player.name) {
        online.move_running = false;
        online.move_direction = player.move_direction;
        online.entity_state = player.entity_state;
        online.appearance_action = 0;
        online.pending_resource_action = None;
    }
    if let (Some(map), Some(message)) = (w.maps.get(&player.map), interrupted_resource) {
        map.broadcast(message);
    }
}

/// Server-owned `RecvSpcLife` mount knock-off (GameClient GameMain.cpp:
/// 1259-1263): a rider that lost life is dismounted on a 1-in-5 roll.
#[cfg(test)]
pub(crate) async fn knock_off_mount_after_hit(
    player: &mut PlayerState,
    life_before: i32,
    world: &SharedWorld,
    rng: &mut impl rand::Rng,
) -> bool {
    world_job::run(world, player, |job_world, job_player| {
        world_job::with_player(job_world, job_player, |job_world, player| {
            knock_off_mount_after_hit_in(player, life_before, job_world, rng)
        })
    })
    .await
}

pub(super) fn should_knock_off_mount(
    player: &PlayerState,
    life_before: i32,
    passability: &passability::PassabilityMap,
    now: Instant,
    roll: u8,
) -> bool {
    let ground = passability.is_passable(&player.map, player.x, player.y, false);
    crate::mounts::source_hit_knocks_off_mount(player, life_before, ground, now, roll)
        && passability.can_dismount_at(&player.map, player.x, player.y)
}

/// [`knock_off_mount_after_hit`] on the world itself (inside a world job).
pub(crate) fn knock_off_mount_after_hit_in(
    player: &mut PlayerState,
    life_before: i32,
    world: &mut crate::world::World,
    rng: &mut impl rand::Rng,
) -> bool {
    let now = world.simulation_clock.now();
    let roll = rng.gen_range(1..=5u8);
    if !should_knock_off_mount(player, life_before, &world.data.passability, now, roll) {
        return false;
    }
    player.mount_active = false;
    player.last_mount_toggle = Some(now);
    player.knocked_off_mount = true;
    world.data.mounts.synchronize_player(player);
    true
}

/// Source `KmGame::RecvSpcEnterMap` (GameClient GameMain.cpp:1219-1248) ends
/// with `m_Spc.DoStand()`: every map entry lands the character in NPC_STAND,
/// keeping its mount bit. A Run/MountedRun that crossed a portal must not
/// survive onto the new map, or Q (`只能在站立状态上下坐骑`) and the
/// Assistant's GetDownMount-before-attack keep failing until a manual step.
pub(crate) fn stand_after_enter_map(player: &mut PlayerState) {
    movement::reset_run(player);
    clear_basic_attack(player);
    if !player.dead {
        player.entity_state = EntityState::Stand;
        player.appearance_action = 0;
    }
}

pub(super) fn enter_current_stand_state_in(player: &mut PlayerState, w: &mut crate::world::World) {
    let direction = player.move_direction;
    enter_stand_state_in(player, w, direction);
}

pub(super) fn player_action_result(
    player: &PlayerState,
    kind: ActionKind,
    result: ActionResultKind,
    target_id: &str,
    ability: &str,
    target_x: u16,
    target_y: u16,
    item_name: &str,
    quantity: u32,
    map_id: &str,
    reason: &str,
) -> S2cMsg {
    S2cMsg::ActionResult {
        kind,
        result,
        actor_id: crate::world::player_entity_id(&player.name),
        target_id: target_id.to_string(),
        ability: ability.to_string(),
        actor_x: player.x,
        actor_y: player.y,
        target_x,
        target_y,
        direction: player.move_direction,
        damage: 0,
        target_life: 0,
        target_life_max: 0,
        critical: false,
        item_name: item_name.to_string(),
        quantity,
        map_id: map_id.to_string(),
        reason: reason.to_string(),
        skill_id: String::new(),
        client_action_id: 0,
    }
}

pub(super) fn correlate_skill_action(
    mut message: S2cMsg,
    stable_skill_id: &str,
    source_client_action_id: u64,
) -> S2cMsg {
    correlate_skill_action_in_place(&mut message, stable_skill_id, source_client_action_id);
    message
}

pub(super) fn correlate_skill_action_in_place(
    message: &mut S2cMsg,
    stable_skill_id: &str,
    source_client_action_id: u64,
) {
    if let S2cMsg::ActionResult {
        skill_id,
        client_action_id,
        ..
    } = message
    {
        *skill_id = stable_skill_id.to_string();
        *client_action_id = source_client_action_id;
    }
}

pub(super) fn released_skill_presentations(
    player: &PlayerState,
    cast: &PendingSkillCast,
    move_code: i32,
) -> Vec<S2cMsg> {
    let identity = cast.geometry_seed.to_string();
    crate::skills::source_visual_release_objects(
        move_code,
        cast.actor_x,
        cast.actor_y,
        cast.target_x,
        cast.target_y,
        cast.direction,
        cast.geometry_seed,
    )
    .into_iter()
    .map(|object| S2cMsg::SkillPresentation {
        kind: SkillPresentationKind::Released,
        cast_id: identity.clone(),
        geometry_seed: identity.clone(),
        actor_id: crate::world::player_entity_id(&player.name),
        target_id: cast.target_id.clone(),
        skill_id: cast.skill_id.clone(),
        level: cast.learned_level,
        actor_x: object.origin_x,
        actor_y: object.origin_y,
        target_x: object.destination_x,
        target_y: object.destination_y,
        direction: cast.direction,
        geometry_phase: object.geometry_phase,
        retire_x: 0,
        retire_y: 0,
        explode: false,
        map_id: cast.map_id.clone(),
        timer_carry: 0,
        duration_ms: u32::try_from(object.launch_delay.as_millis()).unwrap_or(u32::MAX),
    })
    .collect()
}

pub(super) fn preparing_skill_presentation(
    player: &PlayerState,
    cast: &PendingSkillCast,
    duration_ms: u32,
) -> S2cMsg {
    let identity = cast.geometry_seed.to_string();
    S2cMsg::SkillPresentation {
        kind: SkillPresentationKind::Preparing,
        cast_id: identity.clone(),
        geometry_seed: identity,
        actor_id: crate::world::player_entity_id(&player.name),
        target_id: cast.target_id.clone(),
        skill_id: cast.skill_id.clone(),
        level: cast.learned_level,
        actor_x: cast.actor_x,
        actor_y: cast.actor_y,
        target_x: cast.target_x,
        target_y: cast.target_y,
        direction: cast.direction,
        geometry_phase: 0,
        retire_x: 0,
        retire_y: 0,
        explode: false,
        map_id: cast.map_id.clone(),
        timer_carry: 0,
        duration_ms,
    }
}

pub(super) fn retired_skill_presentation(
    player: &PlayerState,
    impact: &PendingSkillImpact,
    retire_x: u16,
    retire_y: u16,
    explode: bool,
) -> S2cMsg {
    S2cMsg::SkillPresentation {
        kind: SkillPresentationKind::Retired,
        cast_id: impact.cast_token.to_string(),
        geometry_seed: impact.geometry_seed.to_string(),
        actor_id: crate::world::player_entity_id(&player.name),
        target_id: impact.target_id.clone(),
        skill_id: impact.skill_id.clone(),
        level: impact.learned_level,
        actor_x: impact.actor_x,
        actor_y: impact.actor_y,
        target_x: impact.target_x,
        target_y: impact.target_y,
        direction: impact.direction,
        geometry_phase: impact.geometry_phase,
        retire_x,
        retire_y,
        explode,
        map_id: impact.map_id.clone(),
        timer_carry: impact.timer_carry,
        duration_ms: 0,
    }
}

pub(super) fn rejected_player_action(
    player: &PlayerState,
    kind: ActionKind,
    target_id: &str,
    ability: &str,
    reason: &str,
) -> S2cMsg {
    player_action_result(
        player,
        kind,
        ActionResultKind::Rejected,
        target_id,
        ability,
        0,
        0,
        "",
        0,
        &player.map,
        reason,
    )
}

pub(super) fn appearance_action_name(action: u8) -> Option<&'static str> {
    match action {
        20 => Some(xlqy3_shared::tr!("抱拳")),
        21 => Some(xlqy3_shared::tr!("跪拜")),
        22 => Some(xlqy3_shared::tr!("睡觉")),
        23 => Some(xlqy3_shared::tr!("吹笛子")),
        24 => Some(xlqy3_shared::tr!("吹萧")),
        25 => Some(xlqy3_shared::tr!("弹琴")),
        26 => Some(xlqy3_shared::tr!("坐椅子")),
        27 => Some(xlqy3_shared::tr!("打伞")),
        28 => Some(xlqy3_shared::tr!("提灯笼")),
        _ => None,
    }
}

pub(super) fn appearance_action_rejection(player: &PlayerState, action: u8) -> Option<&'static str> {
    if appearance_action_name(action).is_none() {
        Some("appearance-action-unknown")
    } else if player.is_mounted() {
        Some("appearance-action-mounted")
    } else if player.is_body_transformed() {
        Some("appearance-action-transformed")
    } else if player.dead {
        Some("appearance-action-dead")
    } else {
        None
    }
}

pub(super) fn rejected_skill_action(
    player: &PlayerState,
    target_id: &str,
    ability: &str,
    stable_skill_id: &str,
    client_action_id: u64,
    reason: &str,
) -> S2cMsg {
    correlate_skill_action(
        rejected_player_action(player, ActionKind::Skill, target_id, ability, reason),
        stable_skill_id,
        client_action_id,
    )
}


pub(super) fn authorize_shop(
    world: &crate::world::World,
    player: &PlayerState,
    shop_id: &str,
    npc_id: &str,
) -> std::result::Result<(crate::shop::ShopDefinition, String), &'static str> {
    let shop = world
        .data
        .shops
        .shop(shop_id)
        .ok_or("unknown-shop")?
        .clone();
    if shop.kind == ShopKind::Normal {
        if npc_id.is_empty() {
            let map_pk_mode = world.maps.get(&player.map).map(|map| map.pk_mode);
            crate::shop::authorize_assistant_transaction(&world.data.shops, map_pk_mode, shop_id)
                .map_err(|error| error.0)?;
            return Ok((shop, String::new()));
        }
        let map = world.maps.get(&player.map).ok_or("unknown-map")?;
        if map.pk_mode != 0 {
            return Err("normal-shop-disabled-outside-city");
        }
    }
    if shop.kind == ShopKind::Cash && shop.global_access {
        world
            .data
            .shops
            .authorize(shop_id, &player.map, None)
            .map_err(|error| error.0)?;
        return Ok((shop, String::new()));
    }
    if player.dead || npc_id.is_empty() {
        return Err("invalid-shop-npc");
    }
    let npc_name = world
        .validate_entity_target(&player.map, player.x, player.y, npc_id, EntityIntent::Talk)
        .map_err(|_| "invalid-shop-npc")?
        .template
        .name
        .clone();
    world
        .data
        .shops
        .authorize(shop_id, &player.map, Some(&npc_name))
        .map_err(|error| error.0)?;
    Ok((shop, npc_name))
}

pub(super) fn rejected_shop_result(
    player: &PlayerState,
    reason: &str,
    shop_id: &str,
    item_name: &str,
    quantity: u16,
) -> S2cMsg {
    S2cMsg::ShopResult {
        ok: false,
        reason: reason.to_string(),
        shop_id: shop_id.to_string(),
        item_name: item_name.to_string(),
        quantity,
        currency: ShopCurrency::Unspecified,
        unit_price: 0,
        total_price: 0,
        gold: player.gold,
        store_gold: player.store_gold,
        item_gold: player.item_gold,
    }
}

/// 日志 entry of an accepted shop purchase or sale; the purchase's item
/// receipt is covered by it.
pub(super) fn record_shop_log(
    player: &mut PlayerState,
    transaction: &crate::shop::ShopTransaction,
    bought: bool,
) {
    use xlqy3_shared::player_log::{PlayerLogEntry, CURRENCY_GOLD, CURRENCY_ITEM_GOLD};
    let currency = if transaction.currency == ShopCurrency::ItemGold {
        CURRENCY_ITEM_GOLD
    } else {
        CURRENCY_GOLD
    };
    let entry = PlayerLogEntry::shop(
        bought,
        &transaction.item_name,
        u64::from(transaction.quantity),
        transaction.total_price,
        currency,
    );
    crate::player_log::record(player, entry);
    crate::player_log::absorb_receipts(player);
}

pub(super) fn accepted_shop_result(transaction: crate::shop::ShopTransaction) -> S2cMsg {
    S2cMsg::ShopResult {
        ok: true,
        reason: String::new(),
        shop_id: transaction.shop_id,
        item_name: transaction.item_name,
        quantity: transaction.quantity,
        currency: transaction.currency,
        unit_price: transaction.unit_price,
        total_price: transaction.total_price,
        gold: transaction.gold,
        store_gold: transaction.store_gold,
        item_gold: transaction.item_gold,
    }
}

pub(super) fn currency_shop_result(player: &PlayerState, operation: &str, transferred: u64) -> S2cMsg {
    S2cMsg::ShopResult {
        ok: true,
        reason: String::new(),
        shop_id: String::new(),
        item_name: operation.to_string(),
        quantity: 0,
        currency: ShopCurrency::Gold,
        unit_price: 0,
        total_price: transferred,
        gold: player.gold,
        store_gold: player.store_gold,
        item_gold: player.item_gold,
    }
}


pub(super) fn vending_result(
    player: &PlayerState,
    command: VendingCommand,
    ok: bool,
    reason: &str,
    seller_id: &str,
    slot: u8,
    item_name: &str,
    quantity: u16,
    unit_price: u64,
    total_price: u64,
) -> S2cMsg {
    S2cMsg::VendingResult {
        command,
        ok,
        reason: reason.to_string(),
        seller_id: seller_id.to_string(),
        slot,
        item_name: item_name.to_string(),
        quantity,
        unit_price,
        total_price,
        gold: player.gold,
        on_sale: player.on_sale,
        advertisement: player.sale_ad.clone(),
        buyer_name: String::new(),
    }
}

/// A buyer's word on another seller's stall, in the world: the seller's copy
/// and row revision move together and its client sees the new list.
pub(super) fn post_seller_word_in(
    world: &mut crate::world::World,
    seller_name: &str,
    author: &str,
    word: &str,
) -> std::result::Result<Vec<xlqy3_shared::models::VendingWord>, crate::vending::VendingError> {
    let unavailable = crate::vending::VendingError("seller-unavailable");
    let mut seller = world.online.get(seller_name).cloned().ok_or(unavailable)?;
    let account = world
        .process_player_account(seller_name)
        .ok_or(unavailable)?
        .to_owned();
    let mut revision = world
        .storage_revisions
        .get(seller_name)
        .copied()
        .ok_or(unavailable)?;
    crate::vending::post_word(&mut seller, author, word)?;
    world.snapshot_player_nonblocking(&account, &mut revision, &seller);
    let words = crate::vending::words(&seller);
    world.mailboxes.messages.post(
        seller_name,
        S2cMsg::VendingWords {
            seller_id: crate::world::player_entity_id(seller_name),
            seller_name: seller_name.to_owned(),
            words: words.clone(),
        },
    );
    world.online.insert(seller_name.to_owned(), seller);
    world
        .storage_revisions
        .insert(seller_name.to_owned(), revision);
    Ok(words)
}

pub(super) async fn execute_vending_words_command(
    player: &mut PlayerState,
    world: &SharedWorld,
    command: VendingCommand,
    target_id: &str,
    index: u8,
    word: &str,
) -> std::result::Result<
    (String, String, Vec<xlqy3_shared::models::VendingWord>, bool),
    crate::vending::VendingError,
> {
    let self_id = crate::world::player_entity_id(&player.name);
    if target_id == self_id {
        let changed = match command {
            VendingCommand::ViewWords => false,
            VendingCommand::PostWord => {
                world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |_, player| {
                        crate::vending::post_word(player, &player.name.clone(), word)
                    })
                })
                .await?;
                true
            }
            VendingCommand::DeleteWord => {
                world_job::run(world, player, |job_world, job_player| {
                    world_job::with_player(job_world, job_player, |_, player| {
                        crate::vending::delete_word(player, usize::from(index))
                    })
                })
                .await?;
                true
            }
            _ => return Err(crate::vending::VendingError("invalid-vending-word-command")),
        };
        return Ok((
            self_id,
            player.name.clone(),
            crate::vending::words(player),
            changed,
        ));
    }
    if command == VendingCommand::DeleteWord {
        return Err(crate::vending::VendingError("vending-word-owner-only"));
    }
    // Another seller's words live on the world's copy of that seller (stage
    // 3a): read there; a post holds the seller like a purchase does, then
    // changes its copy, queues its row and tells its client.
    let seller_name = world_job::run(world, player, |world, job_player| {
        world_job::with_player(world, job_player, |world, player| {
            world
                .online
                .values()
                .find(|seller| {
                    crate::world::player_entity_id(&seller.name) == target_id
                        && seller.map == player.map
                })
                .filter(|seller| world.mailboxes.has_owner(&seller.name))
                .map(|seller| seller.name.clone())
        })
    })
    .await;
    let Some(seller_name) = seller_name else {
        return Err(crate::vending::VendingError("seller-unavailable"));
    };
    let words = match command {
        VendingCommand::ViewWords => world_job::on_world(world, |world| {
            world.online.get(&seller_name).map(crate::vending::words)
        })
        .await
        .ok_or(crate::vending::VendingError("seller-unavailable"))?,
        VendingCommand::PostWord => {
            let author = player.name.clone();
            world_job::on_world(world, |world| {
                post_seller_word_in(world, &seller_name, &author, word)
            })
            .await?
        }
        _ => return Err(crate::vending::VendingError("invalid-vending-word-command")),
    };
    Ok((target_id.to_owned(), seller_name, words, false))
}


pub(super) fn write_private_system_text(writer: &mut Out, text: &str) -> Result<()> {
    writer.push(Outgoing::Message(xlqy3_shared::chat_channel::refusal(text)));
    Ok(())
}

/// Deliver one accepted selected-client chat line without exposing scoped
/// channels to map observers. Windows sends only to other links because the
/// client paints its own line immediately; the web client instead receives
/// one authoritative direct echo after recipient routing succeeds.
pub(super) async fn deliver_source_chat(
    player: &PlayerState,
    world: &SharedWorld,
    writer: &mut Out,
    channel: u8,
    text: String,
    to: String,
) -> Result<()> {
    world_job::on_world(world, |job_world| {
        deliver_source_chat_in(player, &mut *job_world, writer, channel, text, to, "")
    })
    .await
}

/// [`deliver_source_chat`] on the world itself (inside a world job).
pub(super) fn deliver_source_chat_in(
    player: &PlayerState,
    world: &mut crate::world::World,
    writer: &mut Out,
    channel: u8,
    text: String,
    to: String,
    show: &str,
) -> Result<()> {
    // Every source channel handler silently drops while FLAG_FORBID is active.
    if crate::source_flags::active(player, crate::source_flags::FORBID_CHAT) {
        return Ok(());
    }

    let delivery = {
        match world.source_chat_route(player, channel, &to) {
            crate::world::SourceChatRoute::Recipients(names) => Ok(names
                .into_iter()
                .filter_map(|name| world.mailboxes.messages.address(&name))
                .collect::<Vec<_>>()),
            crate::world::SourceChatRoute::Unavailable(reason) => Err(reason),
        }
    };

    let recipients = match delivery {
        Ok(recipients) => recipients,
        Err(reason) => {
            writer.push(Outgoing::Message(xlqy3_shared::chat_channel::refusal(
                reason,
            )));
            return Ok(());
        }
    };

    let from = player.name.clone();
    let now_ms = world.simulation_clock.unix_time_ms();
    let message = match shown_item::find(world, player, show, &text, now_ms) {
        Some(item) => S2cMsg::ChatShown {
            channel,
            from,
            to,
            text,
            item: Box::new(item),
        },
        None => S2cMsg::Chat {
            channel,
            from,
            to,
            text,
        },
    };

    let expected_private_recipient =
        channel == xlqy3_shared::chat_channel::PRIVATE && !recipients.is_empty();
    let mut delivered = false;
    for recipient in recipients {
        delivered |= recipient.send(message.clone()).is_ok();
    }
    if expected_private_recipient && !delivered {
        writer.push(Outgoing::Message(xlqy3_shared::chat_channel::refusal(
            xlqy3_shared::tr!("私聊对象不在线"),
        )));
        return Ok(());
    }

    writer.push(Outgoing::Message(message));
    Ok(())
}


/// One line in the player's own system channel.
pub(super) fn system_line(text: String) -> S2cMsg {
    S2cMsg::Chat {
        channel: xlqy3_shared::chat_channel::SYSTEM,
        from: String::new(),
        to: String::new(),
        text,
    }
}


/// Write a 福利 outcome; a granted claim also refreshes the bag, gold and
/// the 元神/元宝 state like every other reward path.
pub(super) fn write_welfare_outcome_in(
    player: &PlayerState,
    world: &mut crate::world::World,
    writer: &mut Out,
    outcome: crate::rewards::session::Outcome,
) -> Result<()> {
    for frame in outcome.frames {
        writer.push(Outgoing::Encoded(frame));
    }
    if outcome.granted {
        send!(writer, inventory_update(player));
        send!(
            writer,
            S2cMsg::GoldUpdate {
                gold: player.gold,
                store_gold: player.store_gold,
            }
        );
        send!(writer, state_update_with(player, &world.data));
    }
    Ok(())
}


/// A chat line that starts with `/` after the server commands have had
/// their turn (source `m_ChatBox.m_Text[0] == '/'`).
pub(super) fn is_unknown_chat_command(text: &str) -> bool {
    text.starts_with('/')
}

/// Source `SendMsgToSpc` to a player found with `Map->m_SpcList.FindName`:
/// nothing is sent when the player is offline or on another map.
pub(super) fn notify_same_map_player(world: &crate::world::World, name: &str, map: &str, text: &str) {
    if !world
        .online
        .get(name)
        .is_some_and(|target| target.map == map)
    {
        return;
    }
    world
        .mailboxes
        .messages
        .post(name, xlqy3_shared::chat_channel::system_text(text));
}

/// Team.cpp's leader-only buttons: a member who is not the leader reads
/// 你不是队长; a player without a team gets nothing.
pub(super) fn non_leader_team_member(world: &crate::world::World, name: &str) -> bool {
    world
        .parties
        .find_by_member(name)
        .is_some_and(|party| party.leader() != name)
}

/// The item stays; the player reads why it does not carry anybody away.
pub(super) fn refuse_travel(
    player: &PlayerState,
    writer: &mut Out,
    item: &str,
    refusal: crate::travel_scrolls::Refusal,
) {
    writer.push(Outgoing::Message(player_action_result(
        player,
        ActionKind::ItemUse,
        ActionResultKind::Rejected,
        "",
        "",
        0,
        0,
        item,
        0,
        &player.map,
        refusal.reason,
    )));
    writer.push(Outgoing::Message(xlqy3_shared::chat_channel::system_text(
        refusal.text,
    )));
}

