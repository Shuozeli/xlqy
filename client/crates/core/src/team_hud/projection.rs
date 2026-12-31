use super::TeamHudRow;
use crate::{Gender, OnlineClient, TeamMember, WorldSnapshot};

/// Source `GpPro` order used by `Profession * 2 + Sex`: 释家, 儒家, 道家.
fn source_profession_index(label: &str) -> u8 {
    match label {
        "儒家" => 1,
        "道家" => 2,
        // 释家; a profession-less 散人 has no source frame and shares it.
        _ => 0,
    }
}

fn row(member: &TeamMember, world: &WorldSnapshot) -> TeamHudRow {
    let me = member.name == world.char.name;
    let sex = u8::from(member.gender == Gender::Female);
    TeamHudRow {
        name: member.name.clone(),
        frame: source_profession_index(&member.prof) * 2 + sex,
        leader: member.is_leader
            || (!world.team.leader.is_empty() && member.name == world.team.leader),
        me,
        offline: !me && member.online_client == OnlineClient::Unknown,
        // DrawList reads the local character's live m_Life for its own row.
        life: if me && world.char.life[1] > 0 {
            world.char.life
        } else {
            member.hp
        },
    }
}

/// Rows in roster order, the local character included (`GpSpc->m_TeamList`).
pub fn team_hud_rows(world: &WorldSnapshot) -> Vec<TeamHudRow> {
    world.team.members.iter().map(|m| row(m, world)).collect()
}
