//! Compilers for `v3/economy.json`, `v3/economy_cycle.json`, `v3/dungeons_dailies.json`, `v3/team.json`.

use crate::common::{str_vec, InputLoader};
use crate::enums::parse_map_track;
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::Result;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct CurrencyJson {
    display_name: String,
    max_balance: u64,
    allow_bound_currency: bool,
    stall_tax_bps: u32,
    direct_trade_tax_bps: u32,
    enable_cash_shop: bool,
    enable_offline_afk: bool,
}

#[derive(Debug, Deserialize)]
struct StarterPetJson {
    name: String,
    level: u8,
    stars: u8,
    faith: i32,
}

#[derive(Debug, Deserialize)]
struct StarterPackJson {
    money: u64,
    pet: StarterPetJson,
    ascension_pills: Vec<String>,
    exp_pill_name: String,
    exp_pill_count: u16,
    permanent_scrolls: Vec<String>,
    grant_legacy_equipment: bool,
    grant_legacy_mount: bool,
}

#[derive(Debug, Deserialize)]
struct TimedTicketTierJson {
    minutes: u32,
    fee: u64,
    label: String,
}

#[derive(Debug, Deserialize)]
struct SecretRealmDestJson {
    id: String,
    label: String,
    map_name: String,
    entry_fee: u64,
    kind: String,
    #[serde(default)]
    timed_tiers: Vec<TimedTicketTierJson>,
    #[serde(default)]
    max_accumulated_minutes: u32,
}

#[derive(Debug, Deserialize)]
struct SecretRealmScrollJson {
    item_name: String,
    destinations: Vec<SecretRealmDestJson>,
}

#[derive(Debug, Deserialize)]
struct UtilityItemJson {
    name: String,
    price: u64,
    duration_seconds: Option<u64>,
    category: String,
}

#[derive(Debug, Deserialize)]
struct UtilityShopJson {
    shop_name: String,
    free_vending_enabled: bool,
    delisted_items: Vec<String>,
    items: Vec<UtilityItemJson>,
}

#[derive(Debug, Deserialize)]
struct DeathPillJson {
    item_name: String,
    price: u64,
    duration_seconds: u64,
    allow_reuse_while_active: bool,
}

#[derive(Debug, Deserialize)]
struct SoulExchangeJson {
    daily_count: i32,
    exp: i64,
}

#[derive(Debug, Deserialize)]
struct SoulDropJson {
    item_name: String,
    one_in: u32,
    tracks: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct EventRewardsJson {
    beast_chase_daily: i32,
    weeding_daily: i32,
    token_exchange_daily: i32,
    stranger_daily: i32,
    arsonist_daily: i32,
    farmland_daily: i32,
    drug_task_daily: i32,
    wedding_invitations_daily: i32,
}

#[derive(Debug, Deserialize)]
struct TierMoneyJson {
    mortal: u64,
    spirit: u64,
    treasure: u64,
    immortal: u64,
    divine: u64,
}

#[derive(Debug, Deserialize)]
struct EconomyJson {
    schema_version: u32,
    currency: CurrencyJson,
    starter_pack: StarterPackJson,
    secret_realm_scroll: SecretRealmScrollJson,
    utility_shop: UtilityShopJson,
    death_immunity_pill: DeathPillJson,
    soul_exchange: SoulExchangeJson,
    soul_drop: SoulDropJson,
    event_rewards: EventRewardsJson,
    always_bound_items: Vec<String>,
    repair_costs_full_durability: TierMoneyJson,
}

pub fn compile_v3_economy<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::V3EconomyTable<'a>>> {
    let src: EconomyJson = loader.read_json("v3/economy.json")?;
    let dest_offs: Vec<_> = src
        .secret_realm_scroll
        .destinations
        .iter()
        .map(|d| {
            let id = Some(b.create_string(&d.id));
            let label = Some(b.create_string(&d.label));
            let map_name = Some(b.create_string(&d.map_name));
            let kind = Some(b.create_string(&d.kind));
            let tier_offs: Vec<_> = d
                .timed_tiers
                .iter()
                .map(|t| {
                    let t_label = Some(b.create_string(&t.label));
                    fb::TimedTicketTierTable::create(
                        b,
                        &fb::TimedTicketTierTableArgs {
                            minutes: t.minutes,
                            fee: t.fee,
                            label: t_label,
                        },
                    )
                })
                .collect();
            let timed_tiers = (!tier_offs.is_empty()).then(|| b.create_vector(&tier_offs));
            fb::SecretRealmDestTable::create(
                b,
                &fb::SecretRealmDestTableArgs {
                    id,
                    label,
                    map_name,
                    entry_fee: d.entry_fee,
                    kind,
                    timed_tiers,
                    max_accumulated_minutes: d.max_accumulated_minutes,
                },
            )
        })
        .collect();
    let util_offs: Vec<_> = src
        .utility_shop
        .items
        .iter()
        .map(|i| {
            let name = Some(b.create_string(&i.name));
            let category = Some(b.create_string(&i.category));
            fb::UtilityShopItemTable::create(
                b,
                &fb::UtilityShopItemTableArgs {
                    name,
                    price: i.price,
                    duration_seconds: i.duration_seconds.unwrap_or(0),
                    has_duration_seconds: i.duration_seconds.is_some(),
                    category,
                },
            )
        })
        .collect();
    let mut tracks = Vec::with_capacity(src.soul_drop.tracks.len());
    for t in &src.soul_drop.tracks {
        tracks.push(parse_map_track(t)?);
    }

    let currency_display_name = Some(b.create_string(&src.currency.display_name));
    let starter_pet_name = Some(b.create_string(&src.starter_pack.pet.name));
    let starter_ascension_pills = Some(str_vec(b, &src.starter_pack.ascension_pills));
    let starter_exp_pill_name = Some(b.create_string(&src.starter_pack.exp_pill_name));
    let starter_permanent_scrolls = Some(str_vec(b, &src.starter_pack.permanent_scrolls));
    let secret_realm_item_name = Some(b.create_string(&src.secret_realm_scroll.item_name));
    let secret_realm_destinations = Some(b.create_vector(&dest_offs));
    let utility_shop_name = Some(b.create_string(&src.utility_shop.shop_name));
    let utility_delisted_items = Some(str_vec(b, &src.utility_shop.delisted_items));
    let utility_items = Some(b.create_vector(&util_offs));
    let death_pill_item_name = Some(b.create_string(&src.death_immunity_pill.item_name));
    let soul_drop_item_name = Some(b.create_string(&src.soul_drop.item_name));
    let soul_drop_tracks = Some(b.create_vector(&tracks));
    let always_bound_items = Some(str_vec(b, &src.always_bound_items));
    Ok(fb::V3EconomyTable::create(
        b,
        &fb::V3EconomyTableArgs {
            schema_version: src.schema_version,
            currency_display_name,
            currency_max_balance: src.currency.max_balance,
            currency_allow_bound: src.currency.allow_bound_currency,
            currency_stall_tax_bps: src.currency.stall_tax_bps,
            currency_direct_trade_tax_bps: src.currency.direct_trade_tax_bps,
            currency_enable_cash_shop: src.currency.enable_cash_shop,
            currency_enable_offline_afk: src.currency.enable_offline_afk,
            starter_money: src.starter_pack.money,
            starter_pet_name,
            starter_pet_level: src.starter_pack.pet.level,
            starter_pet_stars: src.starter_pack.pet.stars,
            starter_pet_faith: src.starter_pack.pet.faith,
            starter_ascension_pills,
            starter_exp_pill_name,
            starter_exp_pill_count: src.starter_pack.exp_pill_count,
            starter_permanent_scrolls,
            starter_grant_legacy_equipment: src.starter_pack.grant_legacy_equipment,
            starter_grant_legacy_mount: src.starter_pack.grant_legacy_mount,
            secret_realm_item_name,
            secret_realm_destinations,
            utility_shop_name,
            utility_free_vending_enabled: src.utility_shop.free_vending_enabled,
            utility_delisted_items,
            utility_items,
            death_pill_item_name,
            death_pill_price: src.death_immunity_pill.price,
            death_pill_duration_seconds: src.death_immunity_pill.duration_seconds,
            death_pill_allow_reuse_while_active: src.death_immunity_pill.allow_reuse_while_active,
            soul_exchange_daily_count: src.soul_exchange.daily_count,
            soul_exchange_exp: src.soul_exchange.exp,
            soul_drop_item_name,
            soul_drop_one_in: src.soul_drop.one_in,
            soul_drop_tracks,
            event_beast_chase_daily: src.event_rewards.beast_chase_daily,
            event_weeding_daily: src.event_rewards.weeding_daily,
            event_token_exchange_daily: src.event_rewards.token_exchange_daily,
            event_stranger_daily: src.event_rewards.stranger_daily,
            event_arsonist_daily: src.event_rewards.arsonist_daily,
            event_farmland_daily: src.event_rewards.farmland_daily,
            event_drug_task_daily: src.event_rewards.drug_task_daily,
            event_wedding_invitations_daily: src.event_rewards.wedding_invitations_daily,
            always_bound_items,
            repair_mortal: src.repair_costs_full_durability.mortal,
            repair_spirit: src.repair_costs_full_durability.spirit,
            repair_treasure: src.repair_costs_full_durability.treasure,
            repair_immortal: src.repair_costs_full_durability.immortal,
            repair_divine: src.repair_costs_full_durability.divine,
        },
    ))
}

