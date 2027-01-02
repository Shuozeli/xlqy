//! Names, titles and their colours.

use godot::builtin::Color;
use xlqy_core::{AscensionClass, EntityInteraction, MonsterGrade};

use crate::ui;

#[inline]
pub const fn rgb8(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
}

// ── 1. Overhead Nameplates, WuXing, MonsterGrade & PK Colors (`KmObj::DrawName`) ──

/// `static char* WuXing[]` (`KmObj.cpp:19`); index 0 never prints.
const WU_XING: [&str; 6] = ["无", "金", "木", "水", "火", "土"];

/// Exact overhead label text from `KmObj::DrawName` (`blade2/src/KmObj.cpp:168-238`).
pub fn entity_label(entity: &ui::Entity) -> Option<String> {
    let name = entity.name.as_str();
    if name.is_empty() {
        return None;
    }
    match entity.kind.as_str() {
        "enemy" | "corpse" | "npc" | "task" => {
            let disp = xlqy_core::i18n::display_name(name);
            let name_ref: &str = disp.as_ref();
            if crate::corpse_peeling::is_dead_task_object(entity) {
                return None;
            }
            if crate::corpse_peeling::is_dead_enemy(entity) {
                return crate::corpse_peeling::is_peelable_corpse(entity)
                    .then(|| xlqy_core::tr!(fmt "{name_ref}[可剥取]"));
            }
            Some(match WU_XING.get(usize::from(entity.wu_xing)) {
                Some(element) if entity.wu_xing != 0 => {
                    format!("{name_ref}[{}]", xlqy_core::i18n::tr_ui(element))
                }
                _ => name_ref.to_owned(),
            })
        }
        "pet" | "summon" => Some(owned_label(name, &entity.owner_name)),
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

/// `TYPE_SPC` / `TYPE_MPC`: `[切磋]` for `m_Pk == 1` and `[仇杀]` for `m_Pk == 2`.
pub fn player_label(name: &str, pk: i64) -> String {
    match pk {
        1 => xlqy_core::tr!(fmt "{name}[切磋]"),
        2 => xlqy_core::tr!(fmt "{name}[仇杀]"),
        _ => name.to_owned(),
    }
}

/// `KmMpc::DrawMenpai` (`KmMpc.cpp:140`): `帮派名[称号]` when `guild_name` is non-empty.
pub fn guild_label(guild_name: &str, guild_title: &str) -> Option<String> {
    (!guild_name.is_empty()).then(|| format!("{guild_name}[{guild_title}]"))
}

/// Second-line overhead nameplate tag for a transmogged pet.
pub fn pet_transmog_tag(entity: &ui::Entity) -> Option<String> {
    if entity.kind != "pet" || entity.transmog_skin.is_empty() {
        return None;
    }
    xlqy_core::v3_ui::pet_transmog_nameplate_tag(
        &entity.name,
        &entity.pet_species,
        &entity.transmog_skin,
    )
}

/// Gold-violet color for the pet transmog dual-identity nameplate tag.
pub const fn transmog_tag_color() -> Color {
    rgb8(232, 186, 255)
}

/// Exact `KmObj::DrawName` color palette (`KmObj.cpp:232-238`).
pub fn name_color(entity: &ui::Entity) -> Color {
    if entity.kind == "npc" && entity.interaction == EntityInteraction::Talk {
        return rgb8(255, 255, 0);
    }
    match entity.kind.as_str() {
        "enemy" | "corpse" | "npc" | "task" | "pet" | "summon" => class_color(entity.monster_grade),
        "player" => player_color(entity.asc_class, entity.honor),
        _ => Color::from_rgb(0.75, 0.88, 0.72),
    }
}

pub fn class_color(grade: MonsterGrade) -> Color {
    match grade {
        MonsterGrade::Green => rgb8(50, 255, 50),
        MonsterGrade::Blue => rgb8(50, 200, 255),
        MonsterGrade::Purple => rgb8(250, 100, 255),
        MonsterGrade::Gold => rgb8(255, 200, 50),
        MonsterGrade::White | MonsterGrade::Unspecified => Color::WHITE,
    }
}

pub fn player_color(class: AscensionClass, honor: i64) -> Color {
    if honor >= 3 {
        return if honor < 10 {
            rgb8(255, 128, 128)
        } else if honor < 20 {
            rgb8(255, 64, 64)
        } else {
            rgb8(255, 0, 0)
        };
    }
    match class.source_level() {
        0 => Color::WHITE,
        1 => rgb8(50, 255, 50),
        2 => rgb8(50, 200, 255),
        3 => rgb8(250, 100, 255),
        _ => rgb8(255, 200, 50),
    }
}

pub fn source_life_color(current: i64, maximum: i64) -> Color {
    if current > maximum * 2 / 3 {
        rgb8(0, 255, 0)
    } else if current < maximum / 3 {
        rgb8(255, 0, 0)
    } else {
        rgb8(255, 255, 0)
    }
}

pub fn actor_name_visible(
    kind: &str,
    show_character_name: bool,
    show_item_name: bool,
    selected: bool,
) -> bool {
    match kind {
        "player" => show_character_name,
        "item" => show_item_name || selected,
        _ => true,
    }
}

pub fn actor_overlay_visibility(
    dead: bool,
    kind: &str,
    show_character_life: bool,
    show_guild_title: bool,
) -> (bool, bool) {
    if dead {
        return (false, false);
    }
    let show_life = matches!(kind, "enemy" | "player" | "pet" | "summon")
        && (kind != "player" || show_character_life);
    (show_life, show_guild_title)
}
