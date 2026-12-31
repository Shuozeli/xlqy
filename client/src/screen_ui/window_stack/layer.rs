//! One egui Area layer per window, so the window stack can raise an owner.

use bevy_egui::egui;

/// The egui layer of a window's screen Area.
pub(in crate::screen_ui) fn window_layer_id(window: crate::ui::WindowId) -> egui::LayerId {
    let area = match window {
        crate::ui::WindowId::Character => "xlqy.screen.character".to_owned(),
        crate::ui::WindowId::Inventory => "xlqy.screen.inventory".to_owned(),
        crate::ui::WindowId::Skill => format!("xlqy.screen.skills.{window:?}"),
        crate::ui::WindowId::LifeSkill => "xlqy.screen.life-skill".to_owned(),
        crate::ui::WindowId::Task | crate::ui::WindowId::TaskQuery => {
            format!("xlqy.screen.tasks.{window:?}")
        }
        crate::ui::WindowId::Trade => "xlqy.screen.trade".to_owned(),
        crate::ui::WindowId::Nearby
        | crate::ui::WindowId::UserData
        | crate::ui::WindowId::Team
        | crate::ui::WindowId::Friend => format!("xlqy.screen.social.{window:?}"),
        crate::ui::WindowId::Guild => "xlqy.screen.guild.window".to_owned(),
        crate::ui::WindowId::Assistant => "xlqy.screen.assistant".to_owned(),
        crate::ui::WindowId::TopTen => "xlqy.screen.ranking".to_owned(),
        crate::ui::WindowId::System => "xlqy.screen.system".to_owned(),
        crate::ui::WindowId::Storage => "xlqy.screen.storage".to_owned(),
        crate::ui::WindowId::NpcSearch => "xlqy.screen.npc-search".to_owned(),
        crate::ui::WindowId::Shop => "xlqy.screen.shop".to_owned(),
        crate::ui::WindowId::VendingSeller | crate::ui::WindowId::VendingBuyer => {
            format!("xlqy.screen.vending.{window:?}")
        }
        crate::ui::WindowId::VendingMessages => "xlqy.screen.vending.messages".to_owned(),
        crate::ui::WindowId::PlayerLog => "xlqy.screen.player-log".to_owned(),
        crate::ui::WindowId::ActivityHub => "xlqy.screen.activity-hub".to_owned(),
        crate::ui::WindowId::Mailbox => "xlqy.screen.mailbox".to_owned(),
        crate::ui::WindowId::DailyPanel => "xlqy.screen.daily-panel".to_owned(),
        crate::ui::WindowId::Feedback => "xlqy.screen.feedback".to_owned(),
        crate::ui::WindowId::Chat => "xlqy.screen.chat-popup".to_owned(),
    };
    egui::LayerId::new(egui::Order::Foreground, egui::Id::new(area))
}
