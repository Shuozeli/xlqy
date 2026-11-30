//! Overhead actor names, ported from `KmObj::DrawName`
//! (`blade2/src/KmObj.cpp:168-238`).
//!
//! The original never gives pets a colour of their own: a pet, summon,
//! monster or NPC all use the `m_Class` palette (`KmObj.cpp:232-239`), with
//! only talk NPCs (yellow) and red-name players (`m_Honor >= 3`) overriding
//! it. What tells a pet apart from a monster is the text: pets and summons
//! always print `名[主人]` (`KmObj.cpp:197-205`), for your own and for other
//! players' companions alike.
use bevy::prelude::*;
use xlqy_core::{AscensionClass, EntityInteraction, MonsterGrade};

use crate::ui;

/// `static char* WuXing[]` (`KmObj.cpp:19`); index 0 never prints.
const WU_XING: [&str; 6] = ["无", "金", "木", "水", "火", "土"];

/// The text `KmObj::DrawName` paints for a remote actor, or `None` when the
/// original draws nothing (a dead NPC that cannot be peeled).
pub(super) fn entity_label(entity: &ui::Entity) -> Option<String> {
    let name = entity.name.as_str();
    match entity.kind.as_str() {
        // TYPE_NPC: monsters, map NPCs and task objects share one branch.
        "enemy" | "corpse" | "npc" | "task" => {
            // i18n: the template's display name for this session; the
            // entity keeps its Chinese identity name.
            let name = &xlqy_core::i18n::display_name(name);
            if crate::corpse_peeling::is_dead_task_object(entity) {
                return None;
            }
            if crate::corpse_peeling::is_dead_enemy(entity) {
                return crate::corpse_peeling::is_peelable_corpse(entity)
                    .then(|| xlqy_core::tr!(fmt "{name}[可剥取]"));
            }
            Some(match WU_XING.get(usize::from(entity.wu_xing)) {
                Some(element) if entity.wu_xing != 0 => {
                    format!("{name}[{}]", xlqy_core::i18n::tr_ui(element))
                }
                _ => name.to_owned(),
            })
        }
        // TYPE_PET / TYPE_SMN: `m_PetName` (or `m_DispName`) then `[m_Owner]`.
        // The server already resolves the pet's custom name into `name`.
        "pet" | "summon" => Some(owned_label(name, &entity.owner_name)),
        // TYPE_MPC: the PK suffix.
        "player" => Some(player_label(name, entity.pk)),
        _ => Some(name.to_owned()),
    }
}

fn owned_label(name: &str, owner: &str) -> String {
    if owner.is_empty() {
        name.to_owned()
    } else {
        format!("{name}[{owner}]")
    }
}

/// TYPE_SPC / TYPE_MPC: `[切磋]` for m_Pk 1 and `[仇杀]` for m_Pk 2.
pub(super) fn player_label(name: &str, pk: i64) -> String {
    match pk {
        1 => xlqy_core::tr!(fmt "{name}[切磋]"),
        2 => xlqy_core::tr!(fmt "{name}[仇杀]"),
        _ => name.to_owned(),
    }
}

pub(super) fn name_color(entity: &ui::Entity) -> Color {
    // Original KmObj::DrawName gives talk NPCs a dedicated yellow name. Every
    // other NPC/monster/pet/summon uses the exact source m_Class palette; boss
    // identity does not override that palette.
    if entity.kind == "npc" && entity.interaction == EntityInteraction::Talk {
        return Color::srgb_u8(255, 255, 0);
    }
    match entity.kind.as_str() {
        "enemy" | "corpse" | "npc" | "task" | "pet" | "summon" => class_color(entity.monster_grade),
        "player" => player_color(entity.asc_class, entity.honor),
        _ => Color::srgb(0.75, 0.88, 0.72),
    }
}

/// `WORD Colors[7]` indexed by `m_Class` (`KmObj.cpp:232-238`).
fn class_color(grade: MonsterGrade) -> Color {
    match grade {
        MonsterGrade::Green => Color::srgb_u8(50, 255, 50),
        MonsterGrade::Blue => Color::srgb_u8(50, 200, 255),
        MonsterGrade::Purple => Color::srgb_u8(250, 100, 255),
        MonsterGrade::Gold => Color::srgb_u8(255, 200, 50),
        MonsterGrade::White | MonsterGrade::Unspecified => Color::WHITE,
    }
}

pub(super) fn player_color(class: AscensionClass, honor: i64) -> Color {
    if honor >= 3 {
        return if honor < 10 {
            Color::srgb_u8(255, 128, 128)
        } else if honor < 20 {
            Color::srgb_u8(255, 64, 64)
        } else {
            Color::srgb_u8(255, 0, 0)
        };
    }
    match class.source_level() {
        0 => Color::WHITE,
        1 => Color::srgb_u8(50, 255, 50),
        2 => Color::srgb_u8(50, 200, 255),
        3 => Color::srgb_u8(250, 100, 255),
        _ => Color::srgb_u8(255, 200, 50),
    }
}

#[cfg(test)]
#[path = "name_label_tests.rs"]
mod tests;
