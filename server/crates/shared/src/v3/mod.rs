//! XLQY 3.0 data-driven rules, dynamic configuration schemas, and pure helpers.
//!
//! Every balance rule, drop rate, map policy, price, Boss schedule, and gacha
//! pool is loaded from `data/v3/*.json` and validated at startup.

pub mod bag;
pub mod codec;
pub mod combat_power;
pub mod config;
pub mod currency;
pub mod drop_levels;
pub mod dungeons_ranking;
pub mod dynamic_rates;
pub mod economy_cycle;
pub mod equipment;
pub mod names;
pub mod perks;
pub mod pets_gacha;
pub mod titles;
pub mod wardrobe;
pub mod world_boss;
mod world_tables_decode;
mod world_tables_decode_boss;
mod world_tables_decode_ext;
mod world_tables_decode_map;
