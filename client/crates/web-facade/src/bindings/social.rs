//! 好友 / 队伍 / 帮派 / 交易 methods of `WebFacade`. Rows are indices into
//! the current `play.social` view; names are resolved in Rust.

use wasm_bindgen::prelude::wasm_bindgen;

use super::{GameEvent, WebFacade, WebUiEvent};
use crate::game::{GuildAction, SocialAction, TradeAction};

impl WebFacade {
    fn social(&mut self, action: SocialAction) {
        self.client
            .dispatch(WebUiEvent::Game(GameEvent::Social(action)));
    }

    fn guild(&mut self, action: GuildAction) {
        self.social(SocialAction::Guild(action));
    }

    fn trade(&mut self, action: TradeAction) {
        self.social(SocialAction::Trade(action));
    }
}

#[wasm_bindgen]
impl WebFacade {
    pub fn friend_add(&mut self, name: String) {
        self.social(SocialAction::FriendAdd { name });
    }

    pub fn friend_remove(&mut self, name: String) {
        self.social(SocialAction::FriendRemove { name });
    }

    pub fn friend_decision(&mut self, requester: String, accept: bool) {
        self.social(SocialAction::FriendDecision { requester, accept });
    }

    pub fn team_create(&mut self) {
        self.social(SocialAction::TeamCreate);
    }

    pub fn team_invite(&mut self, name: String) {
        self.social(SocialAction::TeamInvite { name });
    }

    pub fn team_decision(&mut self, leader: String, accept: bool) {
        self.social(SocialAction::TeamDecision { leader, accept });
    }

    pub fn team_application_decision(&mut self, applicant: String, accept: bool) {
        self.social(SocialAction::TeamApplicationDecision { applicant, accept });
    }

    pub fn team_leave(&mut self) {
        self.social(SocialAction::TeamLeave);
    }

    pub fn team_kick(&mut self, member: u32) {
        self.social(SocialAction::TeamKick { member });
    }

    pub fn team_transfer(&mut self, member: u32) {
        self.social(SocialAction::TeamTransfer { member });
    }

    pub fn guild_invitation_decision(&mut self, guild_name: String, accept: bool) {
        self.guild(GuildAction::InvitationDecision { guild_name, accept });
    }

    pub fn guild_application_decision(&mut self, applicant: String, accept: bool) {
        self.guild(GuildAction::ApplicationDecision { applicant, accept });
    }

    pub fn guild_invite(&mut self, name: String) {
        self.guild(GuildAction::Invite { name });
    }

    pub fn guild_publish_notice(&mut self, text: String) {
        self.guild(GuildAction::PublishNotice { text });
    }

    pub fn guild_delete_notice(&mut self, notice: u32) {
        self.guild(GuildAction::DeleteNotice { notice });
    }

    pub fn guild_assign_rank(&mut self, member: u32, rank: String) {
        self.guild(GuildAction::AssignRank { member, rank });
    }

    pub fn guild_assign_title(&mut self, member: u32, title: String) {
        self.guild(GuildAction::AssignTitle { member, title });
    }

    pub fn guild_kick(&mut self, member: u32, reason: String) {
        self.guild(GuildAction::Kick { member, reason });
    }

    pub fn guild_leave(&mut self, reason: String) {
        self.guild(GuildAction::Leave { reason });
    }

    pub fn guild_transfer_master(&mut self, member: u32, reason: String) {
        self.guild(GuildAction::TransferMaster { member, reason });
    }

    pub fn guild_donate(&mut self, gold: u32) {
        self.guild(GuildAction::Donate {
            gold: u64::from(gold),
        });
    }

    pub fn trade_request(&mut self, player: u32) {
        self.trade(TradeAction::Request { player });
    }

    pub fn trade_decision(&mut self, requester: String, accept: bool) {
        self.trade(TradeAction::Decision { requester, accept });
    }

    pub fn trade_offer_item(&mut self, bag_slot: u32) {
        self.trade(TradeAction::OfferItem { bag_slot });
    }

    pub fn trade_remove_item(&mut self, offer_slot: u32) {
        self.trade(TradeAction::RemoveItem { offer_slot });
    }

    pub fn trade_gold(&mut self, gold: u32) {
        self.trade(TradeAction::Gold {
            gold: u64::from(gold),
        });
    }

    pub fn trade_lock(&mut self) {
        self.trade(TradeAction::Lock);
    }

    pub fn trade_unlock(&mut self) {
        self.trade(TradeAction::Unlock);
    }

    pub fn trade_confirm(&mut self) {
        self.trade(TradeAction::Confirm);
    }

    pub fn trade_cancel(&mut self) {
        self.trade(TradeAction::Cancel);
    }
}
