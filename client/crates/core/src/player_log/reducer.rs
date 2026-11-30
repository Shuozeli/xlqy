use super::PlayerLogEvent;
use crate::{ServerAction, UiModel, WindowId};

pub(crate) fn opened(model: &mut UiModel, out: &mut Vec<ServerAction>) {
    if model.is_open(WindowId::PlayerLog) {
        out.extend(model.player_log.open().map(ServerAction::RequestPlayerLog));
    }
}

pub(crate) fn reduce_event(model: &mut UiModel, event: PlayerLogEvent) -> Vec<ServerAction> {
    let open = model.is_open(WindowId::PlayerLog);
    let request = match event {
        PlayerLogEvent::SelectFilter(filter) if open => model.player_log.select_filter(filter),
        PlayerLogEvent::Scroll(line) if open => model.player_log.scroll_to(line),
        PlayerLogEvent::Page(page) => {
            model.player_log.apply_page(page);
            None
        }
        PlayerLogEvent::Append(entries) => {
            model.player_log.apply_append(entries);
            None
        }
        PlayerLogEvent::Reset => {
            model.player_log = Default::default();
            model.win_mut(WindowId::PlayerLog).set_open(false);
            model.z_order.retain(|id| *id != WindowId::PlayerLog);
            None
        }
        PlayerLogEvent::SelectFilter(_) | PlayerLogEvent::Scroll(_) => None,
    };
    request
        .map(ServerAction::RequestPlayerLog)
        .into_iter()
        .collect()
}
