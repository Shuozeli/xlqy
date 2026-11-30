//! e2e test suite root — runs all integration test modules.
#![allow(unused_imports)]

use xlqy3_e2e::*;

mod auth;
mod character;
mod chat;
mod combat;
mod combat_multiplayer;
mod friends;
mod inventory;
mod loot;
mod movement;
mod party;
mod quest;
mod social;
mod stats;
mod teleport;
// Phase 2: new test modules
mod crafting;
mod economy;
mod equip;
mod party_enhanced;
mod quests_enhanced;
mod skills;
mod world_edge_cases;
// Phase 3: quest lifecycle + gameplay
mod gameplay;
mod quest_lifecycle;
mod state_snapshot;
