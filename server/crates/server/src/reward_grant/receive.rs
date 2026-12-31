//! Items of a grant on their way into the inventory.

use anyhow::{Context, Result};
use xlqy3_shared::models::Inventory;

use crate::inventory::SourceReceiveOutcome;
use crate::items::ItemCatalogue;

/// What is special about the items of a grant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ItemTerms {
    pub bound: bool,
    /// The last day they can be used (`ItemSlot::expires_at_day`).
    pub last_day: i32,
}

/// `count` new items, in as many stacks as it takes.
pub(super) fn receive_items(
    inventory: &mut Inventory,
    items: &ItemCatalogue,
    (name, mut count): (&str, u32),
    terms: Option<ItemTerms>,
) -> Result<()> {
    let definition = items.definition(name);
    let definition = definition.with_context(|| format!("unknown reward item '{name}'"))?;
    let limit = u32::from(definition.behavior.stack.limit.max(1));
    while count > 0 {
        let quantity = count.min(limit);
        let mut slot = items.new_source_slot(name, quantity as u16)?;
        if let Some(terms) = terms {
            slot.bound |= terms.bound;
            slot.expires_at_day = terms.last_day;
        }
        let received = crate::inventory::receive_source_item(inventory, items, slot)
            .map_err(|error| anyhow::anyhow!("reward item rejected: {error:?}"))?;
        let in_the_bag = matches!(received, SourceReceiveOutcome::Bag(_));
        anyhow::ensure!(in_the_bag || terms.is_none(), "no room for '{name}'");
        count -= quantity;
    }
    Ok(())
}
