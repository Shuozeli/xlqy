use super::enum_maps::*;
use super::item_definition::{self, item_def};
use super::item_instance::item;
use super::player_overlay::hydrate_player_overlay_metadata;
use super::snapshot_entity::{entity, entity_visual};
use super::snapshot_items_skills::{
    char_, nearby, query_row, quest, quick_skill_ids, skill_def, skill_entry, team_member,
};
use super::snapshot_social::conv_vec;
use crate::proto::wrapper::xlqy3::proto as p;
use xlqy_core::world::*;
use xlqy_core::{DialogueChoice, TeamExpMode, TeamItemMode};

pub(super) fn team(t: p::SnapTeam) -> TeamSnap {
    let leader = t
        .members()
        .and_then(|members| members.iter().find(|member| member.is_leader()))
        .and_then(|member| member.name())
        .unwrap_or("")
        .to_string();
    TeamSnap {
        leader,
        is_leader: t.is_leader(),
        exp_mode: TeamExpMode::Exclusive,
        item_mode: match t.loot_rule().unwrap_or("") {
            "自由" => TeamItemMode::Free,
            "轮流" => TeamItemMode::RoundRobin,
            _ => TeamItemMode::Personal,
        },
        members: t
            .members()
            .map(|v| v.iter().map(team_member).collect())
            .unwrap_or_default(),
    }
}

pub(super) fn friend(f: p::SnapFriend) -> FriendRow {
    FriendRow {
        name: s(f.name()),
        level: f.level() as i64,
        online: f.online(),
        favor: f.favor() as i64,
        ..Default::default()
    }
}

pub(super) fn trade_side(t: p::SnapTradeSide) -> TradeSideSnap {
    TradeSideSnap {
        gold: i64::try_from(t.gold()).unwrap_or(i64::MAX),
        locked: t.locked(),
        confirmed: false,
        items: t
            .items()
            .map(|v| v.iter().map(item).collect())
            .unwrap_or_default(),
    }
}

pub(super) fn trade(t: p::SnapTrade) -> TradeSnap {
    TradeSnap {
        partner: s(t.partner()),
        mine: t.mine().map(trade_side).unwrap_or_default(),
        theirs: t.theirs().map(trade_side).unwrap_or_default(),
        ..Default::default()
    }
}

pub(super) fn combat(o: Option<p::SnapCombat>) -> Option<Combat> {
    o.map(|c| Combat {
        target_id: s(c.target_id()),
        name: s(c.name()),
        hp: c.hp() as i64,
    })
}

pub(super) fn portal(pl: p::SnapPortal) -> Portal {
    Portal {
        x: pl.x() as i64,
        y: pl.y() as i64,
        to: s(pl.to()),
    }
}

pub(super) fn convo(o: Option<p::SnapConvo>) -> Option<Convo> {
    o.map(|c| Convo {
        speaker: s(c.speaker()),
        text: s(c.text()),
        choices: c
            .options()
            .map(|v| {
                v.iter()
                    .map(|label| DialogueChoice {
                        label: label.to_string(),
                        ..Default::default()
                    })
                    .collect()
            })
            .unwrap_or_default(),
        ..Default::default()
    })
}

pub(super) fn userdata(u: p::SnapUserData) -> UserData {
    UserData {
        name: s(u.name()),
        favor: u.favor() as i64,
        level: u.level() as i64,
        fame: u.fame() as i64,
        partner: s(u.partner()),
        prof: s(u.prof()),
        guild: s(u.guild()),
        relation: s(u.relation()),
        location: s(u.location()),
        portrait: u.portrait() as i64,
        gender: gender(u.gender().0),
        ..Default::default()
    }
}

pub(super) fn craft_ingredient(value: p::SnapCraftIngredientDef) -> CraftIngredientDef {
    CraftIngredientDef {
        item_id: s(value.item_id()),
        item_name: s(value.item_name()),
        quantity: value.quantity(),
        available: value.available(),
    }
}

pub(super) fn craft_recipe(value: p::SnapCraftRecipeDef) -> CraftRecipeDef {
    CraftRecipeDef {
        action: value.action(),
        operation: s(value.operation()),
        recipe: s(value.recipe()),
        output_item_id: s(value.output_item_id()),
        output_item_name: s(value.output_item_name()),
        output_quantity: value.output_quantity(),
        required_skill: s(value.required_skill()),
        required_skill_level: value.required_skill_level(),
        ingredients: conv_vec(value.ingredients(), craft_ingredient),
        available: value.available(),
    }
}

// ── top-level ──
/// Convert a decoded fbs `S2cWorldSnapshot` into the owned typed snapshot.
/// Missing (null) sub-tables fall back to `Default` — a partial snapshot is a
/// valid partial world, never an error.
pub fn world_from_snapshot(snap: p::S2cWorldSnapshot) -> WorldSnapshot {
    WorldSnapshot {
        motion_versions: Default::default(),
        char: snap.char().map(char_).unwrap_or_default(),
        entities: conv_vec(snap.entities(), entity),
        bag: conv_vec(snap.bag(), item),
        equip: conv_vec(snap.equip(), item),
        quick_items: conv_vec(snap.quick_items(), item),
        craft: conv_vec(snap.craft(), item),
        pet_star_cap: snap.pet_star_cap(),
        store: Vec::new(),
        sale: Vec::new(),
        store_gold: 0,
        item_gold: 0,
        store_gold_known: false,
        shop: None,
        last_shop_result: None,
        vending: None,
        vending_words: None,
        on_sale: false,
        sale_ad: String::new(),
        cursor: None,
        // item_defs / skill_defs are NOT in the per-tick snapshot — they arrive once
        // via the separate S2cCatalogue frame (see `decode_catalogue_frame`); the
        // client fills these from its cached catalogue before rendering.
        item_defs: Default::default(),
        skills: conv_vec(snap.skills(), skill_entry),
        quick_skill_ids: quick_skill_ids(snap.quick_skill_ids()),
        skill_defs: Default::default(),
        craft_recipes: Default::default(),
        craft_result: None,
        craft_effect_start: None,
        enhance_prompt: None,
        craft_prompt: None,
        entity_visuals: Default::default(),
        quests: conv_vec(snap.quests(), quest),
        task_variables: std::collections::BTreeMap::new(),
        task_completion_counts: None,
        task_query: conv_vec(snap.task_query(), query_row),
        chat_log: Default::default(),
        // Client-only assistant state; platforms sync it before action results.
        assistant_running: false,
        nearby: conv_vec(snap.nearby(), nearby),
        team: snap.team().map(team).unwrap_or_default(),
        pending_team_invitations: Vec::new(),
        pending_team_applications: Vec::new(),
        friends: conv_vec(snap.friends(), friend),
        enemies: conv_vec(snap.enemies(), friend),
        blocked: conv_vec(snap.blocked(), friend),
        pending_friend_invitations: Vec::new(),
        trade: snap.trade().map(trade).unwrap_or_default(),
        pending_trade_invitations: Vec::new(),
        guild: GuildSnap::default(),
        inspected_guild: None,
        userdata: snap.userdata().map(userdata).unwrap_or_default(),
        portals: conv_vec(snap.portals(), portal),
        // The login snapshot has no map PK mode; the following EnterMap does.
        map_pk_mode: 0,
        combat: combat(snap.combat()),
        convo: convo(snap.convo()),
        // Status effects are carried by the frequent typed state update, not
        // the heavyweight initial world snapshot.
        status_effects: Vec::new(),
        // Like the status strip, control countdowns arrive with StateUpdate.
        control: Default::default(),
        item_locked: false,
        autoplay: snap.autoplay(),
        ..WorldSnapshot::default()
    }
}

/// Verify + decode a raw fbs buffer whose root is `S2cWorldSnapshot`, producing a
/// `WorldSnapshot`. Returns `Err` only when the buffer fails flatbuffers verification.
pub fn decode_world_snapshot(buf: &[u8]) -> Result<WorldSnapshot, flatbuffers::InvalidFlatbuffer> {
    let snap = flatbuffers::root::<p::S2cWorldSnapshot>(buf)?;
    Ok(world_from_snapshot(snap))
}

/// Decode a full WS frame (a size-prefixed `S2cWrapper`, exactly as the server
/// pushes) into a `WorldSnapshot` — **only** when it carries an
/// `S2cWorldSnapshot`. Returns `None` for any other frame kind (the client keeps
/// its existing state / handles that message elsewhere) or a buffer that fails
/// flatbuffers verification. This is the client's live-stream entry point.
pub fn decode_s2c_frame(buf: &[u8]) -> Option<WorldSnapshot> {
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(buf).ok()?;
    // `msg_as_s2c_world_snapshot` yields Some only when msg_type matches — so this
    // both type-checks the union and extracts the table in one step.
    let snap = wrapper.msg_as_s2c_world_snapshot()?;
    Some(world_from_snapshot(snap))
}

/// Decode a WS frame carrying an `S2cCatalogue` (the static item/skill defs sent
/// ONCE at login) into `(item_defs, skill_defs)`. Returns `None` for any other
/// frame. The client caches the result and fills it into each rendered
/// `WorldSnapshot` (which itself no longer carries these static tables).
pub fn decode_catalogue_frame(
    buf: &[u8],
) -> Option<(
    Vec<ItemDef>,
    Vec<SkillDef>,
    std::collections::HashMap<String, Sprite>,
    Vec<QueryRow>,
    Vec<CraftRecipeDef>,
)> {
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(buf).ok()?;
    let cat = wrapper.msg_as_s2c_catalogue()?;
    let entity_visuals = cat
        .entity_visuals()
        .map(|visuals| visuals.iter().filter_map(entity_visual).collect())
        .unwrap_or_default();
    Some((
        conv_vec(cat.item_defs(), item_def),
        conv_vec(cat.skill_defs(), skill_def),
        entity_visuals,
        conv_vec(cat.task_query(), query_row),
        conv_vec(cat.craft_recipes(), craft_recipe),
    ))
}

// ── live fbs transport (real cutover) ───────────────────────────────────────
// The server frames each message as `[u32 LE len][plain C2s/S2c wrapper]` (see
// server ws.rs write_frame; over WS the len + payload may arrive as separate
// binary messages, so the caller reassembles a byte stream). These helpers work
// on the PLAIN (non-size-prefixed) wrapper payload — the caller strips the len.

use flatbuffers::FlatBufferBuilder;
