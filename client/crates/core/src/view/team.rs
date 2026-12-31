//! 组队窗 (Team.cpp) projection: members, nearby players, the leader's
//! experience/item modes and the action rows.
use super::*;

#[derive(Clone, PartialEq, Debug)]
pub struct TeamMemberView {
    pub name: String,
    pub level: i64,
    pub prof: String,
    pub hp: [i64; 2],
    pub is_leader: bool,
    pub selected: bool,
    /// 客户端在线 / 网页端在线, or 离线 (the server sends no client kind for
    /// somebody who is not in the game; the place in the team is kept).
    pub presence: Option<&'static str>,
    pub offline: bool,
}
#[derive(Clone, PartialEq, Debug)]
pub struct TeamNearbyView {
    pub name: String,
    pub level: i64,
    pub prof: String,
    pub selected: bool,
}
#[derive(Clone, PartialEq, Debug)]
pub struct TeamView {
    pub members: Vec<TeamMemberView>,
    pub nearby: Vec<TeamNearbyView>,
    pub is_leader: bool, // 我是否队长
    pub exp_mode: TeamExpMode,
    pub item_mode: TeamItemMode,
    pub selected: usize,
    pub selected_nearby: usize,
    pub actions: Vec<String>,
}
/// A team member's presence; an Unknown client is somebody who is offline.
pub fn team_presence(client: crate::OnlineClient) -> Option<&'static str> {
    match client {
        crate::OnlineClient::Unknown => Some(crate::tr!("离线")),
        connected => connected.indicator(true),
    }
}

pub(super) fn build_team(model: &UiModel, w: &WorldSnapshot) -> TeamView {
    let sel = crate::player_sheet::picked_row(model, w, WindowId::Team);
    let nearby_sel = crate::player_sheet::picked_row(model, w, WindowId::Nearby);
    let members = w
        .team
        .members
        .iter()
        .enumerate()
        .map(|(i, m)| TeamMemberView {
            name: m.name.clone(),
            level: m.level,
            prof: m.prof.clone(),
            hp: m.hp,
            is_leader: m.is_leader,
            selected: i == sel,
            presence: team_presence(m.online_client),
            offline: m.online_client == crate::OnlineClient::Unknown,
        })
        .collect();
    TeamView {
        members,
        // KmTeam::Update (Team.cpp:234-254): all map players, in a team or not.
        nearby: crate::world::nearby_players(w)
            .iter()
            .enumerate()
            .map(|(i, player)| TeamNearbyView {
                name: player.name.clone(),
                level: player.level,
                prof: player.prof.clone(),
                selected: i == nearby_sel,
            })
            .collect(),
        is_leader: w.team.is_leader,
        exp_mode: w.team.exp_mode,
        item_mode: w.team.item_mode,
        selected: sel,
        selected_nearby: nearby_sel,
        actions: vec![
            crate::tr!("新建队伍").into(),
            crate::tr!("踢出队伍").into(),
            crate::tr!("移交队长").into(),
            crate::tr!("离开队伍").into(),
            crate::tr!("邀请加入").into(),
            crate::tr!("查看属性").into(),
            crate::tr!("查看座标").into(),
            crate::tr!("查看装备").into(),
        ],
    }
}
