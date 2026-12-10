use xlqy3_shared::models::{EntityInteraction, EntityKind, EntityState, PlayerState};

/// Map ownership is supplied by the authoritative entity lookup, never by C2S.
pub(crate) struct Target<'a> {
    pub map: &'a str,
    pub name: &'a str,
    pub kind: EntityKind,
    pub interaction: EntityInteraction,
    pub source_action: u8,
    pub source_class: u8,
    pub state: EntityState,
    pub x: u16,
    pub y: u16,
    pub ready_seconds: u8,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Authorization {
    pub key_slot: usize,
    pub ready_seconds: u8,
}

pub(crate) fn authorize(
    player: &PlayerState,
    target: &Target<'_>,
    today: i32,
) -> Result<Authorization, String> {
    if target.kind != EntityKind::TaskObject
        || target.interaction != EntityInteraction::Item
        || target.source_action != 3
    {
        return Err("目标不是可开启的宝箱".into());
    }
    // ACT_ITEM templates legitimately have zero HP. Only NPC_DIE closes a chest.
    if target.state == EntityState::Dead {
        return Err("宝箱已经打开".into());
    }
    if player.location.map != target.map {
        return Err("宝箱不在当前地图".into());
    }
    if player.location.x.abs_diff(target.x) > 128 || player.location.y.abs_diff(target.y) > 64 {
        return Err("距离宝箱太远".into());
    }
    if player.actor.dead
        || player.is_mounted()
        || player.is_body_transformed()
        || player.vending.on_sale
    {
        return Err("当前状态不能打开宝箱".into());
    }
    let key_name = xlqy3_shared::tr!("{}钥匙", target.name);
    // FindCarryItem searches m_CarryItem, not quick, cursor or storage lists.
    let key_slot = player
        .inventory
        .source_ordered_bag_indices()
        .into_iter()
        .find(|i| {
            player.inventory.bag[*i].as_ref().is_some_and(|item| {
                item.name == key_name
                    && item.quantity >= 1
                    && !crate::inventory::is_expired(item, today)
            })
        })
        .ok_or_else(|| xlqy3_shared::tr!(fmt "需要『{key_name}』才能打开宝箱"))?;
    Ok(Authorization {
        key_slot,
        ready_seconds: target.ready_seconds,
    })
}
