//! guild.rs — Guild (帮派) system.
//!
//! Persistent organization with ranks, shared EXP/gold/fame pool.
//! Rules summary: docs/gameplay-overview.md §7; parity audit:
//! docs/parity-audit/social.md.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use xlqy3_shared::models::{GuildMemberView, GuildOperation, PlayerState};

// ── Constants ─────────────────────────────────────────────────────────────────

const JOIN_TREASURY_COST: i64 = 100;
const LEAVE_GOLD_COST: u64 = 100;
/// SpcOnTimer `m_OnlineTime % 3600` guild EXP (GameMain.cpp:12280-12284).
pub(crate) const SOURCE_HOURLY_GUILD_EXP_LEVEL: u8 = 20;
pub(crate) const GUILD_CAPABILITY_TTL_MS: u64 = 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GuildAuthority {
    Master,
    Deputy,
    Member,
}

impl GuildAuthority {
    fn can_recruit(self) -> bool {
        matches!(self, Self::Master | Self::Deputy)
    }
}
// ── Data structures ───────────────────────────────────────────────────────────

/// A guild member slot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildMember {
    pub name: String,
    pub rank: String,  // 职位: 帮主, 副帮主, 长老, 帮众
    pub title: String, // 称号 (custom honorific)
    pub level: u8,
    pub online: bool,
    #[serde(default)]
    pub contribution: i64,
    /// Process-local presence kind (客户端在线/网页端在线); never persisted.
    #[serde(skip)]
    pub online_client: xlqy3_shared::models::ClientKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildNotice {
    pub id: u64,
    pub author: String,
    pub text: String,
    pub created_at_unix_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingGuildInvitation {
    inviter: String,
    expires_at_unix_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingGuildApplication {
    officer: String,
    expires_at_unix_ms: u64,
}

/// A single guild.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Guild {
    pub name: String,
    pub master: String, // leader name
    pub level: i32,
    pub exp: i64,   // shared EXP pool
    pub fame: i32,  // shared fame
    pub money: i64, // shared gold
    pub members: HashMap<String, GuildMember>,
    /// Source `KmSecNode` insertion order. The Windows guild reward hosts
    /// walk this linked list rather than the hash/map keyed member table.
    pub member_order: Vec<String>,
    #[serde(default)]
    pub notices: Vec<GuildNotice>,
}

/// Immutable task-runtime projection of one loaded source guild.
///
/// The task VM needs exact loaded-name lookup now and the member position
/// projection for later guild hosts. It never receives a mutable registry
/// reference.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SourceGuildSnapshot {
    pub name: String,
    pub master: String,
    pub member_places: HashMap<String, String>,
    /// Exact source roster traversal order for group-wide map rewards.
    pub members: Vec<String>,
}

impl Guild {
    pub fn max_members(&self) -> usize {
        self.level.max(0) as usize * 10
    }

    /// View of guild members for the client.
    pub fn member_views(&self) -> Vec<GuildMemberView> {
        self.member_order
            .iter()
            .filter_map(|name| self.members.get(name))
            .map(|m| GuildMemberView {
                name: m.name.clone(),
                rank: m.rank.clone(),
                title: m.title.clone(),
                level: m.level,
                online: m.online,
                contribution: m.contribution,
                online_client: m.online_client,
            })
            .collect()
    }

    pub fn notice_views(&self) -> Vec<xlqy3_shared::models::GuildNoticeView> {
        self.notices
            .iter()
            .map(|notice| xlqy3_shared::models::GuildNoticeView {
                id: notice.id,
                author: notice.author.clone(),
                text: notice.text.clone(),
                created_at_unix_ms: notice.created_at_unix_ms,
            })
            .collect()
    }
}

// ── Guild registry ────────────────────────────────────────────────────────────

/// Server-wide guild registry, stored on `World`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildRegistry {
    pub guilds: HashMap<String, Guild>,
    /// Pending invitations keyed by guild then invited character.  Invitations
    /// are process-local, single-use capabilities; they are deliberately not
    /// persisted because the current web milestone uses in-memory social
    /// state.
    #[serde(skip)]
    pending_invites: HashMap<String, HashMap<String, PendingGuildInvitation>>,
    /// Applications are also process-local, single-use capabilities. The
    /// value is the officer who received the original application.
    #[serde(skip)]
    pending_applications: HashMap<String, HashMap<String, PendingGuildApplication>>,
}

impl GuildRegistry {
    pub fn new() -> Self {
        Self {
            guilds: HashMap::new(),
            pending_invites: HashMap::new(),
            pending_applications: HashMap::new(),
        }
    }

    /// Validate the durable registry and reset process-local presence after a
    /// server restart. Pending invitations are intentionally not durable.
    pub(crate) fn validate_durable(&self) -> Result<(), String> {
        for (guild_key, guild) in &self.guilds {
            if guild_key.trim().is_empty() || guild.name != *guild_key {
                return Err(xlqy3_shared::tr!(fmt "帮派存档名称不一致: {guild_key:?}"));
            }
            if guild.level < 1 || guild.exp < 0 || guild.fame < 0 || guild.money < 0 {
                return Err(xlqy3_shared::tr!(fmt "帮派『{guild_key}』数值无效"));
            }
            if guild.master.trim().is_empty() || !guild.members.contains_key(&guild.master) {
                return Err(xlqy3_shared::tr!(fmt "帮派『{guild_key}』缺少帮主成员"));
            }
            if guild.member_order.len() != guild.members.len() {
                return Err(xlqy3_shared::tr!(fmt "帮派『{guild_key}』成员顺序不完整"));
            }
            let mut seen = std::collections::HashSet::new();
            for member_name in &guild.member_order {
                if !seen.insert(member_name) || !guild.members.contains_key(member_name) {
                    return Err(xlqy3_shared::tr!(fmt "帮派『{guild_key}』成员顺序无效"));
                }
            }
            for (member_key, member) in &guild.members {
                if member_key.trim().is_empty() || member.name != *member_key {
                    return Err(xlqy3_shared::tr!(fmt "帮派『{guild_key}』成员名称不一致"));
                }
                if member.contribution < 0 {
                    return Err(xlqy3_shared::tr!(fmt "帮派『{guild_key}』成员贡献无效"));
                }
            }
            if guild.members.len() > guild.max_members() {
                return Err(xlqy3_shared::tr!(fmt "帮派『{guild_key}』成员超过容量"));
            }
            if guild.notices.len() > 10 + guild.level as usize {
                return Err(xlqy3_shared::tr!(fmt "帮派『{guild_key}』公告超过容量"));
            }
            let mut notice_ids = std::collections::HashSet::new();
            for notice in &guild.notices {
                if notice.id == 0 || !notice_ids.insert(notice.id) || notice.text.trim().is_empty()
                {
                    return Err(xlqy3_shared::tr!(fmt "帮派『{guild_key}』公告无效"));
                }
            }
        }
        Ok(())
    }

    pub(crate) fn prepare_recovered(&mut self) -> Result<(), String> {
        self.validate_durable()?;
        self.pending_invites.clear();
        self.pending_applications.clear();
        for guild in self.guilds.values_mut() {
            for member in guild.members.values_mut() {
                member.online = false;
                member.online_client = xlqy3_shared::models::ClientKind::Unspecified;
            }
        }
        Ok(())
    }

    /// Update one durable roster entry from the process-owned session
    /// lifecycle. Returns the guild name only when the projection changed.
    pub(crate) fn set_member_presence(
        &mut self,
        guild_name: &str,
        member_name: &str,
        level: u8,
        online: bool,
        online_client: xlqy3_shared::models::ClientKind,
    ) -> Option<String> {
        let guild = self.guilds.get_mut(guild_name)?;
        let member = guild.members.get_mut(member_name)?;
        if member.online == online && member.level == level && member.online_client == online_client
        {
            return None;
        }
        member.online = online;
        member.level = level;
        member.online_client = online_client;
        Some(guild_name.to_string())
    }

    /// Central permission contract used by handlers and the declarative
    /// master/deputy/member/outsider matrix. Argument validation remains in
    /// each operation; this method answers only whether the actor class may
    /// attempt that operation.
    pub(crate) fn authorize(
        &self,
        actor: &PlayerState,
        operation: GuildOperation,
    ) -> Result<(), String> {
        use GuildOperation as Op;
        if matches!(operation, Op::Inspect) {
            return Ok(());
        }
        if matches!(operation, Op::Create | Op::Apply | Op::DecideInvitation) {
            return actor
                .relations
                .guild_name
                .is_empty()
                .then_some(())
                .ok_or_else(|| "你已经有帮派了".into());
        }
        let guild = self.actor_guild(actor)?;
        let authority = authority_for(guild, &actor.name)?;
        let allowed = match operation {
            // Source InviteJoinGroup / AssignGroupTitle / KickMember:
            // `AnsiStrPos(职位, "帮主")`, i.e. 帮主 or any 副帮主-style rank.
            Op::Invite | Op::AssignTitle | Op::Kick => authority.can_recruit(),
            // Source AcceptJoinGroup re-checks no rank: the application was
            // addressed to an officer when it was made.
            Op::DecideApplication => true,
            // Notices: the server (RecvGroupMessage) checks no rank, but
            // the original client (Menpai.cpp SendGroupMessage /
            // DeleteGroupMessage) only sends them for the master.
            Op::PublishNotice
            | Op::DeleteNotice
            | Op::AssignRank
            | Op::TransferMaster
            | Op::Dissolve => authority == GuildAuthority::Master,
            Op::Leave => authority != GuildAuthority::Master,
            Op::Donate => true,
            Op::Inspect | Op::Create | Op::Apply | Op::DecideInvitation => unreachable!(),
        };
        allowed.then_some(()).ok_or_else(|| {
            match operation {
                Op::Invite => xlqy3_shared::tr!("你没有收人的权限"),
                Op::DecideApplication => xlqy3_shared::tr!("你没有处理入帮申请的权限"),
                Op::PublishNotice => xlqy3_shared::tr!("只有帮主才能发公告"),
                Op::DeleteNotice => xlqy3_shared::tr!("只有帮主才能删公告"),
                Op::AssignRank => xlqy3_shared::tr!("没有任命职位的权限"),
                Op::AssignTitle => xlqy3_shared::tr!("你没有修改称号的权限"),
                Op::Kick => xlqy3_shared::tr!("你没有开除帮众的权限"),
                Op::Leave => xlqy3_shared::tr!("帮主不能离开帮派"),
                Op::TransferMaster => xlqy3_shared::tr!("只有帮主才能传位"),
                Op::Dissolve => xlqy3_shared::tr!("只有帮主才能解散帮派"),
                Op::Donate => xlqy3_shared::tr!("你没有加入帮派"),
                Op::Inspect | Op::Create | Op::Apply | Op::DecideInvitation => {
                    xlqy3_shared::tr!("你没有执行该帮派操作的权限")
                }
            }
            .into()
        })
    }

    /// Create a new guild. Returns Err if the name is invalid or taken or the
    /// founder already belongs to a guild. Creation is free (user decision
    /// 2026-11-17): no fame, level, gold or 奉天令牌 requirement.
    pub fn create(&mut self, name: &str, founder: &mut PlayerState) -> Result<(), String> {
        self.authorize(founder, GuildOperation::Create)?;
        if !source_text_length(name, 4, 10) {
            return Err("帮派名称无效".into());
        }
        if self.guilds.contains_key(name) {
            return Err("帮派名称已存在".into());
        }
        if !founder.relations.guild_name.is_empty() {
            return Err("你已经加入了帮派".into());
        }

        let mut members = HashMap::new();
        members.insert(
            founder.name.clone(),
            GuildMember {
                name: founder.name.clone(),
                rank: "帮主".into(),
                title: xlqy3_shared::tr!("掌门").into(),
                level: founder.progress.level,
                online: true,
                contribution: 0,
                online_client: founder.conn.online_client.presented(),
            },
        );

        self.guilds.insert(
            name.to_string(),
            Guild {
                name: name.to_string(),
                master: founder.name.clone(),
                level: 1,
                exp: 0,
                fame: 0,
                money: 0,
                members,
                member_order: vec![founder.name.clone()],
                notices: Vec::new(),
            },
        );

        founder.relations.guild_name = name.to_string();
        founder.conn.guild_place = "帮主".to_string();
        // CreateGroup: SetSpcTitle(Spc, "掌门") (GameMain.cpp:8740).
        founder.conn.guild_title = xlqy3_shared::tr!("掌门").to_string();
        Ok(())
    }

    /// Source `InviteJoinGroup` (GameMain.cpp:9649) in its exact order:
    /// the inviter's guild, a `帮主` rank, the target's guild, then capacity.
    /// The session resolves the target on the inviter's map first.
    pub fn invite(
        &mut self,
        inviter: &PlayerState,
        target: &PlayerState,
        expires_at_unix_ms: u64,
    ) -> Result<String, String> {
        let guild_name = inviter.relations.guild_name.clone();
        let guild = self
            .guilds
            .get(&guild_name)
            .filter(|_| !guild_name.is_empty())
            .ok_or_else(|| xlqy3_shared::tr!("你的帮派不存在").to_string())?;
        if !authority_for(guild, &inviter.name).is_ok_and(GuildAuthority::can_recruit) {
            return Err("你没有收人的权限".into());
        }
        if !target.relations.guild_name.is_empty() {
            return Err("对方已经有帮派了".into());
        }
        if guild.members.len() >= guild.max_members() {
            return Err("帮派的人数已满".into());
        }
        self.pending_invites
            .entry(guild_name.clone())
            .or_default()
            .insert(
                target.name.clone(),
                PendingGuildInvitation {
                    inviter: inviter.name.clone(),
                    expires_at_unix_ms,
                },
            );
        Ok(guild_name)
    }

    /// The officer who sent `invited` a still-pending invitation to `guild_name`.
    pub fn pending_inviter(&self, guild_name: &str, invited: &str) -> Option<&str> {
        self.pending_invites
            .get(guild_name)
            .and_then(|pending| pending.get(invited))
            .map(|invitation| invitation.inviter.as_str())
    }

    /// Consume a matching invitation and join its guild.  A failed join puts
    /// the capability back so transient validation errors do not lose it.
    pub fn accept_invite(
        &mut self,
        guild_name: &str,
        player: &mut PlayerState,
        now_unix_ms: u64,
    ) -> Result<String, String> {
        self.authorize(player, GuildOperation::DecideInvitation)?;
        let invitation = self
            .pending_invites
            .get_mut(guild_name)
            .and_then(|pending| pending.remove(&player.name))
            .ok_or_else(|| xlqy3_shared::tr!("没有找到该帮派邀请").to_string())?;
        if now_unix_ms >= invitation.expires_at_unix_ms {
            self.remove_empty_invite_bucket(guild_name);
            return Err("帮派邀请已过期".into());
        }
        match self.join(guild_name, player) {
            Ok(()) => {
                self.remove_empty_invite_bucket(guild_name);
                Ok(invitation.inviter)
            }
            Err(reason) => {
                self.pending_invites
                    .entry(guild_name.to_string())
                    .or_default()
                    .insert(player.name.clone(), invitation);
                Err(reason)
            }
        }
    }

    /// Consume a matching invitation without joining. Rejection is a terminal
    /// decision for this process-local capability.
    pub fn reject_invite(
        &mut self,
        guild_name: &str,
        player: &PlayerState,
        now_unix_ms: u64,
    ) -> Result<String, String> {
        self.authorize(player, GuildOperation::DecideInvitation)?;
        let invitation = self
            .pending_invites
            .get_mut(guild_name)
            .and_then(|pending| pending.remove(&player.name))
            .ok_or_else(|| xlqy3_shared::tr!("没有找到该帮派邀请").to_string())?;
        self.remove_empty_invite_bucket(guild_name);
        if now_unix_ms >= invitation.expires_at_unix_ms {
            return Err("帮派邀请已过期".into());
        }
        Ok(invitation.inviter)
    }

    /// Source `ApplyJoinGroup` (GameMain.cpp:9569) in its exact order: the
    /// officer's guild, the officer's `帮主` rank, the applicant's own guild,
    /// then capacity. The session layer is responsible for the same map.
    pub fn apply(
        &mut self,
        applicant: &PlayerState,
        officer: &PlayerState,
        expires_at_unix_ms: u64,
    ) -> Result<String, String> {
        let guild_name = officer.relations.guild_name.clone();
        let guild = self
            .guilds
            .get(&guild_name)
            .filter(|_| !guild_name.is_empty())
            .ok_or_else(|| xlqy3_shared::tr!("要加入的帮派不存在").to_string())?;
        if !authority_for(guild, &officer.name).is_ok_and(GuildAuthority::can_recruit) {
            return Err("对方没有收人的权限".into());
        }
        if !applicant.relations.guild_name.is_empty() {
            return Err("你已经有帮派了".into());
        }
        if guild.members.len() >= guild.max_members() {
            return Err("帮派的人数已满".into());
        }
        self.pending_applications
            .entry(guild_name.clone())
            .or_default()
            .insert(
                applicant.name.clone(),
                PendingGuildApplication {
                    officer: officer.name.clone(),
                    expires_at_unix_ms,
                },
            );
        Ok(guild_name)
    }

    pub fn accept_application(
        &mut self,
        officer: &PlayerState,
        applicant: &mut PlayerState,
        now_unix_ms: u64,
    ) -> Result<String, String> {
        self.authorize(officer, GuildOperation::DecideApplication)?;
        let guild_name = officer.relations.guild_name.clone();
        let application = self
            .pending_applications
            .get_mut(&guild_name)
            .and_then(|pending| pending.remove(&applicant.name))
            .ok_or_else(|| xlqy3_shared::tr!("没有找到该入帮申请").to_string())?;
        if now_unix_ms >= application.expires_at_unix_ms {
            self.remove_empty_application_bucket(&guild_name);
            return Err("入帮申请已过期".into());
        }
        if application.officer != officer.name {
            self.pending_applications
                .entry(guild_name)
                .or_default()
                .insert(applicant.name.clone(), application);
            return Err("该申请不是发给你的".into());
        }
        // Source AcceptJoinGroup reports the applicant's guild from the
        // officer's side.
        match self
            .join(&officer.relations.guild_name, applicant)
            .map_err(|reason| {
                if reason == "你已经有帮派了" {
                    xlqy3_shared::tr!("对方已经有帮派了").to_string()
                } else {
                    reason
                }
            }) {
            Ok(()) => {
                self.remove_empty_application_bucket(&officer.relations.guild_name);
                Ok(officer.relations.guild_name.clone())
            }
            Err(reason) => {
                self.pending_applications
                    .entry(officer.relations.guild_name.clone())
                    .or_default()
                    .insert(applicant.name.clone(), application);
                Err(reason)
            }
        }
    }

    pub fn reject_application(
        &mut self,
        officer: &PlayerState,
        applicant_name: &str,
        now_unix_ms: u64,
    ) -> Result<String, String> {
        self.authorize(officer, GuildOperation::DecideApplication)?;
        let guild_name = officer.relations.guild_name.clone();
        let application = self
            .pending_applications
            .get_mut(&guild_name)
            .and_then(|pending| pending.remove(applicant_name))
            .ok_or_else(|| xlqy3_shared::tr!("没有找到该入帮申请").to_string())?;
        if now_unix_ms >= application.expires_at_unix_ms {
            self.remove_empty_application_bucket(&guild_name);
            return Err("入帮申请已过期".into());
        }
        if application.officer != officer.name {
            self.pending_applications
                .entry(guild_name)
                .or_default()
                .insert(applicant_name.to_string(), application);
            return Err("该申请不是发给你的".into());
        }
        self.remove_empty_application_bucket(&officer.relations.guild_name);
        Ok(officer.relations.guild_name.clone())
    }

    fn remove_empty_invite_bucket(&mut self, guild_name: &str) {
        if self
            .pending_invites
            .get(guild_name)
            .is_some_and(HashMap::is_empty)
        {
            self.pending_invites.remove(guild_name);
        }
    }

    fn remove_empty_application_bucket(&mut self, guild_name: &str) {
        if self
            .pending_applications
            .get(guild_name)
            .is_some_and(HashMap::is_empty)
        {
            self.pending_applications.remove(guild_name);
        }
    }

    /// Add a player to a guild: source `AgreeJoinGroup` / `AcceptJoinGroup`
    /// (own guild, then the 100 treasury cost). The original re-checks no
    /// capacity here; the roster cap stays as a structural guard so a durable
    /// guild never exceeds `level * 10` members.
    pub fn join(&mut self, guild_name: &str, player: &mut PlayerState) -> Result<(), String> {
        if !player.relations.guild_name.is_empty() {
            return Err("你已经有帮派了".into());
        }
        let guild = self
            .guilds
            .get_mut(guild_name)
            .ok_or(xlqy3_shared::tr!("帮派不存在"))?;
        if guild.money < JOIN_TREASURY_COST {
            return Err("帮派资金不足".into());
        }
        if guild.members.len() >= guild.max_members() {
            return Err("帮派的人数已满".into());
        }

        guild.members.insert(
            player.name.clone(),
            GuildMember {
                name: player.name.clone(),
                rank: xlqy3_shared::tr!("帮众").into(),
                title: xlqy3_shared::tr!("弟子").into(),
                level: player.progress.level,
                online: true,
                contribution: 0,
                online_client: player.conn.online_client.presented(),
            },
        );
        guild.member_order.push(player.name.clone());
        guild.money -= JOIN_TREASURY_COST;
        player.relations.guild_name = guild_name.to_string();
        player.conn.guild_place = xlqy3_shared::tr!("帮众").to_string();
        // AcceptJoinGroup / AgreeJoinGroup: SetSpcTitle(Mpc, "弟子")
        // (GameMain.cpp:9628, 9709).
        player.conn.guild_title = xlqy3_shared::tr!("弟子").to_string();
        Ok(())
    }

    /// Remove a player from their guild.
    pub fn leave(&mut self, player: &mut PlayerState, reason: &str) -> Result<(), String> {
        // Original client Menpai.cpp LeaveGroup checks the reason first.
        source_reason(reason, 8)?;
        self.authorize(player, GuildOperation::Leave)?;
        if player.relations.guild_name.is_empty() {
            return Err("你没有加入帮派".into());
        }
        let guild_name = player.relations.guild_name.clone();
        let guild = self
            .guilds
            .get_mut(&guild_name)
            .ok_or(xlqy3_shared::tr!("帮派不存在"))?;

        if guild.master == player.name {
            return Err("帮主不能离开帮派".into());
        }
        if player.wallet.gold < LEAVE_GOLD_COST {
            return Err("离开帮派需要交纳100两费用".into());
        }

        guild.members.remove(&player.name);
        guild.member_order.retain(|name| name != &player.name);
        player.wallet.gold -= LEAVE_GOLD_COST;
        player.relations.guild_name.clear();
        player.conn.guild_place.clear();
        self.drop_member_invites(&guild_name, &player.name);

        Ok(())
    }

    /// A departing member takes along only the invitation addressed to them
    /// and the ones they sent; the other officers' invitations stay valid.
    /// `AgreeJoinGroup` resolves the inviter's current guild
    /// (GameMain.cpp:9686-9693), so an invitation from a former member is void.
    fn drop_member_invites(&mut self, guild_name: &str, member: &str) {
        if let Some(pending) = self.pending_invites.get_mut(guild_name) {
            pending.retain(|invited, invitation| invited != member && invitation.inviter != member);
        }
        self.remove_empty_invite_bucket(guild_name);
    }

    /// Source `KickMember` (GameMain.cpp:9839): the original client checks
    /// the reason, then the server requires a `帮主` rank and refuses any
    /// target whose rank contains `帮主` (so an officer cannot kick himself).
    pub fn kick(
        &mut self,
        actor: &PlayerState,
        target_name: &str,
        reason: &str,
    ) -> Result<(), String> {
        source_reason(reason, 8)?;
        self.authorize(actor, GuildOperation::Kick)?;
        let guild = self.actor_guild_mut(actor)?;
        let target = guild
            .members
            .get(target_name)
            .ok_or_else(|| xlqy3_shared::tr!("该玩家不在帮派中").to_string())?;
        if target.rank.contains("帮主") || target_name == guild.master {
            return Err("不能开除帮主".into());
        }
        guild.members.remove(target_name);
        guild.member_order.retain(|name| name != target_name);
        let guild_name = actor.relations.guild_name.clone();
        self.drop_member_invites(&guild_name, target_name);
        Ok(())
    }

    /// Source `RecvGroupMessage` (GameMain.cpp:9439) behind the original
    /// client's Menpai.cpp `SendGroupMessage` checks: at least 8 bytes, the
    /// master only, at most `10 + level` notices; then `IsValidName`. The
    /// input box caps a notice at 44 bytes. Notices are keyed by text, so
    /// publishing an existing text adds nothing.
    pub fn publish_notice(
        &mut self,
        actor: &PlayerState,
        text: &str,
        created_at_unix_ms: u64,
    ) -> Result<u64, String> {
        let bytes = gbk_len(text);
        if bytes < 8 {
            return Err("帮派公告内容太短".into());
        }
        if bytes > 44 {
            return Err("帮派公告内容太长".into());
        }
        self.authorize(actor, GuildOperation::PublishNotice)?;
        let guild = self.actor_guild_mut(actor)?;
        if guild.notices.len() >= 10 + guild.level.max(0) as usize {
            return Err("帮派公告已经满了".into());
        }
        if !source_valid_text(text) {
            return Err("输入文字不合法".into());
        }
        if let Some(existing) = guild.notices.iter().find(|notice| notice.text == text) {
            return Ok(existing.id);
        }
        let id = guild
            .notices
            .iter()
            .map(|notice| notice.id)
            .max()
            .unwrap_or(0)
            .checked_add(1)
            .ok_or_else(|| xlqy3_shared::tr!("帮派公告编号溢出").to_string())?;
        guild.notices.push(GuildNotice {
            id,
            author: actor.name.clone(),
            text: text.to_string(),
            created_at_unix_ms,
        });
        Ok(id)
    }

    pub fn delete_notice(&mut self, actor: &PlayerState, notice_id: u64) -> Result<(), String> {
        self.authorize(actor, GuildOperation::DeleteNotice)?;
        let guild = self.actor_guild_mut(actor)?;
        let before = guild.notices.len();
        guild.notices.retain(|notice| notice.id != notice_id);
        if guild.notices.len() == before {
            return Err("找不到该帮派公告".into());
        }
        Ok(())
    }

    pub fn assign_rank(
        &mut self,
        actor: &PlayerState,
        target_name: &str,
        rank: &str,
    ) -> Result<(), String> {
        // Original client Menpai.cpp AssignPlace, then AssignGroupPlace.
        source_name_length(rank, xlqy3_shared::tr!("职位名称"))?;
        self.authorize(actor, GuildOperation::AssignRank)?;
        let guild = self.actor_guild_mut(actor)?;
        if target_name == guild.master {
            return Err("不能改变帮主的职位".into());
        }
        if rank == "帮主" {
            return Err("帮主的职位不能任命".into());
        }
        if !source_valid_text(rank) {
            return Err("输入文字不合法".into());
        }
        guild
            .members
            .get_mut(target_name)
            .ok_or_else(|| xlqy3_shared::tr!("该玩家不在帮派中").to_string())?
            .rank = rank.to_string();
        Ok(())
    }

    pub fn assign_title(
        &mut self,
        actor: &PlayerState,
        target_name: &str,
        title: &str,
    ) -> Result<(), String> {
        // Original client Menpai.cpp AssignTitle, then AssignGroupTitle.
        source_name_length(title, xlqy3_shared::tr!("称号内容"))?;
        self.authorize(actor, GuildOperation::AssignTitle)?;
        let guild = self.actor_guild_mut(actor)?;
        if !source_valid_text(title) {
            return Err("输入文字不合法".into());
        }
        guild
            .members
            .get_mut(target_name)
            .ok_or_else(|| xlqy3_shared::tr!("该玩家不在帮派中").to_string())?
            .title = title.to_string();
        Ok(())
    }

    /// Source `TransferMaster` (GameMain.cpp:9891) checks that run before
    /// the target is looked up on the master's map: master only, then not
    /// to oneself. The original client sends any reason up to 18 bytes.
    pub(crate) fn check_transfer_actor(
        &self,
        actor: &PlayerState,
        target_name: &str,
        reason: &str,
    ) -> Result<(), String> {
        source_reason(reason, 0)?;
        self.authorize(actor, GuildOperation::TransferMaster)?;
        if actor.name == target_name {
            return Err("不能传位给自己".into());
        }
        Ok(())
    }

    pub fn transfer_master(
        &mut self,
        actor: &mut PlayerState,
        target: &mut PlayerState,
        reason: &str,
    ) -> Result<(), String> {
        self.check_transfer_actor(actor, &target.name, reason)?;
        let guild = self.actor_guild_mut(actor)?;
        if actor.relations.guild_name != target.relations.guild_name
            || !guild.members.contains_key(&target.name)
        {
            return Err("只能传位给本帮派弟子".into());
        }
        guild.master.clone_from(&target.name);
        guild
            .members
            .get_mut(&actor.name)
            .expect("master member")
            .rank = xlqy3_shared::tr!("帮众").into();
        guild
            .members
            .get_mut(&target.name)
            .expect("target member")
            .rank = "帮主".into();
        guild.member_order.retain(|name| name != &target.name);
        guild.member_order.insert(0, target.name.clone());
        actor.conn.guild_place = xlqy3_shared::tr!("帮众").into();
        target.conn.guild_place = "帮主".into();
        Ok(())
    }

    /// Source `DismissGroup` (GameMain.cpp:9945): master only. The original
    /// client sends any reason up to its 18-byte input box, even an empty one.
    pub fn dissolve(&mut self, actor: &PlayerState, reason: &str) -> Result<Vec<String>, String> {
        source_reason(reason, 0)?;
        self.authorize(actor, GuildOperation::Dissolve)?;
        let guild_name = actor.relations.guild_name.clone();
        let members = self.actor_guild(actor)?.member_order.clone();
        self.guilds.remove(&guild_name);
        self.pending_invites.remove(&guild_name);
        self.pending_applications.remove(&guild_name);
        Ok(members)
    }

    /// Donate gold to the guild treasury.
    pub fn donate(&mut self, player: &mut PlayerState, gold: u64) -> Result<(), String> {
        self.authorize(player, GuildOperation::Donate)?;
        if player.relations.guild_name.is_empty() {
            return Err("你没有加入帮派".into());
        }
        // AddGroupMoney (GameMain.cpp:10000-10002) returns without a line
        // for a zero or unaffordable amount: the refusal has no text.
        if gold == 0 || player.wallet.gold < gold {
            return Err(String::new());
        }
        let guild = self
            .guilds
            .get_mut(&player.relations.guild_name)
            .ok_or(xlqy3_shared::tr!("帮派不存在"))?;
        let amount =
            i64::try_from(gold).map_err(|_| xlqy3_shared::tr!("帮费数量溢出").to_string())?;
        let money = guild
            .money
            .checked_add(amount)
            .ok_or_else(|| xlqy3_shared::tr!("帮派资金溢出").to_string())?;
        player.wallet.gold -= gold;
        guild.money = money;
        Ok(())
    }

    /// Source `CheckGroupName` (GameMain.cpp:10149) in its exact message
    /// order, without the abuse-list term check (user decisions S10 and
    /// 2026-11-17).
    pub(crate) fn source_check_group_name(
        &self,
        name: &str,
        founder: &PlayerState,
    ) -> Result<(), String> {
        let (encoded, _, had_errors) = encoding_rs::GBK.encode(name);
        if encoded.len() < 4 {
            return Err("帮派名称太短".into());
        }
        if encoded.len() > 10 {
            return Err("帮派名称太长".into());
        }
        if !founder.relations.guild_name.is_empty() {
            return Err("你已经在帮派里了".into());
        }
        if had_errors || !crate::task_ir::source_valid_task_string_value(name) {
            return Err("帮派名称不合法".into());
        }
        if self.guilds.contains_key(name) {
            return Err("帮派名称已经存在".into());
        }
        Ok(())
    }

    /// Direct free creation (user decision 2026-11-17, an intentional
    /// divergence from `Task/杭州城/创建帮派.txt`): only `CheckGroupName`, then
    /// `CreateGroup`. No gold, level, fame or 奉天令牌 is required or taken.
    pub(crate) fn create_free(
        &mut self,
        name: &str,
        founder: &mut PlayerState,
    ) -> Result<(), String> {
        self.source_check_group_name(name, founder)?;
        self.create(name, founder)
    }

    /// Source `AddGroupExp` (GameMain.cpp:10028): add guild experience, level
    /// once when the pre-add level's `L^3*10` threshold is reached, and credit
    /// the member's 贡献 by one. Returns whether the guild leveled.
    pub(crate) fn add_source_member_exp(
        &mut self,
        guild_name: &str,
        member_name: &str,
        exp: i64,
    ) -> Option<bool> {
        let guild = self.guilds.get_mut(guild_name)?;
        guild.exp = guild.exp.saturating_add(exp);
        let level = i64::from(guild.level);
        let leveled = guild.exp >= level.saturating_mul(level).saturating_mul(level) * 10;
        if leveled {
            guild.level = guild.level.saturating_add(1);
        }
        if let Some(member) = guild.members.get_mut(member_name) {
            member.contribution = member.contribution.saturating_add(1);
        }
        Some(leveled)
    }

    fn actor_guild(&self, actor: &PlayerState) -> Result<&Guild, String> {
        if actor.relations.guild_name.is_empty() {
            return Err("你没有加入帮派".into());
        }
        let guild = self
            .guilds
            .get(&actor.relations.guild_name)
            .ok_or(xlqy3_shared::tr!("帮派不存在"))?;
        authority_for(guild, &actor.name)?;
        Ok(guild)
    }

    fn actor_guild_mut(&mut self, actor: &PlayerState) -> Result<&mut Guild, String> {
        if actor.relations.guild_name.is_empty() {
            return Err("你没有加入帮派".into());
        }
        let guild = self
            .guilds
            .get_mut(&actor.relations.guild_name)
            .ok_or(xlqy3_shared::tr!("帮派不存在"))?;
        authority_for(guild, &actor.name)?;
        Ok(guild)
    }

    /// Find a guild by member name.
    pub fn find_by_member(&self, name: &str) -> Option<&Guild> {
        self.guilds.values().find(|g| g.members.contains_key(name))
    }

    /// Move a committed character identity through the process-local guild
    /// projection. Guild membership order is not source-significant here.
    pub(crate) fn rename_member(&mut self, old_name: &str, new_name: &str) {
        for guild in self.guilds.values_mut() {
            if let Some(mut member) = guild.members.remove(old_name) {
                member.name = new_name.to_string();
                guild.members.insert(new_name.to_string(), member);
            }
            for name in &mut guild.member_order {
                if name == old_name {
                    *name = new_name.to_string();
                }
            }
            if guild.master == old_name {
                guild.master = new_name.to_string();
            }
        }
        for pending in self.pending_invites.values_mut() {
            if let Some(invitation) = pending.get_mut(old_name) {
                invitation.inviter = new_name.to_string();
            }
            if let Some(invitation) = pending.remove(old_name) {
                pending.insert(new_name.to_string(), invitation);
            }
        }
        for pending in self.pending_applications.values_mut() {
            if let Some(application) = pending.get_mut(old_name) {
                application.officer = new_name.to_string();
            }
            if let Some(application) = pending.remove(old_name) {
                pending.insert(new_name.to_string(), application);
            }
        }
    }

    /// Rebuild the source process-local `m_Place` cache at login/reconnect.
    ///
    /// The selected server repairs a guild master omitted from the member
    /// rows, but clears every other stale guild identity.
    pub(crate) fn restore_player_runtime(&self, player: &mut PlayerState) {
        if player.relations.guild_name.is_empty() {
            player.conn.guild_place.clear();
            return;
        }

        let Some(guild) = self.guilds.get(&player.relations.guild_name) else {
            player.relations.guild_name.clear();
            player.conn.guild_place.clear();
            return;
        };
        if let Some(member) = guild.members.get(&player.name) {
            // GameMain.cpp:10071-10072 reads both 职位 and 称号 at login.
            player.conn.guild_place.clone_from(&member.rank);
            player.conn.guild_title.clone_from(&member.title);
        } else if guild.master == player.name {
            player.conn.guild_place = "帮主".to_string();
        } else {
            player.relations.guild_name.clear();
            player.conn.guild_place.clear();
        }
    }

    pub(crate) fn source_snapshots(&self) -> HashMap<String, SourceGuildSnapshot> {
        self.guilds
            .iter()
            .map(|(name, guild)| {
                (
                    name.clone(),
                    SourceGuildSnapshot {
                        name: guild.name.clone(),
                        master: guild.master.clone(),
                        member_places: guild
                            .members
                            .iter()
                            .map(|(member_name, member)| (member_name.clone(), member.rank.clone()))
                            .collect(),
                        members: guild
                            .member_order
                            .iter()
                            .filter(|member_name| guild.members.contains_key(*member_name))
                            .cloned()
                            .collect(),
                    },
                )
            })
            .collect()
    }
}

fn authority_for(guild: &Guild, player_name: &str) -> Result<GuildAuthority, String> {
    let member = guild
        .members
        .get(player_name)
        .ok_or_else(|| xlqy3_shared::tr!("你不是该帮派成员").to_string())?;
    Ok(if guild.master == player_name {
        GuildAuthority::Master
    } else if member.rank.contains("帮主") {
        GuildAuthority::Deputy
    } else {
        GuildAuthority::Member
    })
}

fn source_text_length(value: &str, minimum: usize, maximum: usize) -> bool {
    source_valid_text(value) && (minimum..=maximum).contains(&gbk_len(value))
}

/// GBK byte length, the unit of every original client/server limit.
fn gbk_len(value: &str) -> usize {
    encoding_rs::GBK.encode(value).0.len()
}

/// Source `IsValidName`, plus GBK representability.
fn source_valid_text(value: &str) -> bool {
    !encoding_rs::GBK.encode(value).2 && crate::task_ir::source_valid_task_string_value(value)
}

/// Original client Menpai.cpp reason inputs: an 18-byte input box, and
/// `strlen < 8` → 理由太短 for leave and kick. Reasons are not validated
/// by `IsValidName`.
fn source_reason(reason: &str, minimum: usize) -> Result<(), String> {
    let bytes = gbk_len(reason);
    if bytes < minimum {
        return Err("理由太短".into());
    }
    if bytes > 18 {
        return Err("理由太长".into());
    }
    Ok(())
}

/// Original client Menpai.cpp AssignPlace / AssignTitle: 4..=8 bytes.
fn source_name_length(value: &str, label: &str) -> Result<(), String> {
    let bytes = gbk_len(value);
    if bytes < 4 {
        return Err(xlqy3_shared::tr!(fmt "{label}太短"));
    }
    if bytes > 8 {
        return Err(xlqy3_shared::tr!(fmt "{label}太长"));
    }
    Ok(())
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod permission_tests;

#[cfg(test)]
mod tests {
    use super::*;

    const NOW_MS: u64 = 1_000;
    const EXPIRES_MS: u64 = NOW_MS + GUILD_CAPABILITY_TTL_MS;

    fn make_player(name: &str, fame: i32) -> PlayerState {
        let mut p = PlayerState::default();
        p.name = name.into();
        p.standing.fame = fame;
        p.wallet.gold = 100_000;
        p
    }

    fn fund(reg: &mut GuildRegistry) {
        reg.guilds.get_mut("测试帮").unwrap().money = 10_000;
    }

    #[test]
    fn create_guild() {
        let mut reg = GuildRegistry::new();
        let mut p = make_player("Leader", 30);
        assert!(reg.create("测试帮", &mut p).is_ok());
        assert_eq!(p.relations.guild_name, "测试帮");
        assert_eq!(p.conn.guild_place, "帮主");
        assert_eq!(reg.guilds["测试帮"].master, "Leader");
        assert_eq!(reg.guilds["测试帮"].level, 1);
    }

    #[test]
    fn join_guild() {
        let mut reg = GuildRegistry::new();
        let mut leader = make_player("Leader", 30);
        reg.create("测试帮", &mut leader).unwrap();
        fund(&mut reg);

        let mut member = make_player("Member", 0);
        assert!(reg.join("测试帮", &mut member).is_ok());
        assert_eq!(member.relations.guild_name, "测试帮");
        assert_eq!(member.conn.guild_place, "帮众");
        assert_eq!(reg.guilds["测试帮"].members.len(), 2);
    }

    #[test]
    fn founding_sets_the_master_title_and_joining_sets_the_disciple_title() {
        // Arrange: CreateGroup SetSpcTitle 掌门, AgreeJoinGroup SetSpcTitle 弟子.
        let mut reg = GuildRegistry::new();
        let mut leader = make_player("Leader", 30);
        let mut member = make_player("Member", 0);

        // Act
        reg.create("测试帮", &mut leader).unwrap();
        fund(&mut reg);
        reg.join("测试帮", &mut member).unwrap();

        // Assert
        assert_eq!(leader.conn.guild_title, "掌门");
        assert_eq!(member.conn.guild_title, "弟子");
    }

    #[test]
    fn an_unaffordable_donation_is_refused_without_a_line() {
        // Arrange
        let mut reg = GuildRegistry::new();
        let mut leader = make_player("Leader", 30);
        reg.create("测试帮", &mut leader).unwrap();
        leader.wallet.gold = 10;

        // Act
        let result = reg.donate(&mut leader, 11);

        // Assert
        assert_eq!(result, Err(String::new()));
        assert_eq!(leader.wallet.gold, 10);
    }

    #[test]
    fn login_restores_the_title_from_the_member_row() {
        // Arrange: GameMain.cpp:10071-10072 reads 称号 with 职位.
        let mut reg = GuildRegistry::new();
        let mut leader = make_player("Leader", 30);
        reg.create("测试帮", &mut leader).unwrap();
        reg.guilds
            .get_mut("测试帮")
            .unwrap()
            .members
            .get_mut("Leader")
            .unwrap()
            .title = "长老".into();
        let mut returning = make_player("Leader", 30);
        returning.relations.guild_name = "测试帮".into();

        // Act
        reg.restore_player_runtime(&mut returning);

        // Assert
        assert_eq!(returning.conn.guild_title, "长老");
    }

    #[test]
    fn invite_is_single_use_and_requires_an_officer() {
        let mut reg = GuildRegistry::new();
        let mut leader = make_player("Leader", 30);
        reg.create("测试帮", &mut leader).unwrap();
        fund(&mut reg);
        let target = make_player("Target", 0);

        assert_eq!(reg.invite(&leader, &target, EXPIRES_MS).unwrap(), "测试帮");
        let mut accepted = target.clone();
        assert_eq!(
            reg.accept_invite("测试帮", &mut accepted, NOW_MS).unwrap(),
            "Leader"
        );
        assert_eq!(accepted.conn.guild_place, "帮众");
        assert_eq!(
            reg.accept_invite("测试帮", &mut target.clone(), NOW_MS)
                .unwrap_err(),
            "没有找到该帮派邀请"
        );

        let mut member = make_player("Member", 0);
        reg.join("测试帮", &mut member).unwrap();
        let outsider = make_player("Outsider", 0);
        assert_eq!(
            reg.invite(&member, &outsider, EXPIRES_MS).unwrap_err(),
            "你没有收人的权限"
        );
    }

    #[test]
    fn invite_rejection_preserves_capability_until_join_succeeds() {
        let mut reg = GuildRegistry::new();
        let mut leader = make_player("Leader", 30);
        reg.create("测试帮", &mut leader).unwrap();
        fund(&mut reg);
        let mut target = make_player("Target", 0);
        reg.invite(&leader, &target, EXPIRES_MS).unwrap();
        target.relations.guild_name = "其他帮".into();
        assert_eq!(
            reg.accept_invite("测试帮", &mut target, NOW_MS)
                .unwrap_err(),
            "你已经有帮派了"
        );
        target.relations.guild_name.clear();
        assert!(reg.accept_invite("测试帮", &mut target, NOW_MS).is_ok());
    }

    #[test]
    fn invitation_expires_at_the_exact_server_deadline_and_is_single_use() {
        let mut reg = GuildRegistry::new();
        let mut leader = make_player("Leader", 30);
        reg.create("测试帮", &mut leader).unwrap();
        fund(&mut reg);
        let mut target = make_player("Target", 0);
        reg.invite(&leader, &target, EXPIRES_MS).unwrap();

        assert_eq!(
            reg.accept_invite("测试帮", &mut target, EXPIRES_MS)
                .unwrap_err(),
            "帮派邀请已过期"
        );
        assert_eq!(
            reg.accept_invite("测试帮", &mut target, EXPIRES_MS)
                .unwrap_err(),
            "没有找到该帮派邀请"
        );
        assert!(target.relations.guild_name.is_empty());
        assert_eq!(reg.guilds["测试帮"].money, 10_000);
    }

    #[test]
    fn application_expires_without_joining_or_charging_the_guild() {
        let (mut registry, _, deputy, _, mut outsider) = four_authorities();
        let money_before = registry.guilds["测试帮"].money;
        registry.apply(&outsider, &deputy, EXPIRES_MS).unwrap();

        assert_eq!(
            registry
                .accept_application(&deputy, &mut outsider, EXPIRES_MS)
                .unwrap_err(),
            "入帮申请已过期"
        );
        assert_eq!(
            registry
                .reject_application(&deputy, &outsider.name, EXPIRES_MS)
                .unwrap_err(),
            "没有找到该入帮申请"
        );
        assert!(outsider.relations.guild_name.is_empty());
        assert_eq!(registry.guilds["测试帮"].money, money_before);
    }

    #[test]
    fn leave_guild() {
        let mut reg = GuildRegistry::new();
        let mut leader = make_player("Leader", 30);
        reg.create("测试帮", &mut leader).unwrap();
        fund(&mut reg);

        let mut member = make_player("Member", 0);
        reg.join("测试帮", &mut member).unwrap();

        assert!(reg.leave(&mut member, "测试离帮理由").is_ok());
        assert!(member.relations.guild_name.is_empty());
        assert!(member.conn.guild_place.is_empty());
        assert_eq!(reg.guilds["测试帮"].members.len(), 1);
    }

    #[test]
    fn a_member_leaving_keeps_the_officers_pending_invitations() {
        // Arrange
        let (mut registry, master, _, mut member, outsider) = four_authorities();
        registry.invite(&master, &outsider, EXPIRES_MS).unwrap();

        // Act
        registry.leave(&mut member, "测试离帮理由").unwrap();

        // Assert
        let mut invited = outsider.clone();
        assert_eq!(
            registry.accept_invite("测试帮", &mut invited, NOW_MS),
            Ok(master.name.clone())
        );
    }

    #[test]
    fn an_inviter_leaving_voids_only_their_own_invitations() {
        // Arrange
        let (mut registry, master, mut deputy, _, outsider) = four_authorities();
        let second = make_player("测试外人二", 0);
        registry.invite(&master, &outsider, EXPIRES_MS).unwrap();
        registry.invite(&deputy, &second, EXPIRES_MS).unwrap();

        // Act
        registry.leave(&mut deputy, "测试离帮理由").unwrap();

        // Assert
        assert_eq!(
            registry
                .accept_invite("测试帮", &mut second.clone(), NOW_MS)
                .unwrap_err(),
            "没有找到该帮派邀请"
        );
        assert!(registry
            .accept_invite("测试帮", &mut outsider.clone(), NOW_MS)
            .is_ok());
    }

    #[test]
    fn restore_runtime_loads_member_repairs_master_and_clears_stale_identity() {
        let mut reg = GuildRegistry::new();
        let mut leader = make_player("Leader", 30);
        reg.create("测试帮", &mut leader).unwrap();
        fund(&mut reg);
        let mut member = make_player("Member", 0);
        reg.join("测试帮", &mut member).unwrap();
        reg.guilds
            .get_mut("测试帮")
            .unwrap()
            .members
            .get_mut("Member")
            .unwrap()
            .rank = "长老".into();

        member.conn.guild_place = "过期职位".into();
        reg.restore_player_runtime(&mut member);
        assert_eq!(
            (
                member.relations.guild_name.as_str(),
                member.conn.guild_place.as_str()
            ),
            ("测试帮", "长老")
        );

        reg.guilds
            .get_mut("测试帮")
            .unwrap()
            .members
            .remove("Leader");
        leader.conn.guild_place.clear();
        reg.restore_player_runtime(&mut leader);
        assert_eq!(
            (
                leader.relations.guild_name.as_str(),
                leader.conn.guild_place.as_str()
            ),
            ("测试帮", "帮主")
        );

        let mut nonmember = make_player("Outsider", 0);
        nonmember.relations.guild_name = "测试帮".into();
        nonmember.conn.guild_place = "伪造职位".into();
        reg.restore_player_runtime(&mut nonmember);
        assert!(nonmember.relations.guild_name.is_empty());
        assert!(nonmember.conn.guild_place.is_empty());

        let mut missing = make_player("MissingGuild", 0);
        missing.relations.guild_name = "不存在".into();
        missing.conn.guild_place = "伪造职位".into();
        reg.restore_player_runtime(&mut missing);
        assert!(missing.relations.guild_name.is_empty());
        assert!(missing.conn.guild_place.is_empty());

        let mut unaffiliated = make_player("Unaffiliated", 0);
        unaffiliated.conn.guild_place = "伪造职位".into();
        reg.restore_player_runtime(&mut unaffiliated);
        assert!(unaffiliated.conn.guild_place.is_empty());
    }

    #[test]
    fn task_snapshot_is_an_immutable_exact_name_and_position_projection() {
        let mut reg = GuildRegistry::new();
        let mut leader = make_player("Leader", 30);
        reg.create("测试帮", &mut leader).unwrap();
        fund(&mut reg);
        let mut member = make_player("Member", 0);
        reg.join("测试帮", &mut member).unwrap();

        let snapshot = reg.source_snapshots();
        let selected = &snapshot["测试帮"];
        assert_eq!(selected.name, "测试帮");
        assert_eq!(selected.master, "Leader");
        assert_eq!(selected.member_places["Leader"], "帮主");
        assert_eq!(selected.member_places["Member"], "帮众");
        assert!(!snapshot.contains_key("测试幫"));

        reg.guilds
            .get_mut("测试帮")
            .unwrap()
            .members
            .get_mut("Member")
            .unwrap()
            .rank = "长老".into();
        assert_eq!(
            snapshot["测试帮"].member_places["Member"], "帮众",
            "an in-flight task projection must not observe later registry edits"
        );
    }

    #[test]
    fn kick_member() {
        let mut reg = GuildRegistry::new();
        let mut leader = make_player("Leader", 30);
        reg.create("测试帮", &mut leader).unwrap();
        fund(&mut reg);

        let mut member = make_player("Member", 0);
        reg.join("测试帮", &mut member).unwrap();

        assert!(reg.kick(&leader, "Member", "测试开除理由").is_ok());
        assert_eq!(reg.guilds["测试帮"].members.len(), 1);
    }

    #[test]
    fn donate_gold() {
        let mut reg = GuildRegistry::new();
        let mut leader = make_player("Leader", 30);
        reg.create("测试帮", &mut leader).unwrap();

        let initial_gold = leader.wallet.gold;
        assert!(reg.donate(&mut leader, 5000).is_ok());
        assert_eq!(leader.wallet.gold, initial_gold - 5000);
        assert_eq!(reg.guilds["测试帮"].money, 5000);
    }

    #[test]
    fn max_members_enforced() {
        let mut reg = GuildRegistry::new();
        let mut leader = make_player("Leader", 30);
        reg.create("测试帮", &mut leader).unwrap();
        fund(&mut reg);

        // Source rule: a guild has `level * 10` member slots.
        for i in 1..=9 {
            let mut m = make_player(&format!("M{i}"), 0);
            assert!(reg.join("测试帮", &mut m).is_ok());
        }
        let mut overflow = make_player("Overflow", 0);
        assert!(reg.join("测试帮", &mut overflow).is_err());
    }

    #[test]
    fn recovered_registry_validates_roster_and_resets_presence() {
        let mut reg = GuildRegistry::new();
        let mut leader = make_player("Leader", 30);
        reg.create("测试帮", &mut leader).unwrap();
        fund(&mut reg);
        let mut member = make_player("Member", 0);
        reg.join("测试帮", &mut member).unwrap();

        assert!(reg.guilds["测试帮"].members.values().all(|m| m.online));
        reg.prepare_recovered().unwrap();
        assert!(reg.guilds["测试帮"].members.values().all(|m| !m.online));

        reg.guilds
            .get_mut("测试帮")
            .unwrap()
            .member_order
            .push("Member".into());
        assert!(reg.prepare_recovered().is_err());
    }

    #[test]
    fn member_presence_changes_only_the_matching_roster_entry() {
        let mut reg = GuildRegistry::new();
        let mut leader = make_player("Leader", 30);
        reg.create("测试帮", &mut leader).unwrap();
        reg.prepare_recovered().unwrap();

        let web = xlqy3_shared::models::ClientKind::Web;
        assert_eq!(
            reg.set_member_presence("测试帮", "Leader", 42, true, web),
            Some("测试帮".into())
        );
        assert_eq!(
            reg.set_member_presence("测试帮", "Leader", 42, true, web),
            None
        );
        assert_eq!(
            reg.set_member_presence("测试帮", "Unknown", 1, true, web),
            None
        );
        let member = &reg.guilds["测试帮"].members["Leader"];
        assert!(member.online);
        assert_eq!(member.level, 42);
        assert_eq!(member.online_client, web);
    }

    #[test]
    fn member_presence_change_of_client_kind_republishes_the_roster() {
        // Arrange
        let mut reg = GuildRegistry::new();
        let mut leader = make_player("Leader", 30);
        reg.create("测试帮", &mut leader).unwrap();
        let desktop = xlqy3_shared::models::ClientKind::Desktop;
        let web = xlqy3_shared::models::ClientKind::Web;
        reg.set_member_presence("测试帮", "Leader", 30, true, desktop);

        // Act
        let changed = reg.set_member_presence("测试帮", "Leader", 30, true, web);

        // Assert
        assert_eq!(changed, Some("测试帮".into()));
        let views = reg.guilds["测试帮"].member_views();
        assert_eq!(views[0].online_client, web);
    }

    fn four_authorities() -> (
        GuildRegistry,
        PlayerState,
        PlayerState,
        PlayerState,
        PlayerState,
    ) {
        let mut registry = GuildRegistry::new();
        let mut master = make_player("测试掌门", 30);
        registry.create("测试帮", &mut master).unwrap();
        fund(&mut registry);
        let mut deputy = make_player("测试副手", 0);
        let mut member = make_player("测试帮众", 0);
        registry.join("测试帮", &mut deputy).unwrap();
        registry.join("测试帮", &mut member).unwrap();
        registry
            .guilds
            .get_mut("测试帮")
            .unwrap()
            .members
            .get_mut("测试副手")
            .unwrap()
            .rank = "副帮主".into();
        deputy.conn.guild_place = "副帮主".into();
        let outsider = make_player("测试外人", 0);
        (registry, master, deputy, member, outsider)
    }

    #[test]
    fn rejected_management_operations_leave_durable_state_unchanged() {
        let (mut registry, master, deputy, member, outsider) = four_authorities();
        let before = registry.clone();

        assert!(registry
            .publish_notice(&deputy, "这是一条足够长的公告", 1)
            .is_err());
        assert!(registry.delete_notice(&member, 1).is_err());
        assert!(registry.assign_rank(&deputy, &member.name, "长老").is_err());
        assert!(registry
            .assign_title(&member, &member.name, "弟子")
            .is_err());
        assert!(registry
            .kick(&member, &deputy.name, "测试开除理由")
            .is_err());
        assert!(registry.dissolve(&outsider, "测试解散原因").is_err());

        assert_eq!(registry, before);
        assert_eq!(master.conn.guild_place, "帮主");
    }

    #[test]
    fn source_management_lifecycle_is_atomic() {
        let (mut registry, mut master, deputy, mut member, _) = four_authorities();
        let notice_id = registry
            .publish_notice(&master, "测试帮派今日正常开放", 123)
            .unwrap();
        assert_eq!(
            registry.guilds["测试帮"].notices.last().unwrap().id,
            notice_id
        );
        registry.delete_notice(&master, notice_id).unwrap();
        registry.assign_rank(&master, &member.name, "长老").unwrap();
        registry
            .assign_title(&deputy, &member.name, "护法")
            .unwrap();
        assert_eq!(registry.guilds["测试帮"].members[&member.name].rank, "长老");
        assert_eq!(
            registry.guilds["测试帮"].members[&member.name].title,
            "护法"
        );

        let gold_before = member.wallet.gold;
        registry.leave(&mut member, "测试离帮理由").unwrap();
        assert_eq!(member.wallet.gold, gold_before - LEAVE_GOLD_COST);
        assert!(!registry.guilds["测试帮"].members.contains_key(&member.name));
        assert!(registry.leave(&mut master, "测试离帮理由").is_err());
    }

    #[test]
    fn source_transfer_reorders_roster_and_dissolve_returns_every_member() {
        let (mut registry, mut master, mut deputy, member, _) = four_authorities();
        registry
            .transfer_master(&mut master, &mut deputy, "测试传位")
            .unwrap();
        let guild = &registry.guilds["测试帮"];
        assert_eq!(guild.master, deputy.name);
        assert_eq!(guild.member_order[0], deputy.name);
        assert_eq!(guild.members[&master.name].rank, "帮众");
        assert_eq!(guild.members[&deputy.name].rank, "帮主");
        assert_eq!(master.conn.guild_place, "帮众");
        assert_eq!(deputy.conn.guild_place, "帮主");

        let removed = registry.dissolve(&deputy, "测试解散").unwrap();
        assert_eq!(removed, vec![deputy.name, master.name, member.name]);
        assert!(registry.guilds.is_empty());
    }

    #[test]
    fn application_and_invitation_charge_treasury_once() {
        let (mut registry, master, deputy, _, mut outsider) = four_authorities();
        let before = registry.guilds["测试帮"].money;
        registry.apply(&outsider, &deputy, EXPIRES_MS).unwrap();
        registry
            .accept_application(&deputy, &mut outsider, NOW_MS)
            .unwrap();
        assert_eq!(registry.guilds["测试帮"].money, before - JOIN_TREASURY_COST);
        assert!(registry
            .accept_application(&deputy, &mut outsider, NOW_MS)
            .is_err());
        assert_eq!(registry.guilds["测试帮"].money, before - JOIN_TREASURY_COST);

        let mut invited = make_player("受邀测试", 0);
        registry.invite(&master, &invited, EXPIRES_MS).unwrap();
        let before_invite = registry.guilds["测试帮"].money;
        registry
            .accept_invite("测试帮", &mut invited, NOW_MS)
            .unwrap();
        assert_eq!(
            registry.guilds["测试帮"].money,
            before_invite - JOIN_TREASURY_COST
        );
        assert!(registry
            .accept_invite("测试帮", &mut invited, NOW_MS)
            .is_err());
    }

    #[test]
    fn donation_overflow_boundaries() {
        let (mut registry, _, _, mut member, _) = four_authorities();
        assert!(registry.donate(&mut member, 0).is_err());
        let player_before = member.clone();
        registry.guilds.get_mut("测试帮").unwrap().money = i64::MAX;
        assert!(registry.donate(&mut member, 1).is_err());
        assert_eq!(member.wallet.gold, player_before.wallet.gold);
        assert_eq!(registry.guilds["测试帮"].money, i64::MAX);
    }

    fn newcomer() -> PlayerState {
        let mut founder = make_player("Founder", 0);
        founder.progress.level = 1;
        founder.wallet.gold = 0;
        founder.inventory.bag = vec![None; 200];
        founder
    }

    #[test]
    fn free_create_founds_a_guild_for_a_level_one_player_and_charges_nothing() {
        // Arrange
        let mut registry = GuildRegistry::new();
        let mut founder = newcomer();
        let before = founder.clone();

        // Act
        let result = registry.create_free("青云会", &mut founder);

        // Assert
        assert_eq!(result, Ok(()));
        assert_eq!(registry.guilds["青云会"].master, "Founder");
        assert_eq!(founder.relations.guild_name, "青云会");
        assert_eq!(
            (
                founder.wallet.gold,
                founder.progress.level,
                founder.standing.fame
            ),
            (
                before.wallet.gold,
                before.progress.level,
                before.standing.fame
            )
        );
        assert_eq!(
            format!("{:?}", founder.inventory),
            format!("{:?}", before.inventory)
        );
    }

    #[test]
    fn free_create_keeps_the_source_name_rules_and_creates_nothing() {
        // Arrange
        let mut in_guild = newcomer();
        in_guild.relations.guild_name = "旧帮".into();
        let cases = [
            ("青", newcomer(), "帮派名称太短"),
            ("青云会青云会", newcomer(), "帮派名称太长"),
            ("青云 会", newcomer(), "帮派名称不合法"),
            ("青云会", in_guild, "你已经在帮派里了"),
        ];

        // Act
        let outcomes: Vec<_> = cases
            .into_iter()
            .map(|(name, mut founder, expected)| {
                let mut registry = GuildRegistry::new();
                let result = registry.create_free(name, &mut founder);
                (result, expected, registry.guilds.is_empty())
            })
            .collect();

        // Assert
        for (result, expected, empty) in outcomes {
            assert_eq!(result, Err(expected.to_string()));
            assert!(empty, "{expected} must not create a guild");
        }
    }

    #[test]
    fn free_create_accepts_a_former_abuse_term_name() {
        // Arrange
        let mut registry = GuildRegistry::new();
        let mut founder = newcomer();

        // Act
        let result = registry.create_free("测试帮", &mut founder);

        // Assert
        assert_eq!(result, Ok(()));
    }

    #[test]
    fn free_create_rejects_an_existing_name_with_the_source_message() {
        // Arrange
        let mut registry = GuildRegistry::new();
        registry
            .create("青云会", &mut make_player("Other", 0))
            .unwrap();
        let mut founder = newcomer();

        // Act
        let result = registry.create_free("青云会", &mut founder);

        // Assert
        assert_eq!(result, Err("帮派名称已经存在".into()));
        assert!(founder.relations.guild_name.is_empty());
    }

    #[test]
    fn hourly_guild_exp_levels_at_the_cubic_threshold_and_credits_contribution() {
        // Arrange
        let mut registry = GuildRegistry::new();
        let mut leader = make_player("Leader", 30);
        registry.create("测试帮", &mut leader).unwrap();
        registry.guilds.get_mut("测试帮").unwrap().exp = 9;

        // Act
        let leveled = registry.add_source_member_exp("测试帮", "Leader", 1);

        // Assert
        let guild = &registry.guilds["测试帮"];
        assert_eq!(leveled, Some(true));
        assert_eq!((guild.level, guild.exp), (2, 10));
        assert_eq!(guild.members["Leader"].contribution, 1);
        assert_eq!(guild.max_members(), 20);
    }

    #[test]
    fn hourly_guild_exp_below_threshold_keeps_the_level() {
        // Arrange
        let mut registry = GuildRegistry::new();
        let mut leader = make_player("Leader", 30);
        registry.create("测试帮", &mut leader).unwrap();
        let guild = registry.guilds.get_mut("测试帮").unwrap();
        guild.level = 2;
        guild.exp = 10;

        // Act
        let leveled = registry.add_source_member_exp("测试帮", "Leader", 1);

        // Assert
        assert_eq!(leveled, Some(false));
        assert_eq!(registry.guilds["测试帮"].level, 2);
        assert_eq!(registry.add_source_member_exp("missing", "Leader", 1), None);
    }
}
