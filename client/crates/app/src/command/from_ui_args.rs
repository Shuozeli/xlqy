//! Typed argument parsing shared by the `ServerAction` → `ClientCommand` conversion.
use xlqy_core::{SlotRef, Stat};

use super::CommandError;

pub(super) fn index(verb: &str, value: u64) -> Result<u8, CommandError> {
    u8::try_from(value).map_err(|_| CommandError::InvalidIndex {
        verb: verb.into(),
        value,
    })
}

pub(super) fn inventory_index(verb: &str, value: u64) -> Result<u16, CommandError> {
    u16::try_from(value)
        .ok()
        .filter(|slot| u32::from(*slot) < xlqy_core::BAG_SLOT_COUNT)
        .ok_or_else(|| CommandError::InvalidIndex {
            verb: verb.into(),
            value,
        })
}

pub(super) fn argument_index(verb: &str, value: &str) -> Result<u16, CommandError> {
    value
        .parse::<u16>()
        .ok()
        .filter(|slot| u32::from(*slot) < xlqy_core::BAG_SLOT_COUNT)
        .ok_or_else(|| CommandError::InvalidArgument {
            verb: verb.into(),
            value: value.into(),
        })
}

pub(super) fn stat(verb: &str, value: &str) -> Result<Stat, CommandError> {
    match value {
        "strength" => Ok(Stat::Str),
        "celerity" => Ok(Stat::Cel),
        "body" => Ok(Stat::Body),
        "soul" => Ok(Stat::Soul),
        _ => Err(CommandError::InvalidArgument {
            verb: verb.into(),
            value: value.into(),
        }),
    }
}

/// `(container, index)` of a generic item-container transfer endpoint.
pub(super) fn move_slot(value: SlotRef) -> Result<(u8, u16), CommandError> {
    let (container, index) = match value {
        SlotRef::Bag(index) => (1, index),
        SlotRef::QuickItem(index) => (2, index),
        SlotRef::Equip(slot) => (3, slot.to_idx()),
        SlotRef::LifeSkill(index) => (4, index),
        SlotRef::Cursor => (5, 0),
        SlotRef::Sale(index) => (6, index),
        SlotRef::Storage(index) => (7, index),
        SlotRef::Trade(index) => (8, index),
    };
    Ok((
        container,
        u16::try_from(index).map_err(|_| CommandError::InvalidIndex {
            verb: "move-item".into(),
            value: u64::from(index),
        })?,
    ))
}
