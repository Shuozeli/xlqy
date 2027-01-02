//! Zero-JSON FlatBuffers decoder for `V3ConfigBundle` from `data/world_tables.fbs`.

use super::config::*;
use super::economy_cycle::*;
use super::world_tables_decode_boss::{decode_pets_gacha, decode_world_bosses};
use super::world_tables_decode_ext::{decode_dungeons_dailies, decode_equip_rules, decode_titles};
use super::world_tables_decode_map::{decode_dynamic_rates, decode_map_policy};
use crate::world_tables_fb as fb;

pub(super) fn s(v: Option<&str>) -> String {
    v.unwrap_or_default().to_owned()
}

pub(super) fn sv(
    v: Option<flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<&str>>>,
) -> Vec<String> {
    v.map(|vec| vec.iter().map(str::to_owned).collect())
        .unwrap_or_default()
}

pub(super) fn map_track(t: fb::MapTrackKind) -> MapTrack {
    match t {
        fb::MapTrackKind::City => MapTrack::City,
        fb::MapTrackKind::EastChina => MapTrack::EastChina,
        fb::MapTrackKind::CentralChina => MapTrack::CentralChina,
        fb::MapTrackKind::SecretRealm => MapTrack::SecretRealm,
        _ => MapTrack::City,
    }
}

pub(super) fn equip_tier(t: fb::EquipTierKind) -> EquipTier {
    match t {
        fb::EquipTierKind::Mortal => EquipTier::Mortal,
        fb::EquipTierKind::Spirit => EquipTier::Spirit,
        fb::EquipTierKind::Treasure => EquipTier::Treasure,
        fb::EquipTierKind::Immortal => EquipTier::Immortal,
        fb::EquipTierKind::Divine => EquipTier::Divine,
        _ => EquipTier::Mortal,
    }
}

fn decode_economy(t: fb::V3EconomyTable<'_>) -> EconomyConfig {
    let destinations = t
        .secret_realm_destinations()
        .map(|v| {
            v.iter()
                .map(|d| SecretRealmDestination {
                    id: s(d.id()),
                    label: s(d.label()),
                    map_name: s(d.map_name()),
                    entry_fee: d.entry_fee(),
                    kind: s(d.kind()),
                    timed_tiers: d
                        .timed_tiers()
                        .map(|tv| {
                            tv.iter()
                                .map(|tier| TimedTicketTier {
                                    minutes: tier.minutes(),
                                    fee: tier.fee(),
                                    label: s(tier.label()),
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                    max_accumulated_minutes: d.max_accumulated_minutes(),
                })
                .collect()
        })
        .unwrap_or_default();
    let utility_items = t
        .utility_items()
        .map(|v| {
            v.iter()
                .map(|u| UtilityShopItem {
                    name: s(u.name()),
                    price: u.price(),
                    duration_seconds: u.has_duration_seconds().then_some(u.duration_seconds()),
                    category: s(u.category()),
                })
                .collect()
        })
        .unwrap_or_default();
    let tracks = t
        .soul_drop_tracks()
        .map(|v| v.iter().map(map_track).collect())
        .unwrap_or_default();
    EconomyConfig {
        schema_version: t.schema_version(),
        currency: CurrencyConfig {
            display_name: s(t.currency_display_name()),
            max_balance: t.currency_max_balance(),
            allow_bound_currency: t.currency_allow_bound(),
            stall_tax_bps: t.currency_stall_tax_bps(),
            direct_trade_tax_bps: t.currency_direct_trade_tax_bps(),
            enable_cash_shop: t.currency_enable_cash_shop(),
            enable_offline_afk: t.currency_enable_offline_afk(),
        },
        starter_pack: StarterPackConfig {
            money: t.starter_money(),
            pet: StarterPetConfig {
                name: s(t.starter_pet_name()),
                level: t.starter_pet_level(),
                stars: t.starter_pet_stars(),
                faith: t.starter_pet_faith(),
            },
            ascension_pills: sv(t.starter_ascension_pills()),
            exp_pill_name: s(t.starter_exp_pill_name()),
            exp_pill_count: t.starter_exp_pill_count(),
            permanent_scrolls: sv(t.starter_permanent_scrolls()),
            grant_legacy_equipment: t.starter_grant_legacy_equipment(),
            grant_legacy_mount: t.starter_grant_legacy_mount(),
        },
        secret_realm_scroll: SecretRealmScrollConfig {
            item_name: s(t.secret_realm_item_name()),
            destinations,
        },
        utility_shop: UtilityShopConfig {
            shop_name: s(t.utility_shop_name()),
            free_vending_enabled: t.utility_free_vending_enabled(),
            delisted_items: sv(t.utility_delisted_items()),
            items: utility_items,
        },
        death_immunity_pill: DeathImmunityPillConfig {
            item_name: s(t.death_pill_item_name()),
            price: t.death_pill_price(),
            duration_seconds: t.death_pill_duration_seconds(),
            allow_reuse_while_active: t.death_pill_allow_reuse_while_active(),
        },
        soul_exchange: SoulExchangeConfig {
            daily_count: t.soul_exchange_daily_count(),
            exp: t.soul_exchange_exp(),
        },
        soul_drop: SoulDropConfig {
            item_name: s(t.soul_drop_item_name()),
            one_in: t.soul_drop_one_in(),
            tracks,
        },
        event_rewards: EventRewardsConfig {
            beast_chase_daily: t.event_beast_chase_daily(),
            weeding_daily: t.event_weeding_daily(),
            token_exchange_daily: t.event_token_exchange_daily(),
            stranger_daily: t.event_stranger_daily(),
            arsonist_daily: t.event_arsonist_daily(),
            farmland_daily: t.event_farmland_daily(),
            drug_task_daily: t.event_drug_task_daily(),
            wedding_invitations_daily: t.event_wedding_invitations_daily(),
        },
        always_bound_items: sv(t.always_bound_items()),
        repair_costs_full_durability: TierMoneyTable {
            mortal: t.repair_mortal(),
            spirit: t.repair_spirit(),
            treasure: t.repair_treasure(),
            immortal: t.repair_immortal(),
            divine: t.repair_divine(),
        },
    }
}

fn decode_economy_cycle(t: fb::V3EconomyCycleTable<'_>) -> EconomyCycleConfig {
    let ings = |v: Option<
        flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<fb::V3RecipeIngredientTable<'_>>>,
    >| {
        v.map(|vec| {
            vec.iter()
                .map(|i| RecipeIngredient {
                    item: s(i.item()),
                    count: i.count(),
                })
                .collect()
        })
        .unwrap_or_default()
    };
    EconomyCycleConfig {
        schema_version: t.schema_version(),
        material_tiers: t
            .material_tiers()
            .map(|v| {
                v.iter()
                    .map(|m| MaterialTierDef {
                        tier: m.tier(),
                        label: s(m.label()),
                        mining: sv(m.mining()),
                        gathering: sv(m.gathering()),
                        peeling: sv(m.peeling()),
                        combat_exclusive: sv(m.combat_exclusive()),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        filter_purify: FilterPurifyConfig {
            instant: t.purify_instant(),
            catalyst_item: s(t.purify_catalyst_item()),
            crit_double_chance: t.purify_crit_double_chance(),
            recipes: t
                .purify_recipes()
                .map(|v| {
                    v.iter()
                        .map(|r| FilterPurifyRecipe {
                            id: s(r.id()),
                            family: s(r.family()),
                            label: s(r.label()),
                            from_tier: r.from_tier(),
                            to_tier: r.to_tier(),
                            input_item: s(r.input_item()),
                            input_count: r.input_count(),
                            catalyst_count: r.catalyst_count(),
                            money_fee: r.money_fee(),
                            extra_combat_item: r
                                .has_extra_combat_item()
                                .then(|| s(r.extra_combat_item())),
                            extra_combat_count: r.extra_combat_count(),
                            output_item: s(r.output_item()),
                            output_count: r.output_count(),
                            byproduct_sand: s(r.byproduct_sand()),
                            byproduct_count: r.byproduct_count(),
                        })
                        .collect()
                })
                .unwrap_or_default(),
        },
        alchemy_recipes: t
            .alchemy_recipes()
            .map(|v| {
                v.iter()
                    .map(|a| AlchemyRecipeDef {
                        id: s(a.id()),
                        track: s(a.track()),
                        tier: a.tier(),
                        output_item: s(a.output_item()),
                        output_count: a.output_count(),
                        effect_summary: s(a.effect_summary()),
                        player_only: a.player_only(),
                        npc_reference_price: a
                            .has_npc_reference_price()
                            .then_some(a.npc_reference_price()),
                        money_fee: a.money_fee(),
                        ingredients: ings(a.ingredients()),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        material_repair: MaterialRepairConfig {
            money_cost_enabled: t.repair_money_cost_enabled(),
            allow_raw_material_fallback: t.repair_allow_raw_material_fallback(),
            kit_max_wear_percent: t.repair_kit_max_wear_percent(),
            by_tier: t
                .repair_by_tier()
                .map(|v| {
                    v.iter()
                        .map(|r| TierMaterialRepairRule {
                            tier: equip_tier(r.tier()),
                            kit_item: s(r.kit_item()),
                            kit_count: r.kit_count(),
                            fallback_materials: ings(r.fallback_materials()),
                        })
                        .collect()
                })
                .unwrap_or_default(),
        },
        daily_core_caps: DailyCoreCapsConfig {
            scope: s(t.caps_scope()),
            enhance_gem_field_cap: t.caps_enhance_gem_field(),
            enhance_talisman_field_cap: t.caps_enhance_talisman_field(),
            mount_talisman_field_cap: t.caps_mount_talisman_field(),
            beast_token_daily_cap: t.caps_beast_token_daily(),
        },
    }
}

fn decode_wardrobe(t: fb::V3WardrobeTable<'_>) -> super::wardrobe::WardrobeConfig {
    let exclusives = t
        .exclusives()
        .map(|v| {
            v.iter()
                .map(|e| super::wardrobe::WardrobeExclusiveDef {
                    id: s(e.id()),
                    name: s(e.name()),
                    description: s(e.description()),
                    price_money: e.price_money(),
                    aura_tint_id: e.aura_tint_id(),
                    cloth_aura_class: e.cloth_aura_class(),
                })
                .collect()
        })
        .unwrap_or_default();
    super::wardrobe::WardrobeConfig {
        schema_version: t.schema_version(),
        prices: super::wardrobe::WardrobePrices {
            cloth_apply: t.cloth_apply(),
            weapon_apply: t.weapon_apply(),
            mount_apply: t.mount_apply(),
            cloth_aura_apply: t.cloth_aura_apply(),
            weapon_glow_apply: t.weapon_glow_apply(),
            aura_tint_apply: t.aura_tint_apply(),
            pet_standard_apply: t.pet_standard_apply(),
            pet_mythic_apply: t.pet_mythic_apply(),
        },
        exclusives,
    }
}

pub fn decode_v3_bundle(root: &fb::WorldTables<'_>) -> Result<V3ConfigBundle, String> {
    let v3 = root.v3().ok_or("missing v3 bundle in world_tables.fbs")?;
    let team_t = v3.team().ok_or("missing v3.team in world_tables.fbs")?;
    let wardrobe = v3
        .wardrobe()
        .map(decode_wardrobe)
        .unwrap_or_default();
    let bundle = V3ConfigBundle {
        economy: decode_economy(v3.economy().ok_or("missing v3.economy")?),
        economy_cycle: decode_economy_cycle(v3.economy_cycle().ok_or("missing v3.economy_cycle")?),
        map_policy: decode_map_policy(v3.map_policy().ok_or("missing v3.map_policy")?)?,
        dynamic_rates: decode_dynamic_rates(v3.dynamic_rates().ok_or("missing v3.dynamic_rates")?)?,
        equipment_rules: decode_equip_rules(v3.equipment_rules().ok_or("missing v3.equipment_rules")?),
        world_bosses: decode_world_bosses(v3.world_bosses().ok_or("missing v3.world_bosses")?),
        pets_gacha: decode_pets_gacha(v3.pets_gacha().ok_or("missing v3.pets_gacha")?),
        dungeons_dailies: decode_dungeons_dailies(
            v3.dungeons_dailies().ok_or("missing v3.dungeons_dailies")?,
        ),
        titles: decode_titles(v3.titles().ok_or("missing v3.titles")?)?,
        team: TeamConfig {
            schema_version: team_t.schema_version(),
            leader_away_secs: team_t.leader_away_secs(),
            leader_away_restart_secs: team_t.leader_away_restart_secs(),
            empty_team_days: team_t.empty_team_days(),
        },
        wardrobe,
    };
    bundle.validate()?;
    Ok(bundle)
}
