//! The phone's 工坊 sheet is the shared 生活技能 window: it is open in the
//! model while the sheet shows, so 镶嵌 and 自动强化 live and end as on the
//! desktop. Leaving the sheet also empties the box, because the phone shows
//! the box nowhere else and worn gear left there would look lost.

use xlqy_core::auto_enhance::AutoEnhanceUiEvent;
use xlqy_core::craft_box::{craft_running, CraftBoxUiEvent};

use crate::ui::{Modal, ModalOwner, UiEvent, UiModel, WindowId, WorldSnapshot};

/// 欧冶子's window gives its own item back when it closes; wait for that.
const WORKSHOP_CLOSE_MS: u64 = 800;
/// Time for the server to answer the moves before they are sent again.
const MOVE_REPLY_MS: u64 = 1_500;
const TRIES: u8 = 2;

#[derive(Clone, Copy, Debug)]
struct Leaving {
    next_try_ms: u64,
    tries: u8,
}

#[derive(Default)]
pub(crate) struct CraftSheet {
    shown: bool,
    leaving: Option<Leaving>,
}

impl CraftSheet {
    /// The window events of this frame, given whether the sheet shows.
    pub(crate) fn step(
        &mut self,
        model: &UiModel,
        world: &WorldSnapshot,
        shown: bool,
        now_ms: u64,
    ) -> Vec<UiEvent> {
        let was_shown = std::mem::replace(&mut self.shown, shown);
        let window_open = model.is_open(WindowId::LifeSkill);
        if shown {
            self.leaving = None;
            return if window_open {
                Vec::new()
            } else {
                vec![UiEvent::OpenWindow(WindowId::LifeSkill)]
            };
        }
        let mut events = Vec::new();
        if was_shown {
            let wait = if world.equipment_upgrade.open {
                WORKSHOP_CLOSE_MS
            } else {
                0
            };
            self.leaving = Some(Leaving {
                next_try_ms: now_ms + wait,
                tries: 0,
            });
            if world.auto_enhance.run.is_some() {
                events.push(UiEvent::AutoEnhance(AutoEnhanceUiEvent::Stop));
            }
        }
        let Some(leaving) = self.leaving.as_mut() else {
            return events;
        };
        // A running piece still takes its materials from the box.
        if craft_running(world) || now_ms < leaving.next_try_ms {
            return events;
        }
        let told_full = leaving.tries > 0
            && matches!(
                &model.modal,
                Some(Modal::Notice {
                    owner: ModalOwner::Craft,
                    ..
                })
            );
        if world.craft.is_empty() || leaving.tries >= TRIES || told_full {
            self.leaving = None;
            events.push(UiEvent::CloseWindow(WindowId::LifeSkill));
        } else {
            leaving.tries += 1;
            leaving.next_try_ms = now_ms + MOVE_REPLY_MS;
            events.push(UiEvent::CraftBox(CraftBoxUiEvent::ReturnAll));
        }
        events
    }

    /// Outside the game there is no box to empty.
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }
}
