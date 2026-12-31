//! The light around precious items, by the desktop's rule
//! (`screen_ui/slot_aura`). `SlotLight.gd` draws it.

#[path = "../../../src/screen_ui/slot_aura/grade.rs"]
mod grade;

pub use grade::{classify_v3_equip, classify_v3_stack};
use grade::{SlotAuraFlags, SlotAuraTier};
use xlqy_core::{ItemInstance, ItemView, WorldSnapshot};

/// The grade, 8 more when it is enchanted, 16 more with three gold lines.
pub fn code((tier, flags): (SlotAuraTier, SlotAuraFlags)) -> u8 {
    let grade = match tier {
        SlotAuraTier::None => return 0,
        SlotAuraTier::Treasure => 1,
        SlotAuraTier::Immortal => 2,
        SlotAuraTier::Divine => 3,
        SlotAuraTier::MythicPet => 4,
    };
    grade + 8 * u8::from(flags.enchanted) + 16 * u8::from(flags.god_roll)
}

pub fn of_item(world: &WorldSnapshot, item: &ItemInstance) -> u8 {
    code(grade::classify_item_view(&ItemView::from_instance(item, &world.item_defs)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light(name: &str, item_class: i64, enchanted_secs: u64) -> u8 {
        let item = ItemInstance {
            name: name.into(),
            item_class,
            v3_enchant_remaining_secs: enchanted_secs,
            ..Default::default()
        };
        of_item(&WorldSnapshot::default(), &item)
    }

    #[test]
    fn the_light_of_an_item_follows_its_grade() {
        // Act
        let lights = [
            light("铁剑", 1, 0),
            light("玄铁剑", 2, 0),
            light("虎影刀", 3, 0),
            light("青龙刀", 4, 60),
            light("齐天大圣", 0, 0),
        ];

        // Assert
        assert_eq!(lights, [0, 1, 2, 3 + 8, 4]);
    }
}
