//! Structured original-client HUD contract. This proves source geometry,
//! semantic ownership, typed interactions, and dynamic quick-bar identity
//! without comparing screenshot pixels.

use xlqy_testkit::{
    ContractProvenance, LogicalRect, UiContract, UiImageMode, UiNodeContract, UiNodeKind,
    UiObservationPolicy, UiPaintTrace,
};

use crate::screen_ui::hud::{action_buttons, model::BottomHudProjection, BOTTOM_Y};

fn rect(x: f32, y: f32, width: f32, height: f32) -> LogicalRect {
    LogicalRect::from_f32(x, y, width, height)
}

fn bottom_rect(x: f32, y: f32, width: f32, height: f32) -> LogicalRect {
    rect(x, BOTTOM_Y + y, width, height)
}

fn layout(
    id: impl Into<String>,
    parent: impl Into<String>,
    kind: UiNodeKind,
    value: LogicalRect,
) -> UiNodeContract {
    UiNodeContract::layout(id, ContractProvenance::OriginalClient, parent, kind, value)
}

fn image(
    id: impl Into<String>,
    parent: impl Into<String>,
    value: LogicalRect,
    asset_id: impl Into<String>,
) -> UiNodeContract {
    let mut node = layout(id, parent, UiNodeKind::Image, value);
    node.paint = Some(vec![UiPaintTrace::Image {
        asset_id: asset_id.into(),
        mode: UiImageMode::Exact,
    }]);
    node
}

fn interactive(
    id: impl Into<String>,
    parent: impl Into<String>,
    kind: UiNodeKind,
    value: LogicalRect,
    interaction: &str,
) -> UiNodeContract {
    let mut node = layout(id, parent, kind, value);
    node.interaction = Some(interaction.into());
    node
}

pub fn reference_contract_for(world: &crate::ui::WorldSnapshot) -> UiContract {
    let view = BottomHudProjection::from_world(world);
    let mut root = layout(
        "hud",
        "ui.screen-tree",
        UiNodeKind::Container,
        bottom_rect(0.0, 0.0, 800.0, 65.0),
    );
    root.paint = Some(vec![UiPaintTrace::Image {
        asset_id: "main-panel".into(),
        mode: UiImageMode::Exact,
    }]);
    let mut nodes = vec![
        root,
        layout(
            "hud.top",
            "ui.screen-tree",
            UiNodeKind::Panel,
            rect(0.0, 0.0, 800.0, 18.0),
        ),
        layout(
            "hud.quick-items",
            "hud",
            UiNodeKind::Container,
            bottom_rect(2.0, 3.0, 185.0, 37.0),
        ),
        layout(
            "hud.quick-skills",
            "hud",
            UiNodeKind::Container,
            bottom_rect(197.0, 3.0, 370.0, 37.0),
        ),
        image(
            "hud.current-skill",
            "hud",
            bottom_rect(197.0, 3.0, 37.0, 37.0),
            "current-skill",
        ),
        layout(
            "hud.experience",
            "hud",
            UiNodeKind::Container,
            bottom_rect(2.0, 56.0, 750.0, 3.0),
        ),
        image(
            "hud.experience.fill",
            "hud.experience",
            bottom_rect(
                2.0,
                56.0,
                750.0 * view.experience_fraction.clamp(0.0, 1.0),
                3.0,
            ),
            "exp-bar",
        ),
        layout(
            "hud.experience.label",
            "hud",
            UiNodeKind::Text,
            // KmUiLabel atCenter in the 55px box at (749, 49): the pen sits
            // at `749 + (55 - strlen * 6) / 2` (C integer division).
            {
                let width = view.experience_label.len() as i32 * 6;
                bottom_rect(749.0 + ((55 - width) / 2) as f32, 49.0, width as f32, 12.0)
            },
        ),
        layout(
            "hud.chat",
            "hud",
            UiNodeKind::Container,
            bottom_rect(0.0, 0.0, 568.0, 58.0),
        ),
        layout(
            "hud.chat.target",
            "hud.chat",
            UiNodeKind::Container,
            bottom_rect(116.0, 43.0, 60.0, 15.0),
        ),
    ];
    let mut input = interactive(
        "hud.chat.input",
        "hud.chat",
        UiNodeKind::Container,
        bottom_rect(183.0, 43.0, 320.0, 15.0),
        "text_input",
    );
    input.provenance = ContractProvenance::OriginalClient;
    nodes.push(input);

    for (index, item) in view.quick_items.iter().enumerate() {
        let x = 2.0 + index as f32 * 37.0;
        let id = format!("hud.quick-item.{index}");
        let mut slot = interactive(
            id.clone(),
            "hud.quick-items",
            UiNodeKind::Slot,
            bottom_rect(x, 3.0, 37.0, 37.0),
            "typed_ui_event",
        );
        slot.paint = Some(vec![UiPaintTrace::ItemSlot {
            container: "quick-item".into(),
            index: index as u32,
            item_id: item.as_ref().map(|item| item.name.clone()),
            icon_id: item
                .as_ref()
                .filter(|item| !item.icon.is_empty())
                .map(|item| item.icon.clone()),
            quantity: item.as_ref().map_or(0, |item| item.quantity),
            enchant: 0,
        }]);
        nodes.push(slot);
        nodes.push(layout(
            format!("{id}.hotkey"),
            id.clone(),
            UiNodeKind::Text,
            // Status.cpp:393 pens "1".."5" at (3 + i*37, Y + 2).
            bottom_rect(x + 1.0, 2.0, 6.0, 12.0),
        ));
        if let Some(item) = item.as_ref().filter(|item| !item.icon.is_empty()) {
            nodes.push(image(
                format!("{id}.icon"),
                id,
                // KmItem::DrawItem: 36x36 grid image at the slot origin.
                bottom_rect(x, 3.0, 36.0, 36.0),
                item.icon.clone(),
            ));
        }
    }
    for (index, skill) in view.quick_skills.iter().enumerate() {
        let x = 197.0 + index as f32 * 37.0;
        let id = format!("hud.quick-skill.{index}");
        let mut slot = interactive(
            id.clone(),
            "hud.quick-skills",
            UiNodeKind::Slot,
            bottom_rect(x, 3.0, 37.0, 37.0),
            "typed_ui_event",
        );
        if let Some(skill) = skill {
            slot.paint = Some(vec![UiPaintTrace::Image {
                asset_id: skill.skill_id.clone(),
                mode: UiImageMode::Exact,
            }]);
            nodes.push(image(
                format!("{id}.icon"),
                id.clone(),
                // KmSkill::DrawQuick: 30x30 icon at slot + (3, 3).
                bottom_rect(x + 3.0, 6.0, 30.0, 30.0),
                skill.skill_id.clone(),
            ));
        }
        nodes.push(slot);
        nodes.push(layout(
            format!("{id}.hotkey"),
            id,
            UiNodeKind::Text,
            // Status.cpp:408 pens "F1".."F10" at (198 + i*37, Y + 2).
            bottom_rect(x + 1.0, 2.0, if index == 9 { 18.0 } else { 12.0 }, 12.0),
        ));
    }

    for (id, x, asset) in [
        ("world", 18.0, "chat-control"),
        ("map", 33.0, "chat-control"),
        ("near", 48.0, "chat-control"),
        ("team", 63.0, "chat-control"),
        ("guild", 78.0, "chat-control"),
        ("private", 93.0, "chat-control"),
    ] {
        let mut control = interactive(
            format!("hud.chat.channel.{id}"),
            "hud.chat",
            UiNodeKind::Button,
            bottom_rect(x, 42.0, 12.0, 14.0),
            "typed_ui_event",
        );
        control.paint = Some(vec![UiPaintTrace::Image {
            asset_id: asset.into(),
            mode: UiImageMode::Exact,
        }]);
        nodes.push(control);
    }
    for (id, asset, x, y, width, height) in [
        ("channel-menu", "chat-channel-icon", 3.0, 42.0, 12.0, 13.0),
        ("enter", "chat-enter", 508.0, 41.0, 14.0, 15.0),
        ("color", "chat-control", 524.0, 42.0, 12.0, 14.0),
        ("clear", "chat-control", 539.0, 42.0, 12.0, 14.0),
    ] {
        let mut control = interactive(
            format!("hud.chat.{id}"),
            "hud.chat",
            UiNodeKind::Button,
            bottom_rect(x, y, width, height),
            "typed_ui_event",
        );
        control.paint = Some(vec![UiPaintTrace::Image {
            asset_id: asset.into(),
            mode: UiImageMode::Exact,
        }]);
        nodes.push(control);
    }

    for (id, (x, y, width, height)) in action_buttons::source_rects() {
        nodes.push(interactive(
            format!("hud.action.{id}"),
            "hud",
            UiNodeKind::Button,
            bottom_rect(x, y, width, height),
            "typed_ui_event",
        ));
    }
    nodes.push(interactive(
        "hud.assistant-toggle",
        "hud",
        UiNodeKind::Button,
        bottom_rect(752.0, 0.0, 48.0, 11.0),
        "typed_ui_event",
    ));

    UiContract {
        id: "hud/original-layout".into(),
        logical_size: [800, 600],
        scope_prefixes: vec!["hud".into()],
        // Dynamic status effects and minimap markers are intentionally outside
        // this bottom-HUD rollout and remain visible in diagnostics.
        reject_unexpected_nodes: false,
        observation_policy: UiObservationPolicy {
            reject_unobserved_layout: false,
            reject_unobserved_paint: false,
            reject_unobserved_interaction: true,
            reject_invalid_ownership: true,
        },
        nodes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contract_has_all_source_quick_slots_and_controls() {
        let contract = reference_contract_for(&crate::ui::WorldSnapshot::default());
        assert_eq!(
            contract
                .nodes
                .iter()
                .filter(|node| node.id.starts_with("hud.quick-item.")
                    && node.kind == Some(UiNodeKind::Slot))
                .count(),
            5
        );
        assert_eq!(
            contract
                .nodes
                .iter()
                .filter(|node| node.id.starts_with("hud.quick-skill.")
                    && node.kind == Some(UiNodeKind::Slot))
                .count(),
            10
        );
        assert!(contract
            .nodes
            .iter()
            .any(|node| node.id == "hud.assistant-toggle"));
        assert!(contract
            .nodes
            .iter()
            .any(|node| node.id == "hud.experience"));
    }
}
