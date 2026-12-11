use crate::items::ItemCatalogue;
use anyhow::{bail, Context, Result};
use xlqy3_shared::models::PlayerState;
use xlqy3_test_world::PoolSeed;

pub(super) fn checked(value: Option<u32>, maximum: i32, alive: bool) -> Result<Option<i32>> {
    let Some(value) = value else {
        return Ok(None);
    };
    if value > maximum.max(0) as u32 || (alive && value == 0) {
        bail!("fixture resource value {value} outside derived maximum {maximum}");
    }
    Ok(Some(i32::try_from(value)?))
}

pub fn apply(player: &mut PlayerState, seed: &PoolSeed, items: &ItemCatalogue) -> Result<()> {
    let life = checked(seed.life, player.derived.life_max, true)?;
    let thew = checked(seed.thew, player.derived.thew_max, false)?;
    let mana = checked(seed.mana, player.derived.mana_max, false)?;
    let pet_life = if seed.pet_life.is_some() {
        let pet = player
            .inventory
            .equip
            .get(9)
            .and_then(Option::as_ref)
            .filter(|pet| pet.kind == 8)
            .context("fixture pet life requires equipped pet")?;
        let definition = items
            .definition(&pet.name)
            .context("fixture pet definition missing")?;
        checked(
            seed.pet_life,
            crate::crafting::source_pet_life_max(pet, definition, items.pet_mount_rules()),
            false,
        )?
    } else {
        None
    };
    // Validate all fields first, so failure never leaves a partially changed seed.
    if let Some(value) = life {
        player.pools.life = value;
    }
    if let Some(value) = thew {
        player.pools.thew = value;
    }
    if let Some(value) = mana {
        player.pools.mana = value;
    }
    if let Some(value) = pet_life {
        player.inventory.equip[9].as_mut().unwrap().pet_life = value;
    }
    Ok(())
}
