//! 收购: today's six materials, bought from every player alike.

use bevy_egui::egui::{self, Align2};
use xlqy_core::daily_panel::{DailyEvent, DailyPanelView, PurchaseRow, TaskCommand};
use xlqy_testkit::UiNodeKind;

use super::tasks::{button, notice, strip, waiting, Button};
use super::{chip, PARENT, TOP, W, X};
use crate::screen_ui::activity_hub::{fx, theme};
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, Capsule, SourceRect};

const ROWS_TOP: f32 = TOP + 38.0;
const ROW_H: f32 = 42.0;

pub(super) fn draw(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, view: &DailyPanelView) {
    let Some(tasks) = view.tasks.as_ref() else {
        waiting(ui, frame);
        return;
    };
    let head = xlqy_core::tr!("今天还能交{}份", tasks.purchases_left);
    strip(ui, frame, &head, xlqy_core::tr!("每天0点换6种，所有人一样；自己挖的、买的都收"));
    for (row, purchase) in tasks.purchases.iter().enumerate() {
        let enabled = tasks.purchases_left > 0 && !tasks.pending;
        let y = ROWS_TOP + row as f32 * (ROW_H + 4.0);
        purchase_row(ui, frame, purchase, enabled, (X, y, W, ROW_H));
    }
    notice(ui, frame, tasks);
}

fn purchase_row(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, row: &PurchaseRow, enabled: bool, src: SourceRect) {
    let (x, y, w, _) = src;
    let id = format!("daily-panel.purchase.{}", row.index);
    let rect = frame.rect(src.0, src.1, src.2, src.3);
    fx::paint_ios_card(ui.painter(), rect, 9.0 * frame.plane.scale, false);
    chip(ui, frame, (x + 8.0, y + 6.0, 36.0, 14.0), &row.tag, (theme::IOS_TEAL_SOFT, theme::IOS_TEAL));
    let title = xlqy_core::tr!("{} ×{}（{}级）", row.material, row.count, row.rank);
    glass::text(ui, frame, (x + 50.0, y + 4.0, 150.0, 17.0), (&title, 11.0, theme::LABEL), Align2::LEFT_CENTER);
    let enough = row.have >= row.count;
    let have = xlqy_core::tr!("背包 {}", row.have);
    let have_ink = if enough { theme::IOS_GREEN } else { theme::LABEL_2 };
    glass::text(ui, frame, (x + 10.0, y + 23.0, 60.0, 14.0), (&have, 9.5, have_ink), Align2::LEFT_CENTER);
    let place_src = (x + 72.0, y + 23.0, 130.0, 14.0);
    glass::text(ui, frame, place_src, (&row.place, 9.0, theme::LABEL_2), Align2::LEFT_CENTER);
    let hover = frame.rect(place_src.0, place_src.1, place_src.2, place_src.3);
    let _ = frame.interact(ui, &format!("{id}.place"), hover).on_hover_text(&row.place);
    let paint = vec![
        glass::text_trace(&title, "daily-panel.purchase.title", 11.0, theme::LABEL),
        glass::text_trace(&have, "daily-panel.purchase.have", 9.5, have_ink),
        glass::text_trace(&row.place, "daily-panel.purchase.place", 9.0, theme::LABEL_2),
    ];
    frame.record(&id, PARENT, UiNodeKind::Container, src, paint, None);
    // One button per reward: the reward is its label.
    let rewards = [(false, &row.reward), (true, &row.pet_reward)];
    let offered = rewards.into_iter().filter(|(_, reward)| !reward.is_empty());
    let pet = !row.pet_reward.is_empty();
    for (pet_choice, reward) in offered {
        let (from, width) = match (pet, pet_choice) {
            (false, _) => (206.0, w - 214.0),
            (true, false) => (206.0, 210.0),
            (true, true) => (420.0, w - 428.0),
        };
        let sell = Button {
            parent: &id,
            id: if pet_choice { "sell-pet" } else { "sell" },
            label: reward,
            style: if pet_choice { Capsule::Neutral } else { Capsule::Primary },
            enabled: enabled && enough,
            event: DailyEvent::Task(TaskCommand::Sell { index: row.index, pet: pet_choice }),
        };
        button(ui, frame, (x + from, y + 10.0, width, 22.0), sell);
    }
}
