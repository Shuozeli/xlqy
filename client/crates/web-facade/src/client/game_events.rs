use super::{GameEvent, WebClient};

impl WebClient {
    pub(super) fn game_event(&mut self, event: GameEvent) {
        if self.world().is_none() || !self.socket_open {
            return;
        }
        // Source `CancelLogout`: moving (a ground click) or using an item
        // stops a pending PK-mode exit countdown.
        if matches!(
            event,
            GameEvent::TravelToMapNpc { .. }
                | GameEvent::TalkToNearby { .. }
                | GameEvent::LandTravel(_)
                | GameEvent::TravelToPortal { .. }
                | GameEvent::TravelToBrowseNpc { .. }
                | GameEvent::Item(_)
        ) {
            self.cancel_logout();
        }
        match event {
            GameEvent::TravelToMapNpc { index, talk } => self.travel_to_map_npc(index, talk),
            GameEvent::TalkToNearby { index } => self.travel_to_nearby(index),
            GameEvent::TravelToPortal { index } => self.travel_to_portal(index),
            GameEvent::RefreshGuide => self.request_guide(),
            GameEvent::LandTravel(name) => self.travel_by_scroll(name),
            GameEvent::StopTravel => self.stop_travel(),
            GameEvent::BrowseMap { name } => self.browse_map(name),
            GameEvent::TravelToBrowseNpc { index, talk } => self.travel_to_browse_npc(index, talk),
            GameEvent::Item(action) => self.item_action(action),
            GameEvent::Dialogue(action) => self.dialogue_action(action),
            GameEvent::AssistantStart => self.assistant_toggle(true),
            GameEvent::AssistantStop => self.assistant_toggle(false),
            GameEvent::AssistantConfig(action) => self.assistant_config(action),
            GameEvent::Chat { channel, text, to } => self.send_chat(channel, text, to),
            GameEvent::Social(action) => self.social_action(action),
            GameEvent::Log(action) => self.log_action(action),
            GameEvent::Welfare(intent) => self.welfare_action(intent),
            GameEvent::Mailbox(action) => self.mailbox_action(action),
            GameEvent::Afk(intent) => self.afk_action(intent),
            GameEvent::SetPkMode(mode) => self.set_pk_mode(mode),
            GameEvent::CancelLogout => self.cancel_logout(),
        }
    }

    fn send_chat(&mut self, channel: u8, text: String, to: String) {
        // The source chat edit box holds 78 GBK bytes (the server cuts at 79).
        let text = xlqy_core::truncate_source_bytes(text.trim(), CHAT_TEXT_BYTES).to_owned();
        if text.is_empty() {
            return;
        }
        if channel == xlqy_core::chat_channel::PRIVATE && to.trim().is_empty() {
            self.game.notice(xlqy_core::tr!("没有私聊对象"));
            self.revision = self.revision.wrapping_add(1);
            return;
        }
        self.send_command(&xlqy_app::ClientCommand::Chat {
            channel,
            text,
            to: to.trim().to_owned(),
            show: String::new(),
        });
    }
}

/// Source `KmChat` input limit, in GBK bytes.
pub(crate) const CHAT_TEXT_BYTES: usize = 78;
