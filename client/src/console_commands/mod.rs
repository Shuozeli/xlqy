//! Typed developer-console commands (`use <slot>`, `equip <slot>`, `unequip <slot>`).

pub(crate) fn typed_console_item_use(parts: &[&str]) -> Option<xlqy_app::ClientCommand> {
    let ["use", slot] = parts else {
        return None;
    };
    Some(xlqy_app::ClientCommand::UseBagItem {
        bag_slot: slot.parse().ok()?,
    })
}

pub(crate) fn typed_console_equipment(parts: &[&str]) -> Option<xlqy_app::ClientCommand> {
    match parts {
        ["unequip", slot] => Some(xlqy_app::ClientCommand::Unequip {
            equip_slot: xlqy_core::EquipSlot::from_idx(slot.parse().ok()?)?,
        }),
        ["equip", slot] => Some(xlqy_app::ClientCommand::Equip {
            bag_slot: slot.parse().ok()?,
        }),
        _ => None,
    }
}
