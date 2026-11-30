use crate::{CharacterSeed, ClockSeed, GuildSeed, PasswordSeed, TestWorld};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResolvedWorldReport {
    pub format: &'static str,
    pub id: String,
    pub random_seed: u64,
    pub clock: ClockSeed,
    pub accounts: Vec<RedactedAccountReport>,
    pub guilds: Vec<GuildSeed>,
    pub character_count: usize,
    pub guild_count: usize,
    pub guild_member_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RedactedAccountReport {
    pub id: String,
    pub credential: &'static str,
    pub characters: Vec<CharacterSeed>,
}

impl ResolvedWorldReport {
    pub(crate) fn from_world(world: &TestWorld) -> Self {
        let accounts = world
            .accounts
            .iter()
            .map(|account| RedactedAccountReport {
                id: account.id.clone(),
                credential: match &account.password {
                    PasswordSeed::TestDefault => "<test-default>",
                    PasswordSeed::Environment { .. } => "<environment>",
                },
                characters: account.characters.clone(),
            })
            .collect();
        Self {
            format: crate::TEST_WORLD_FORMAT,
            id: world.id.clone(),
            random_seed: world.random_seed,
            clock: world.clock.clone(),
            accounts,
            guilds: world.guilds.clone(),
            character_count: world
                .accounts
                .iter()
                .map(|account| account.characters.len())
                .sum(),
            guild_count: world.guilds.len(),
            guild_member_count: world.guilds.iter().map(|guild| guild.members.len()).sum(),
        }
    }
}
