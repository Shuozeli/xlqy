//! 好友 and 队伍 commands (source verbs through `ServerAction::Act`, so the
//! app's shared validation applies).

use xlqy_app::ClientCommand;
use xlqy_core::ServerAction;

use super::SocialAction;
use crate::WebClient;

fn act(verb: &str, arg: String) -> ServerAction {
    ServerAction::Act {
        verb: verb.into(),
        arg,
        idx: 0,
    }
}

impl WebClient {
    pub(crate) fn social_action(&mut self, action: SocialAction) {
        let result = match action {
            SocialAction::Guild(action) => self.guild_command(action),
            SocialAction::Trade(action) => self.trade_command(action),
            other => self.friend_team_command(other),
        };
        match result {
            Ok(command) => self.send_command(&command),
            Err(reason) => self.game.notice(reason),
        }
        self.revision = self.revision.wrapping_add(1);
    }

    fn friend_team_command(&self, action: SocialAction) -> Result<ClientCommand, String> {
        let world = self.world().ok_or(xlqy_core::tr!("尚未进入游戏"))?;
        let member = |index: u32| {
            world
                .team
                .members
                .get(index as usize)
                .map(|member| member.name.clone())
                .ok_or(xlqy_core::tr!("没有这名队员"))
        };
        let action = match action {
            SocialAction::FriendAdd { name } => act("friendadd", name.trim().to_owned()),
            SocialAction::FriendRemove { name } => act("frienddel", name),
            SocialAction::FriendDecision { requester, accept } => {
                world
                    .pending_friend_invitations
                    .iter()
                    .find(|open| open.requester == requester)
                    .ok_or(xlqy_core::tr!("没有待处理的好友请求"))?;
                let verb = if accept {
                    "friendaccept"
                } else {
                    "friendreject"
                };
                act(verb, requester)
            }
            SocialAction::TeamCreate => act("newteam", String::new()),
            SocialAction::TeamInvite { name } => act("teaminvite", name.trim().to_owned()),
            SocialAction::TeamDecision { leader, accept } => {
                world
                    .pending_team_invitations
                    .iter()
                    .find(|open| open.leader == leader)
                    .ok_or(xlqy_core::tr!("没有待处理的组队邀请"))?;
                let verb = if accept { "teamaccept" } else { "teamreject" };
                act(verb, leader)
            }
            SocialAction::TeamApplicationDecision { applicant, accept } => {
                world
                    .pending_team_applications
                    .iter()
                    .find(|open| open.applicant == applicant)
                    .ok_or(xlqy_core::tr!("没有待处理的入队申请"))?;
                let verb = if accept {
                    "teamapplicationaccept"
                } else {
                    "teamapplicationreject"
                };
                act(verb, applicant)
            }
            SocialAction::TeamLeave => act("leaveteam", String::new()),
            SocialAction::TeamKick { member: index } => act("kick", member(index)?),
            SocialAction::TeamTransfer { member: index } => act("transferleader", member(index)?),
            SocialAction::Guild(_) | SocialAction::Trade(_) => unreachable!("routed above"),
        };
        ClientCommand::try_from(action).map_err(|_| xlqy_core::tr!("请填写对方名字").to_owned())
    }
}
