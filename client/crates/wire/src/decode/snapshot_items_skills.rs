use super::enum_maps::*;
use super::snapshot_entity::sprite;
use super::snapshot_social::conv_vec;
use crate::proto::wrapper::xlqy3::proto as p;
use xlqy_core::view::Gender;
use xlqy_core::world::*;

pub(super) fn char_(c: p::SnapChar) -> CharSnap {
    CharSnap {
        name: s(c.name()),
        prof: s(c.prof()),
        level: c.level() as i64,
        title: s(c.title()),
        guild_name: s(c.guild_name()),
        guild_title: s(c.guild_title()),
        active_title: s(c.active_title()),
        active_title_tier: c.active_title_tier(),
        online_client: xlqy_core::OnlineClient::from_wire(c.online_client().0),
        portrait: c.portrait() as i64,
        gender: gender(c.gender().0),
        exp: c.exp() as i64,
        numen: c.numen() as i64,
        fame: c.fame() as i64,
        honor: c.honor() as i64,
        // SnapChar has no initial PK-mode field yet; the first authoritative
        // S2cPkUpdate reconciles this local default.
        pk_mode: 0,
        feud_lock_remaining_ms: 0,
        is_red: i64::from(c.honor()) >= xlqy_core::pk_mode::CLIENT_RED_NAME_VALUE,
        body_transformed: c.body_transformed(),
        cloth_class_override: 0,
        weapon_class_override: 0,
        aura_tint: c.aura_tint(),
        rank: c.rank() as i64,
        asc_class: ascension_class(c.asc_class()),
        asc_path: c.asc_path(),
        married: c.married(),
        rota: s(c.rota()),
        partner: s(c.partner()),
        favor: c.favor() as i64,
        master: s(c.master()),
        prentice: s(c.prentice()),
        attack_wu_xing: c.attack_wu_xing().0,
        defend_wu_xing: c.defend_wu_xing().0,
        str_: c.strength() as i64,
        cel: c.celerity() as i64,
        body: c.body() as i64,
        soul: c.soul() as i64,
        base_pts: c.base_pts() as i64,
        accuracy: c.accuracy() as i64,
        dodge: c.dodge() as i64,
        life: [c.life() as i64, c.life_max() as i64],
        thew: [c.thew() as i64, c.thew_max() as i64],
        mana: [c.mana() as i64, c.mana_max() as i64],
        dander: [c.dander() as i64, c.dander_max() as i64],
        phys: [c.phys_atk() as i64, c.phys_def() as i64],
        magic: [c.magic_atk() as i64, c.magic_def() as i64],
        fire: [c.fire_atk() as i64, c.fire_def() as i64],
        thunder: [c.thunder_atk() as i64, c.thunder_def() as i64],
        ice: [c.ice_atk() as i64, c.ice_def() as i64],
        poison: [c.poison_atk() as i64, c.poison_def() as i64],
        gold: i64::try_from(c.gold()).unwrap_or(i64::MAX),
        fight_pts: c.fight_pts() as i64,
        live_pts: c.live_pts() as i64,
        x: c.x() as i64,
        y: c.y() as i64,
        map: s(c.map()),
        direction: c.direction(),
        dead: c.dead(),
        speed: c.speed() as i64,
        mount: c.mount(),
        sprite: sprite(c.sprite()),
        mount_sprite: sprite(c.mount_sprite()),
    }
}

pub(super) fn item_req(r: p::SnapItemReq) -> ItemReq {
    ItemReq {
        gender: r.gender() as i64,
        profession: r.profession() as i64,
        level: r.level() as i64,
        numen: r.numen() as i64,
        strength: r.strength() as i64,
        celerity: r.celerity() as i64,
        body: r.body() as i64,
        soul: r.soul() as i64,
    }
}

pub(super) fn item_stats(st: p::SnapItemStats) -> ItemStats {
    // Six6 = [物理,法术,火,电,冰,毒]; matches core attack/defend[0..6].
    let six = |o: Option<&p::Six6>| {
        o.map(|x| {
            [
                x.phys() as i64,
                x.magic() as i64,
                x.fire() as i64,
                x.lightning() as i64,
                x.ice() as i64,
                x.poison() as i64,
            ]
        })
        .unwrap_or_default()
    };
    let four = |values: Option<flatbuffers::Vector<'_, i32>>| {
        let mut result = [0; 4];
        if let Some(values) = values {
            for (index, value) in values.iter().take(4).enumerate() {
                result[index] = i64::from(value);
            }
        }
        result
    };
    ItemStats {
        attack: six(st.attack()),
        defend: six(st.defend()),
        accuracy: st.accuracy() as i64,
        dodge: st.dodge() as i64,
        life: st.life() as i64,
        thew: st.thew() as i64,
        mana: st.mana() as i64,
        enhance: four(st.enhance()),
        restore: four(st.restore()),
        fetch: four(st.fetch()),
        luck: st.luck() as i64,
        speed: st.speed() as i64,
        gem_max: st.gem_max() as i64,
        durability_max: st.durability_max() as i64,
    }
}


pub(super) fn skill_entry(e: p::SnapSkillEntry) -> SkillEntry {
    SkillEntry {
        skill_id: s(e.skill_id()),
        name: s(e.name()),
        level: e.level() as i64,
        cooldown: e.cooldown() as i64,
        exp: i64::from(e.exp()),
    }
}

pub(super) fn skill_level(l: p::SnapSkillLevel) -> SkillLevel {
    let six = |value: Option<&p::Six6>| {
        value.map_or([0; 6], |value| {
            [
                value.phys() as i64,
                value.magic() as i64,
                value.fire() as i64,
                value.lightning() as i64,
                value.ice() as i64,
                value.poison() as i64,
            ]
        })
    };
    SkillLevel {
        summon_chr: s(l.summon_chr()),
        fight_point_cost: l.fight_point_cost() as i64,
        req_level: l.req_level() as i64,
        req_numen: l.req_numen() as i64,
        mana: l.mana() as i64,
        thew: l.thew() as i64,
        life: l.life() as i64,
        dander: l.dander() as i64,
        numen: l.numen() as i64,
        req_item: s(l.req_item()),
        cooldown: l.cooldown(),
        duration: l.duration(),
        cast_delay: l.cast_delay(),
        aoe_range: l.aoe_range() as i64,
        max_distance: l.max_distance() as i64,
        projectile_speed: l.projectile_speed() as i64,
        is_ultimate: l.is_ultimate(),
        req_skill: s(l.req_skill()),
        req_skill_level: l.req_skill_level() as i64,
        attack: six(l.attack()),
        defend: six(l.defend()),
        bonus_life: l.bonus_life() as i64,
        bonus_thew: l.bonus_thew() as i64,
        bonus_mana: l.bonus_mana() as i64,
        bonus_accuracy: l.bonus_accuracy() as i64,
        bonus_dodge: l.bonus_dodge() as i64,
        effects: l
            .effects()
            .map(|values| {
                values
                    .iter()
                    .map(|value| (s(value.key()), value.value() as i64))
                    .collect()
            })
            .unwrap_or_default(),
    }
}

pub(super) fn skill_automation(value: Option<p::SnapSkillAutomation>) -> SkillAutomation {
    value
        .map(|automation| SkillAutomation {
            profession: s(automation.profession()),
            school: s(automation.school()),
            req_profession: s(automation.req_profession()),
            activation: skill_activation(automation.activation()),
            function: skill_function(automation.function()),
            target: skill_target(automation.target()),
            delivery: skill_delivery(automation.delivery()),
            attack_range: automation.attack_range() as i64,
            move_code: automation.move_code() as i64,
            target_range_x: automation.target_range_x(),
            target_range_y: automation.target_range_y(),
            lock_distance: automation.lock_distance(),
        })
        .unwrap_or_default()
}

pub(super) fn skill_def(d: p::SnapSkillDef) -> SkillDef {
    SkillDef {
        skill_id: s(d.skill_id()),
        name: s(d.name()),
        page: d.page() as i64,
        func: s(d.func()),
        max_level: d.max_level() as i64,
        unlock_req_level: d.unlock_req_level() as i64,
        unlock_req_numen: d.unlock_req_numen() as i64,
        levels: d
            .levels()
            .map(|v| v.iter().map(skill_level).collect())
            .unwrap_or_default(),
        automation: skill_automation(d.automation()),
        description: s(d.description()),
        req_profession: s(d.req_profession()),
        wu_xing: s(d.wu_xing()),
    }
}

pub(super) fn quick_skill_ids(
    values: Option<flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<&str>>>,
) -> [String; 10] {
    let mut result: [String; 10] = Default::default();
    if let Some(values) = values {
        for (index, value) in values.iter().take(result.len()).enumerate() {
            result[index] = value.to_string();
        }
    }
    result
}

pub(super) fn quest_obj(o: p::SnapQuestObj) -> QuestObj {
    QuestObj {
        kind: s(o.kind()),
        target: s(o.target()),
        progress: o.progress() as i64,
        required: o.required() as i64,
        // TODO(fbs): add complete/category/npc/reward to SnapQuest(Obj); JSON has them today
        ..Default::default()
    }
}

pub(super) fn quest(q: p::SnapQuest) -> Quest {
    Quest {
        title: s(q.title()),
        status: s(q.status()),
        text: s(q.text()),
        objectives: q
            .objectives()
            .map(|v| v.iter().map(quest_obj).collect())
            .unwrap_or_default(),
        ..Default::default()
    }
}

pub(super) fn query_row(r: p::SnapQueryRow) -> QueryRow {
    QueryRow {
        npc: s(r.npc()),
        task: s(r.task()),
        level: r.level() as i64,
        taken: r.taken(),
        destinations: r
            .destinations()
            .map(|values| {
                values
                    .iter()
                    .map(|destination| QueryDestination {
                        map: s(destination.map()),
                        x: i64::from(destination.x()),
                        y: i64::from(destination.y()),
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

pub(super) fn nearby(n: p::SnapNearby) -> NearbyPlayer {
    NearbyPlayer {
        id: s(n.id()),
        name: s(n.name()),
        level: n.level() as i64,
        prof: s(n.prof()),
    }
}

pub(super) fn team_member(m: p::SnapTeamMember) -> TeamMember {
    TeamMember {
        name: s(m.name()),
        level: m.level() as i64,
        prof: s(m.prof()),
        hp: [m.hp() as i64, m.hp_max() as i64],
        is_leader: m.is_leader(),
        online_client: Default::default(),
        gender: Gender::Male,
    }
}
