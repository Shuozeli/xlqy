use bevy_egui::egui;
use xlqy_testkit::{UiImageMode, UiNodeKind, UiPaintTrace};

use crate::ui;

use super::{assets, chat_button, tooltip, HudFrame};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HudAction {
    Window(ui::WindowId),
    CashShop,
    Mount,
    Popup(ui::HudPopup),
    /// One button for 角色 and 技能, which open side by side.
    CharacterAndSkill,
}

#[derive(Clone, Copy)]
struct Spec {
    id: &'static str,
    asset: &'static str,
    rect: (f32, f32, f32, f32),
    action: HudAction,
}

const fn spec(
    id: &'static str,
    asset: &'static str,
    rect: (f32, f32, f32, f32),
    action: HudAction,
) -> Spec {
    Spec {
        id,
        asset,
        rect,
        action,
    }
}

/// Button rectangles relative to the bottom panel, in source order. The first
/// was 状态 in the original; its window shares the 技能 button now.
/// The structured HUD contract reads these instead of keeping a copy.
pub(crate) fn source_rects() -> impl Iterator<Item = (&'static str, (f32, f32, f32, f32))> {
    BUTTONS.iter().map(|spec| (spec.id, spec.rect))
}

const BUTTONS: [Spec; 18] = [
    spec(
        "chat",
        chat_button::DRAWN,
        (570.0, 1.0, 25.0, 26.0),
        HudAction::Window(ui::WindowId::Chat),
    ),
    spec(
        "inventory",
        "button-inventory",
        (596.0, 1.0, 25.0, 26.0),
        HudAction::Window(ui::WindowId::Inventory),
    ),
    spec(
        "task",
        "button-task",
        (622.0, 1.0, 25.0, 26.0),
        HudAction::Window(ui::WindowId::Task),
    ),
    spec(
        "guild",
        "button-guild",
        (648.0, 1.0, 25.0, 26.0),
        HudAction::Window(ui::WindowId::Guild),
    ),
    spec(
        "battle",
        "button-battle",
        (674.0, 1.0, 25.0, 26.0),
        HudAction::Popup(ui::HudPopup::Battle),
    ),
    spec(
        "mount",
        "button-mount",
        (700.0, 1.0, 25.0, 26.0),
        HudAction::Mount,
    ),
    spec(
        "action",
        "button-action",
        (726.0, 1.0, 25.0, 26.0),
        HudAction::Popup(ui::HudPopup::Action),
    ),
    spec("skill", "button-skill", (570.0, 28.0, 25.0, 26.0), HudAction::CharacterAndSkill),
    spec(
        "crafting",
        "button-crafting",
        (596.0, 28.0, 25.0, 26.0),
        HudAction::Window(ui::WindowId::LifeSkill),
    ),
    spec(
        "team",
        "button-team",
        (622.0, 28.0, 25.0, 26.0),
        HudAction::Window(ui::WindowId::Team),
    ),
    spec(
        "friend",
        "button-friend",
        (648.0, 28.0, 25.0, 26.0),
        HudAction::Window(ui::WindowId::Friend),
    ),
    spec(
        "trade",
        "button-trade",
        (674.0, 28.0, 25.0, 26.0),
        HudAction::Window(ui::WindowId::Trade),
    ),
    spec(
        "interact",
        "button-interact",
        (700.0, 28.0, 25.0, 26.0),
        HudAction::Window(ui::WindowId::Nearby),
    ),
    spec(
        "shop",
        "button-shop",
        (726.0, 28.0, 25.0, 26.0),
        HudAction::CashShop,
    ),
    spec(
        "pet",
        "button-pet",
        (754.0, 13.0, 20.0, 16.0),
        HudAction::Window(ui::WindowId::NpcSearch),
    ),
    spec(
        "help",
        "button-help",
        (754.0, 30.0, 20.0, 16.0),
        HudAction::Popup(ui::HudPopup::Help),
    ),
    spec(
        "system",
        "button-system",
        (778.0, 13.0, 20.0, 16.0),
        HudAction::Window(ui::WindowId::System),
    ),
    spec(
        "exit",
        "button-exit",
        (778.0, 30.0, 20.0, 16.0),
        HudAction::Popup(ui::HudPopup::Exit),
    ),
];

pub fn draw(
    ui: &mut egui::Ui,
    frame: &mut HudFrame<'_>,
    mounted: bool,
    unread: usize,
    active_popup: Option<ui::HudPopup>,
) {
    for spec in BUTTONS {
        let source = (
            spec.rect.0,
            super::BOTTOM_Y + spec.rect.1,
            spec.rect.2,
            spec.rect.3,
        );
        let rect = frame.rect(source.0, source.1, source.2, source.3);
        let id = format!("hud.action.{}", spec.id);
        let response = frame.interact(ui, &id, rect);
        let pressed = response.is_pointer_button_down_on();
        let image = (spec.asset != chat_button::DRAWN).then(|| {
            let frame = usize::from(pressed || (spec.action == HudAction::Mount && mounted));
            let uri = assets::frame_uri(spec.asset, frame);
            let state = assets::paint(ui, uri.clone(), rect);
            (uri, state)
        });
        if image.is_none() {
            chat_button::paint(ui.painter(), rect, frame.plane.scale, pressed, unread);
        }
        if response.clicked() {
            match spec.action {
                HudAction::Window(window) => frame.events.push(ui::UiEvent::ToggleWindow(window)),
                HudAction::CashShop => frame.events.push(ui::UiEvent::OpenCashShopMenu),
                HudAction::Mount => frame.events.push(ui::UiEvent::Mount),
                HudAction::Popup(popup) => {
                    frame.events.push(ui::UiEvent::ToggleHudPopup(popup));
                }
                HudAction::CharacterAndSkill => {
                    frame.events.push(ui::UiEvent::ToggleCharacterAndSkill);
                }
            }
        }
        frame.record(
            id,
            "hud",
            UiNodeKind::Button,
            source,
            match image {
                Some(_) => vec![UiPaintTrace::Image {
                    asset_id: spec.asset.into(),
                    mode: UiImageMode::Exact,
                }],
                None => chat_button::trace(unread),
            },
            Some("typed_ui_event"),
        );
        if let Some((uri, state)) = image {
            frame.observe_image(&format!("hud.action.{}", spec.id), uri, state);
        }
        frame.observe_interaction(
            &format!("hud.action.{}", spec.id),
            response.hovered(),
            response.is_pointer_button_down_on(),
        );
        let popup_open =
            matches!(spec.action, HudAction::Popup(popup) if active_popup == Some(popup));
        if !popup_open {
            tooltip::show(
                ui,
                frame,
                &format!("hud.action.{}", spec.id),
                "hud",
                // Status.cpp:271 keeps 坐骑[Q] while mounted; the button toggles.
                source_hint(spec.id),
                &response,
                true,
            );
        }
    }

    let source = (752.0, super::BOTTOM_Y, 48.0, 11.0);
    let rect = frame.rect(source.0, source.1, source.2, source.3);
    let response = frame.interact(ui, "hud.assistant-toggle", rect);
    let uri = assets::frame_uri(
        "assistant-close",
        usize::from(response.is_pointer_button_down_on()),
    );
    let state = assets::paint(ui, uri.clone(), rect);
    if response.clicked() {
        frame
            .events
            .push(ui::UiEvent::ToggleWindow(ui::WindowId::Assistant));
    }
    frame.record(
        "hud.assistant-toggle",
        "hud",
        UiNodeKind::Button,
        source,
        vec![UiPaintTrace::Image {
            asset_id: "assistant-close".into(),
            mode: UiImageMode::Exact,
        }],
        Some("typed_ui_event"),
    );
    frame.observe_image("hud.assistant-toggle", uri, state);
    frame.observe_interaction(
        "hud.assistant-toggle",
        response.hovered(),
        response.is_pointer_button_down_on(),
    );
    tooltip::show(
        ui,
        frame,
        "hud.assistant-toggle",
        "hud",
        xlqy_core::tr!("仙侣助手[K]"),
        &response,
        true,
    );
}

fn source_hint(id: &str) -> &'static str {
    match id {
        "chat" => xlqy_core::tr!("聊天[V]"),
        "inventory" => xlqy_core::tr!("装备[E]"),
        "task" => xlqy_core::tr!("任务[T]"),
        "guild" => xlqy_core::tr!("帮派[P]"),
        "battle" => xlqy_core::tr!("PK模式"),
        "mount" => xlqy_core::tr!("坐骑[Q]"),
        "action" => xlqy_core::tr!("动作[Z]"),
        "skill" => xlqy_core::tr!("角色[A] 技能[S]"),
        "crafting" => xlqy_core::tr!("生活[L]"),
        "team" => xlqy_core::tr!("组队[D]"),
        "friend" => xlqy_core::tr!("好友[F]"),
        "trade" => xlqy_core::tr!("交易[R]"),
        "interact" => xlqy_core::tr!("交互[W]"),
        "shop" => xlqy_core::tr!("藏珍阁[G]"),
        "pet" => xlqy_core::tr!("人物[N]"),
        "help" => xlqy_core::tr!("帮助[H]"),
        "system" => xlqy_core::tr!("设置[O]"),
        "exit" => xlqy_core::tr!("退出[ESC]"),
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_button_contract_is_complete_and_unique() {
        let ids = BUTTONS
            .iter()
            .map(|spec| spec.id)
            .collect::<std::collections::HashSet<_>>();
        assert_eq!(BUTTONS.len(), 18);
        assert_eq!(ids.len(), 18);
        assert_eq!(
            BUTTONS
                .iter()
                .filter(|spec| matches!(spec.action, HudAction::Popup(_)))
                .count(),
            4
        );

        let expected = [
            ("chat", HudAction::Window(ui::WindowId::Chat), "聊天[V]"),
            ("inventory", HudAction::Window(ui::WindowId::Inventory), "装备[E]"),
            ("task", HudAction::Window(ui::WindowId::Task), "任务[T]"),
            ("guild", HudAction::Window(ui::WindowId::Guild), "帮派[P]"),
            ("battle", HudAction::Popup(ui::HudPopup::Battle), "PK模式"),
            ("mount", HudAction::Mount, "坐骑[Q]"),
            ("action", HudAction::Popup(ui::HudPopup::Action), "动作[Z]"),
            ("skill", HudAction::CharacterAndSkill, "角色[A] 技能[S]"),
            ("crafting", HudAction::Window(ui::WindowId::LifeSkill), "生活[L]"),
            ("team", HudAction::Window(ui::WindowId::Team), "组队[D]"),
            ("friend", HudAction::Window(ui::WindowId::Friend), "好友[F]"),
            ("trade", HudAction::Window(ui::WindowId::Trade), "交易[R]"),
            (
                "interact",
                HudAction::Window(ui::WindowId::Nearby),
                "交互[W]",
            ),
            ("shop", HudAction::CashShop, "藏珍阁[G]"),
            ("pet", HudAction::Window(ui::WindowId::NpcSearch), "人物[N]"),
            ("help", HudAction::Popup(ui::HudPopup::Help), "帮助[H]"),
            ("system", HudAction::Window(ui::WindowId::System), "设置[O]"),
            ("exit", HudAction::Popup(ui::HudPopup::Exit), "退出[ESC]"),
        ];
        for (id, action, hint) in expected {
            let actual = BUTTONS.iter().find(|spec| spec.id == id).expect(id);
            assert_eq!(actual.action, action, "wrong typed action for {id}");
            assert_eq!(source_hint(id), hint, "wrong hint for {id}");
        }
    }

    #[test]
    fn character_and_skill_stand_side_by_side_at_every_scale() {
        use crate::screen_ui::{character, root::SourcePlane, skills};

        // Arrange: the smallest screen.
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        for scale in xlqy_core::system_settings::UiScale::ALL {
            let plane = SourcePlane::from_viewport(screen).with_ui_scale(scale.factor());

            // Act
            let [left, right] =
                [character::WINDOW, skills::WINDOW].map(|window| plane.place_window(window).rect(window.0, window.1, window.2, window.3));

            // Assert
            assert!(left.right() <= right.left(), "{scale:?}: {left:?} {right:?}");
        }
    }
}
