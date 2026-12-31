use crate::screen_ui::guide_link;
use crate::screen_ui::{assets::ScreenAssets, frame::ScreenFrame, source_text};
use crate::ui::{
    ItemRef, SlotRef, TradeAct, TradeSide, TradeView, UiEvent, WindowId, WorldSnapshot,
};
use bevy_egui::egui;
use xlqy_testkit::{UiImageMode, UiNodeKind, UiPaintTrace};

const WINDOW: (f32, f32, f32, f32) = (0.0, 18.0, 309.0, 376.0);
const TEXT: egui::Color32 = egui::Color32::from_rgb(229, 221, 188);

pub fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    assets: &ScreenAssets,
    world: &WorldSnapshot,
    data: &TradeView,
) {
    frame.record(
        "window.Trade",
        "ui.screen-tree",
        UiNodeKind::Window,
        WINDOW,
        Vec::new(),
        Some("screen_input_capture"),
    );
    frame
        .interactive_rects
        .push(frame.rect(WINDOW.0, WINDOW.1, WINDOW.2, WINDOW.3));
    image(
        ui,
        frame,
        assets.image("trade-panel"),
        "trade.panel",
        "trade-panel",
        WINDOW,
    );
    button(
        ui,
        frame,
        assets.image("trade-close"),
        "window.Trade.close",
        (289.0, 28.0, 15.0, 15.0),
        UiEvent::CloseWindow(WindowId::Trade),
    );
    guide_link::beside_close(ui, frame, "window.Trade", xlqy_core::guide_links::GuideTopic::Trading, (289.0, 28.0, 15.0, 15.0));
    for (id, value, rect) in [
        (
            "trade.partner.name",
            if data.partner.is_empty() {
                xlqy_core::tr!("无")
            } else {
                &data.partner
            },
            (26.0, 58.0, 108.0, 13.0),
        ),
        (
            "trade.self.name",
            world.char.name.as_str(),
            (26.0, 225.0, 108.0, 13.0),
        ),
        (
            "trade.partner.lock",
            if data.theirs.locked {
                xlqy_core::tr!("已锁定")
            } else {
                xlqy_core::tr!("未锁定")
            },
            (26.0, 197.0, 60.0, 13.0),
        ),
        (
            "trade.self.lock",
            if data.mine.locked {
                xlqy_core::tr!("已锁定")
            } else {
                xlqy_core::tr!("未锁定")
            },
            (26.0, 365.0, 60.0, 13.0),
        ),
    ] {
        text(ui, frame, id, rect, value, TEXT);
    }
    text(
        ui,
        frame,
        "trade.partner.gold",
        (184.0, 58.0, 83.0, 13.0),
        &data.theirs.gold.to_string(),
        TEXT,
    );
    text(
        ui,
        frame,
        "trade.self.gold",
        (184.0, 225.0, 83.0, 13.0),
        &data.mine.gold.to_string(),
        TEXT,
    );
    image(
        ui,
        frame,
        assets.image("trade-gold"),
        "trade.partner.gold-icon",
        "trade-gold",
        (162.0, 56.0, 16.0, 15.0),
    );
    image(
        ui,
        frame,
        assets.image("trade-gold"),
        "trade.self.gold-icon",
        "trade-gold",
        (162.0, 223.0, 16.0, 15.0),
    );
    let gold_input_rect = (162.0, 223.0, 16.0, 15.0);
    let gold_input_target = frame.rect(
        gold_input_rect.0,
        gold_input_rect.1,
        gold_input_rect.2,
        gold_input_rect.3,
    );
    if frame
        .interact(ui, "trade.self.gold-input", gold_input_target)
        .clicked()
        && !data.mine.locked
    {
        frame.events.push(UiEvent::TradeGoldInputRequested);
    }
    frame.record(
        "trade.self.gold-input",
        "window.Trade",
        UiNodeKind::Button,
        gold_input_rect,
        Vec::new(),
        Some("typed_ui_event"),
    );
    let hovered_tooltip = slots(ui, frame, world, &data.theirs, false);
    let hovered_tooltip = slots(ui, frame, world, &data.mine, true).or(hovered_tooltip);
    for (id, label, act, rect) in [
        (
            "trade.action.lock",
            if data.mine.locked { xlqy_core::tr!("解锁") } else { xlqy_core::tr!("锁定") },
            if data.mine.locked {
                TradeAct::Unlock
            } else {
                TradeAct::Lock
            },
            (102.0, 363.0, 74.0, 20.0),
        ),
        (
            "trade.action.confirm",
            xlqy_core::tr!("交易"),
            TradeAct::Confirm,
            (165.0, 363.0, 74.0, 20.0),
        ),
        (
            "trade.action.cancel",
            xlqy_core::tr!("取消"),
            TradeAct::Cancel,
            (228.0, 363.0, 74.0, 20.0),
        ),
    ] {
        action(
            ui,
            frame,
            assets.image("trade-action"),
            id,
            label,
            rect,
            UiEvent::TradeAction(act),
        );
    }
    if let Some((anchor, tooltip)) = hovered_tooltip {
        crate::screen_ui::inventory::paint_item_tooltip(
            ui,
            frame,
            anchor,
            &tooltip,
            "trade",
            "window.Trade",
        );
    }
}

fn slots(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    world: &WorldSnapshot,
    data: &TradeSide,
    mine: bool,
) -> Option<((f32, f32, f32, f32), xlqy_core::ItemTooltip)> {
    let (prefix, top) = if mine {
        ("self", 245.0)
    } else {
        ("partner", 80.0)
    };
    let mut hovered_tooltip = None;
    for index in 0..24usize {
        let rect = (
            7.0 + (index % 8) as f32 * 37.0,
            top + (index / 8) as f32 * 37.0,
            36.0,
            36.0,
        );
        let value = data.items.get(index).and_then(Option::as_ref);
        let id = format!("trade.{prefix}.slot.{index}");
        let target = frame.rect(rect.0, rect.1, rect.2, rect.3);
        if let Some(value) = value {
            let s = frame.plane.scale;
            let (tier, flags) = crate::screen_ui::slot_aura::classify_item_view(value);
            crate::screen_ui::slot_aura::paint_slot_aura_back(ui, target, 2.5 * s, s, tier, flags);
            crate::screen_ui::inventory::paint_item(ui, frame.plane, target, value);
            crate::screen_ui::slot_aura::paint_slot_aura_front(ui, target, 2.5 * s, s, tier, flags);
        }
        let source_hovered = ui.input(|input| {
            input
                .pointer
                .hover_pos()
                .is_some_and(|position| target.contains(position))
        });
        if source_hovered && value.is_some() {
            ui.painter().rect_stroke(
                target,
                0.0,
                (1.0, egui::Color32::from_rgb(235, 203, 139)),
                egui::StrokeKind::Outside,
            );
            hovered_tooltip = xlqy_core::trade_item_tooltip(world, mine, index as u32)
                .map(|tooltip| (rect, tooltip));
        }
        if mine {
            let response = frame.interact(ui, &id, target);
            if response.clicked() {
                frame.events.push(UiEvent::SlotClicked {
                    slot: SlotRef::Trade(index as u32),
                    occupant: item_ref(world, index),
                });
            }
        }
        frame.record(
            id,
            "window.Trade",
            UiNodeKind::Slot,
            rect,
            Vec::new(),
            mine.then_some("typed_ui_event"),
        );
    }
    hovered_tooltip
}
fn item_ref(world: &WorldSnapshot, index: usize) -> Option<ItemRef> {
    let item = world
        .trade
        .mine
        .items
        .iter()
        .find(|item| item.i == index as i64)?;
    let definition = world.item_defs.iter().find(|definition| {
        definition.definition_id == item.definition_id || definition.name == item.name
    });
    Some(ItemRef {
        id: 0,
        name: item.name.clone(),
        icon: definition.map_or_else(|| item.icon.clone(), |value| value.visual_asset_id.clone()),
        qty: item.qty.max(0) as u32,
        equip_kind: None,
        server_idx: index as u64,
        not_usable: false,
    })
}
fn image(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    uri: Option<&str>,
    id: &str,
    asset: &str,
    rect: (f32, f32, f32, f32),
) {
    if let Some(uri) = uri {
        egui::Image::from_uri(uri)
            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
            .fit_to_exact_size(frame.rect(rect.0, rect.1, rect.2, rect.3).size())
            .paint_at(ui, frame.rect(rect.0, rect.1, rect.2, rect.3));
    }
    frame.record(
        id,
        "window.Trade",
        UiNodeKind::Image,
        rect,
        vec![UiPaintTrace::Image {
            asset_id: asset.into(),
            mode: UiImageMode::Exact,
        }],
        None,
    );
}
fn button(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    uri: Option<&str>,
    id: &str,
    rect: (f32, f32, f32, f32),
    event: UiEvent,
) {
    let response = frame.interact(ui, id, frame.rect(rect.0, rect.1, rect.2, rect.3));
    if let Some(uri) = uri {
        egui::Image::from_uri(uri)
            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
            .fit_to_exact_size(frame.rect(rect.0, rect.1, rect.2, rect.3).size())
            .paint_at(ui, frame.rect(rect.0, rect.1, rect.2, rect.3));
    }
    if response.clicked() {
        frame.events.push(event);
    }
    frame.record(
        id,
        "window.Trade",
        UiNodeKind::Button,
        rect,
        Vec::new(),
        Some("typed_ui_event"),
    );
}
fn action(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    uri: Option<&str>,
    id: &str,
    label: &str,
    rect: (f32, f32, f32, f32),
    event: UiEvent,
) {
    button(ui, frame, uri, id, rect, event);
    let x = rect.0 + (rect.2 - source_text::width(label)) * 0.5;
    text(
        ui,
        frame,
        &format!("{id}.label"),
        (x, rect.1 + 4.0, rect.2, 12.0),
        label,
        TEXT,
    );
}
fn text(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    rect: (f32, f32, f32, f32),
    value: &str,
    color: egui::Color32,
) {
    let value = source_text::ellipsize(value, rect.2);
    let size = source_text::paint(
        ui,
        frame.plane,
        frame.rect(rect.0, rect.1, rect.2, rect.3).min,
        &[(&value, color)],
    );
    frame.record(
        id,
        "window.Trade",
        UiNodeKind::Text,
        rect,
        vec![UiPaintTrace::Text {
            value: value.clone(),
            role: "trade.value".into(),
            font_size_centi: 1200,
            color: "#e5ddbc".into(),
        }],
        None,
    );
    frame.observe_text(id, &value, 12.0, size);
}
