use bevy_egui::egui;
use xlqy_testkit::{UiImageMode, UiNodeKind, UiPaintTrace};

use crate::ui;

use super::{assets, tooltip, HudFrame};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HudAction {
    Window(ui::WindowId),
    CashShop,
    Mount,
    Popup(ui::HudPopup),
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

/// Source button rectangles relative to the bottom panel, in source order.
/// The structured HUD contract reads these instead of keeping a copy.
pub(crate) fn source_rects() -> impl Iterator<Item = (&'static str, (f32, f32, f32, f32))> {
    BUTTONS.iter().map(|spec| (spec.id, spec.rect))
}

const BUTTONS: [Spec; 18] = [
    spec(
        "status",
        "button-status",
        (570.0, 1.0, 25.0, 26.0),
        HudAction::Window(ui::WindowId::Character),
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
    spec(
        "skill",
        "button-skill",
        (570.0, 28.0, 25.0, 26.0),
        HudAction::Window(ui::WindowId::Skill),
    ),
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

pub fn draw(ui: &mut egui::Ui, frame: &mut HudFrame<'_>, mounted: bool) {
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
        let uri = assets::frame_uri(
            spec.asset,
            usize::from(
                response.is_pointer_button_down_on()
                    || (spec.action == HudAction::Mount && mounted),
            ),
        );
        let state = assets::paint(ui, uri.clone(), rect);
        if response.clicked() {
            match spec.action {
                HudAction::Window(window) => frame.events.push(ui::UiEvent::ToggleWindow(window)),
                HudAction::CashShop => frame.events.push(ui::UiEvent::OpenCashShopMenu),
                HudAction::Mount => frame.events.push(ui::UiEvent::Mount),
                HudAction::Popup(popup) => {
                    frame.events.push(ui::UiEvent::ToggleHudPopup(popup));
                }
            }
        }
        frame.record(
            id,
            "hud",
            UiNodeKind::Button,
            source,
            vec![UiPaintTrace::Image {
                asset_id: spec.asset.into(),
                mode: UiImageMode::Exact,
            }],
            Some("typed_ui_event"),
        );
        frame.observe_image(&format!("hud.action.{}", spec.id), uri, state);
        frame.observe_interaction(
            &format!("hud.action.{}", spec.id),
            response.hovered(),
            response.is_pointer_button_down_on(),
        );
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
        "status" => xlqy_core::tr!("状态[A]"),
        "inventory" => xlqy_core::tr!("装备[E]"),
        "task" => xlqy_core::tr!("任务[T]"),
        "guild" => xlqy_core::tr!("帮派[P]"),
        "battle" => xlqy_core::tr!("PK模式"),
        "mount" => xlqy_core::tr!("坐骑[Q]"),
        "action" => xlqy_core::tr!("动作[Z]"),
        "skill" => xlqy_core::tr!("技能[S]"),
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
            (
                "status",
                HudAction::Window(ui::WindowId::Character),
                "状态[A]",
            ),
            (
                "inventory",
                HudAction::Window(ui::WindowId::Inventory),
                "装备[E]",
            ),
            ("task", HudAction::Window(ui::WindowId::Task), "任务[T]"),
            ("guild", HudAction::Window(ui::WindowId::Guild), "帮派[P]"),
            ("battle", HudAction::Popup(ui::HudPopup::Battle), "PK模式"),
            ("mount", HudAction::Mount, "坐骑[Q]"),
            ("action", HudAction::Popup(ui::HudPopup::Action), "动作[Z]"),
            ("skill", HudAction::Window(ui::WindowId::Skill), "技能[S]"),
            (
                "crafting",
                HudAction::Window(ui::WindowId::LifeSkill),
                "生活[L]",
            ),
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
            assert_eq!(source_hint(id), hint, "wrong original hint for {id}");
        }
    }
}
