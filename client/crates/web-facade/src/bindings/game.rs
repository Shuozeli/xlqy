//! In-world gameplay methods of `WebFacade` (导航, 物品, 商店, 仓库, 对话,
//! 挂机, 聊天). Each forwards one typed event.

use wasm_bindgen::prelude::wasm_bindgen;

use super::{DialogueAction, GameEvent, ItemAction, WebFacade, WebUiEvent};
use xlqy_core::mailbox::MailboxAction;

use crate::game::{mail_id_from_js, AfkIntent, LogAction, WelfareIntent};

impl WebFacade {
    fn game(&mut self, event: GameEvent) {
        self.client.dispatch(WebUiEvent::Game(event));
    }

    fn item(&mut self, action: ItemAction) {
        self.game(GameEvent::Item(action));
    }

    fn dialogue(&mut self, action: DialogueAction) {
        self.game(GameEvent::Dialogue(action));
    }

    fn mailbox(&mut self, action: MailboxAction) {
        self.game(GameEvent::Mailbox(action));
    }

    /// A per-mail action; an id that is not a whole number in 1..=2^53
    /// sends nothing.
    fn mailbox_with_id(&mut self, id: f64, action: fn(u64) -> MailboxAction) {
        if let Some(id) = mail_id_from_js(id) {
            self.mailbox(action(id));
        }
    }
}

#[wasm_bindgen]
impl WebFacade {
    /// The page fetched the navigation file named by `view().play.map_asset`.
    pub fn on_map_digest(&mut self, bytes: &[u8]) {
        self.client.on_map_digest(bytes);
    }

    pub fn travel_to_map_npc(&mut self, index: u32, talk: bool) {
        self.game(GameEvent::TravelToMapNpc { index, talk });
    }

    pub fn talk_to_nearby(&mut self, index: u32) {
        self.game(GameEvent::TalkToNearby { index });
    }

    pub fn refresh_guide(&mut self) {
        self.game(GameEvent::RefreshGuide);
    }

    pub fn land_travel(&mut self, name: String) {
        self.game(GameEvent::LandTravel(name));
    }

    pub fn travel_to_portal(&mut self, index: u32) {
        self.game(GameEvent::TravelToPortal { index });
    }

    pub fn stop_travel(&mut self) {
        self.game(GameEvent::StopTravel);
    }

    /// 日志 shown: load the newest page once.
    pub fn log_open(&mut self) {
        self.game(GameEvent::Log(LogAction::Open));
    }

    /// 日志 scrolled to the end: load the next older page.
    pub fn log_more(&mut self) {
        self.game(GameEvent::Log(LogAction::LoadMore));
    }

    /// 日志 category chip by wire value (0 = 全部).
    pub fn log_filter(&mut self, category: u8) {
        self.game(GameEvent::Log(LogAction::Filter(category)));
    }

    /// 福利 shown: ask for the current status.
    pub fn welfare_open(&mut self) {
        self.game(GameEvent::Welfare(WelfareIntent::Open));
    }

    /// 领取 the 活跃度 chest of `tier` (0..4 = 20/40/60/80/100 点).
    pub fn welfare_claim_chest(&mut self, tier: u8) {
        self.game(GameEvent::Welfare(WelfareIntent::ClaimChest(tier)));
    }

    /// 今日签到.
    pub fn welfare_sign_in(&mut self) {
        self.game(GameEvent::Welfare(WelfareIntent::SignIn));
    }

    /// 领取 the 周活跃 chest of `tier` (0..2 = 300/500/700).
    pub fn welfare_claim_weekly(&mut self, tier: u8) {
        self.game(GameEvent::Welfare(WelfareIntent::ClaimWeekly(tier)));
    }

    /// 领取 赛季 `level` (1..50); 0 = 全部领取.
    pub fn welfare_claim_season(&mut self, level: u8) {
        self.game(GameEvent::Welfare(WelfareIntent::ClaimSeason(level)));
    }

    /// 领取 the 成就 with this id.
    pub fn welfare_claim_achievement(&mut self, id: String) {
        self.game(GameEvent::Welfare(WelfareIntent::ClaimAchievement(id)));
    }

    /// Header 活动 shortcut: open the 活动大使 menu at `page` (main, daily,
    /// welfare, weekly, tower, calendar) without walking to the NPC.
    pub fn welfare_open_ambassador(&mut self, page: String) {
        self.game(GameEvent::Welfare(WelfareIntent::OpenAmbassador(page)));
    }

    /// 邮箱 shown: ask for the current status (the server also pushes it on
    /// login and whenever a mail arrives).
    pub fn mailbox_open(&mut self) {
        self.mailbox(MailboxAction::Status);
    }

    /// Mark the mail `id` (`view().play.mailbox.mail_ids`) read.
    pub fn mailbox_read(&mut self, id: f64) {
        self.mailbox_with_id(id, MailboxAction::Read);
    }

    /// 领取 the attachments of the mail `id`.
    pub fn mailbox_claim(&mut self, id: f64) {
        self.mailbox_with_id(id, MailboxAction::Claim);
    }

    /// 一键领取: claim every mail that still has attachments.
    pub fn mailbox_claim_all(&mut self) {
        self.mailbox(MailboxAction::ClaimAll);
    }

    /// 删除已读: delete every read mail with nothing left to claim.
    pub fn mailbox_delete_read(&mut self) {
        self.mailbox(MailboxAction::DeleteRead);
    }

    /// 挂机 page shown: ask for the current 挂机 status.
    pub fn afk_open(&mut self) {
        self.game(GameEvent::Afk(AfkIntent::Open));
    }

    /// 离线挂机 on/off.
    pub fn afk_set_offline(&mut self, enabled: bool) {
        self.game(GameEvent::Afk(AfkIntent::Offline(enabled)));
    }

    /// 其他地图: load `name`'s NPC table; empty closes it.
    pub fn browse_map(&mut self, name: String) {
        self.game(GameEvent::BrowseMap { name });
    }

    /// 前往 an NPC of the browsed map (through portals when needed).
    pub fn travel_to_browse_npc(&mut self, index: u32, talk: bool) {
        self.game(GameEvent::TravelToBrowseNpc { index, talk });
    }

    pub fn use_item(&mut self, bag_slot: u32) {
        self.item(ItemAction::Use { bag_slot });
    }

    pub fn equip_item(&mut self, bag_slot: u32) {
        self.item(ItemAction::Equip { bag_slot });
    }

    pub fn unequip_item(&mut self, equip_slot: u32) {
        self.item(ItemAction::Unequip { equip_slot });
    }

    /// A decimal string keeps the full server stamp across the JS boundary.
    pub fn discard_item(&mut self, bag_slot: u32, guard: &str, menu: bool) {
        self.item(ItemAction::Discard {
            bag_slot,
            guard: guard.parse().unwrap_or(0),
            menu,
        });
    }

    pub fn deposit_item(&mut self, bag_slot: u32) {
        self.item(ItemAction::Deposit { bag_slot });
    }

    pub fn withdraw_item(&mut self, store_slot: u32) {
        self.item(ItemAction::Withdraw { store_slot });
    }

    pub fn buy_item(&mut self, index: u32, quantity: u32) {
        self.item(ItemAction::Buy { index, quantity });
    }

    pub fn sell_item(&mut self, bag_slot: u32, quantity: u32) {
        self.item(ItemAction::Sell { bag_slot, quantity });
    }

    pub fn close_panel(&mut self) {
        self.item(ItemAction::ClosePanel);
    }

    pub fn dialogue_say(&mut self, index: u32) {
        self.dialogue(DialogueAction::Say { index });
    }

    pub fn dialogue_input(&mut self, text: String) {
        self.dialogue(DialogueAction::Input(text));
    }

    pub fn dialogue_cancel(&mut self) {
        self.dialogue(DialogueAction::Cancel);
    }

    pub fn dialogue_close(&mut self) {
        self.dialogue(DialogueAction::Close);
    }

    pub fn assistant_start(&mut self) {
        self.game(GameEvent::AssistantStart);
    }

    pub fn assistant_stop(&mut self) {
        self.game(GameEvent::AssistantStop);
    }

    /// `channel`: 0 世界 1 区域 2 附近 3 队伍 4 帮派 5 私聊 (`to` = name).
    pub fn send_chat(&mut self, channel: u8, text: String, to: String) {
        self.game(GameEvent::Chat { channel, text, to });
    }

    /// PK 模式: 0 和平, 1 切磋, 2 仇杀.
    pub fn set_pk_mode(&mut self, mode: u8) {
        self.game(GameEvent::SetPkMode(mode));
    }

    /// 取消退出 (a pending PK-mode exit countdown).
    pub fn cancel_logout(&mut self) {
        self.game(GameEvent::CancelLogout);
    }
}
