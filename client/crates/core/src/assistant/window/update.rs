use super::{model::CLIENT_SIZE, WindowEvent};
use crate::{ServerAction, UiModel, WindowId};

pub(crate) fn reduce(model: &mut UiModel, event: WindowEvent) -> Vec<ServerAction> {
    match event {
        WindowEvent::CancelPending => model.assistant.window.pending_apply = None,
        WindowEvent::MoveTo { x, y } if model.is_open(WindowId::Assistant) => {
            // Keep title and client visible on the 800x600 source plane. Under
            // 界面缩放 the window is drawn about its own centre at `m` times
            // its size (design doc decision 37), so the range widens or
            // narrows by the space that frees; at 100% it is the source range.
            let m = model.settings.ui_scale.factor();
            let (width, height) = (CLIENT_SIZE[0] as f32, (CLIENT_SIZE[1] + 18) as f32);
            let range = |low: f32, high: f32, size: f32| {
                let slack = size * (1.0 - m) * 0.5;
                ((low - slack).ceil() as i32, (high - size + slack).floor() as i32)
            };
            let (x_low, x_high) = range(3.0, 797.0, width);
            let (y_low, y_high) = range(22.0, 597.0 + 18.0, height);
            model.assistant.window.position = [x.clamp(x_low, x_high), y.clamp(y_low, y_high)];
        }
        WindowEvent::Command(command) if model.is_open(WindowId::Assistant) => {
            if command == super::WindowCommand::Reload {
                model.assistant.window.show_life_draft = None;
            }
            return vec![ServerAction::AssistantWindow(command)];
        }
        WindowEvent::SessionLifeDisplay(show_life) => {
            model.assistant.config.show_life = show_life;
            model.assistant.window.show_life_draft = None;
        }
        WindowEvent::ImportedFile { show_life } => {
            model.assistant.window.show_life_draft = Some(show_life);
        }
        WindowEvent::Applying(id) if model.is_open(WindowId::Assistant) => {
            model.assistant.window.pending_apply = Some(id);
            if let Some(show_life) = model.assistant.window.show_life_draft.take() {
                model.assistant.config.show_life = show_life;
            }
        }
        WindowEvent::Applied {
            request_id,
            success,
        } if model.assistant.window.pending_apply == Some(request_id) => {
            model.assistant.window.pending_apply = None;
            if success {
                model.win_mut(WindowId::Assistant).set_open(false);
                model.z_order.retain(|id| *id != WindowId::Assistant);
            }
        }
        _ => {}
    }
    Vec::new()
}
