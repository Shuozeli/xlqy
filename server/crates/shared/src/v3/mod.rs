//! XLQY 3.0 data-driven rules, dynamic configuration schemas, and pure helpers.
//!
//! Every balance rule, drop rate, map policy, price, Boss schedule, and gacha
//! pool is loaded from `data/v3/*.json` and validated at startup or hot-reload.

pub mod bag;
pub mod codec;
pub mod combat_power;
pub mod config;
pub mod currency;
pub mod dungeons_ranking;
pub mod dynamic_rates;
pub mod economy_cycle;
pub mod equipment;
pub mod pets_gacha;
pub mod titles;
pub mod world_boss;
