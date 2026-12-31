//! The character page.

use std::hash::Hash;

use serde_json::{json, Value};

use super::{
    cache::SectionCache,
    delta::{hash_of, put_if_changed, Delta},
    Input,
};
use crate::{details_projection as details, ui};

/// The character page.
pub(super) fn update_character(cache: &mut SectionCache, delta: &mut Delta, input: &Input) {
    let world = input.world;
    let model = input.model;
    let char_fp = hash_of(|h| {
        world.char.level.hash(h);
        world.char.exp.hash(h);
        world.char.base_pts.hash(h);
        world.char.str_.hash(h);
        world.char.cel.hash(h);
        world.char.body.hash(h);
        world.char.soul.hash(h);
        world.char.phys.hash(h);
        world.char.magic.hash(h);
        world.char.accuracy.hash(h);
        world.char.dodge.hash(h);
        (world.char.attack_wu_xing, world.char.defend_wu_xing).hash(h);
        (
            &world.char.partner,
            &world.char.master,
            &world.char.prentice,
            &world.char.rota,
        )
            .hash(h);
        (world.char.married, world.char.favor, world.char.asc_path).hash(h);
        format!("{:?}", world.char.asc_class).hash(h);
        world.char.fire.hash(h);
        world.char.thunder.hash(h);
        world.char.ice.hash(h);
        world.char.poison.hash(h);
        world.char.numen.hash(h);
        world.char.fame.hash(h);
        world.char.honor.hash(h);
        world.char.rank.hash(h);
        world.char.portrait.hash(h);
        world.char.title.hash(h);
        world.char.guild_name.hash(h);
        model.pending_alloc.hash(h);
    });
    put_if_changed(
        &mut cache.full,
        delta,
        &mut cache.char_fp,
        char_fp,
        "character",
        || project_character(world, model),
    );
}

fn project_character(world: &ui::WorldSnapshot, model: &ui::UiModel) -> Value {
    let ch = &world.char;
    let al = &model.pending_alloc;
    let staged: i64 = al.iter().map(|n| i64::from(*n)).sum();
    json!({
        "potential": (ch.base_pts - staged).max(0),
        "staged": staged,
        "stats": [
            { "key": "Str", "label": "力量", "desc": "提升外功攻击与负重", "value": ch.str_, "pending": al[0] },
            { "key": "Cel", "label": "敏捷", "desc": "提升命中与闪避身法", "value": ch.cel, "pending": al[1] },
            { "key": "Body", "label": "体质", "desc": "提升气血上限与外防", "value": ch.body, "pending": al[2] },
            { "key": "Soul", "label": "精神", "desc": "提升法力上限与内功", "value": ch.soul, "pending": al[3] },
        ],
        "exp": [ch.exp, xlqy_core::source_level_experience(ch.level, ch.asc_class)],
        "combat": details::combat_rows(
            ch.phys,
            ch.magic,
            ch.fire,
            ch.thunder,
            ch.ice,
            ch.poison,
            ch.accuracy,
            ch.dodge,
            (i64::from(ch.attack_wu_xing), i64::from(ch.defend_wu_xing)),
        ),
        "numen": ch.numen,
        "fame": ch.fame,
        "honor": ch.honor,
        "rank": ch.rank,
        "guildName": ch.guild_name,
        "guildTitle": ch.guild_title,
        "ascension": xlqy_core::titles::ascension_title(ch.asc_class, ch.asc_path),
        "rota": xlqy_core::titles::rota_title(&ch.rota, ch.gender),
        "partner": ch.partner,
        "partnerLabel": if ch.married { xlqy_core::tr!("配偶") } else { xlqy_core::tr!("情侣") },
        "favor": ch.favor,
        "master": ch.master,
        "prentice": ch.prentice,
    })
}
