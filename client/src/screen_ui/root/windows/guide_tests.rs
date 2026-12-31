//! The 「?」 of every window: there, opening its tutorial, on nothing else.

use bevy_egui::egui;
use xlqy_core::guide_links::GuideTopic;
use xlqy_core::{UiEvent, UiModel, WindowId, WorldSnapshot};
use xlqy_testkit::{UiPaintTrace, UiRenderNode, UiRenderTree};

use super::{draw_window, ScreenUiRuntime, SourcePlane};
use crate::screen_ui::{assets::ScreenAssets, v3_panels, v3_panels::V3HudState};

/// What is on the screen: a window of the dock or a panel over it.
#[derive(Clone, Copy)]
enum Shown {
    Window(WindowId),
    Panel(fn(&mut V3HudState)),
}

const WINDOWS: [(WindowId, GuideTopic); 15] = [
    (WindowId::Character, GuideTopic::Grades),
    (WindowId::Inventory, GuideTopic::Bag),
    (WindowId::Skill, GuideTopic::Skills),
    (WindowId::LifeSkill, GuideTopic::LifeSkills),
    (WindowId::Task, GuideTopic::Quests),
    (WindowId::TaskQuery, GuideTopic::Quests),
    (WindowId::Guild, GuideTopic::Guild),
    (WindowId::Assistant, GuideTopic::Assistant),
    (WindowId::VendingSeller, GuideTopic::Trading),
    (WindowId::VendingBuyer, GuideTopic::Trading),
    (WindowId::Trade, GuideTopic::Trading),
    (WindowId::Shop, GuideTopic::Shop),
    (WindowId::ActivityHub, GuideTopic::Daily),
    (WindowId::DailyPanel, GuideTopic::Daily),
    (WindowId::Mailbox, GuideTopic::Mailbox),
];

const PANELS: [(fn(&mut V3HudState), GuideTopic); 12] = [
    (|state| workshop(state, 0, 0), GuideTopic::Refining),
    (|state| workshop(state, 1, 0), GuideTopic::Alchemy),
    (|state| workshop(state, 2, 0), GuideTopic::Repair),
    (|state| workshop(state, 3, 0), GuideTopic::Enhance),
    (|state| workshop(state, 3, 1), GuideTopic::Gems),
    (|state| workshop(state, 3, 2), GuideTopic::Enchant),
    (|state| workshop(state, 4, 0), GuideTopic::Pets),
    (|state| state.map_guide_open = true, GuideTopic::Treasure),
    (|state| state.sky_board_open = true, GuideTopic::SpiritTide),
    (|state| state.tower_ranking_open = true, GuideTopic::Tower),
    (|state| state.gacha_open = true, GuideTopic::BeastAltar),
    (|state| state.titles_open = true, GuideTopic::Titles),
];

fn workshop(state: &mut V3HudState, tab: u8, page: u8) {
    state.alchemy_open = true;
    state.alchemy_tab = tab;
    state.workshop_equip_subtab = page;
}

struct Screen {
    context: egui::Context,
    runtime: ScreenUiRuntime,
    world: WorldSnapshot,
    model: UiModel,
    shown: Shown,
}

impl Screen {
    fn new(shown: Shown) -> Self {
        let context = egui::Context::default();
        context.set_fonts(crate::screen_ui::fonts::definitions());
        let mut world = WorldSnapshot::default();
        world.char.name = "Tester".into();
        world.char.level = 60;
        world.shop = Some(xlqy_core::ShopSnap { kind: xlqy_core::ShopKind::Cash, ..Default::default() });
        world.vending = Some(Default::default());
        world.trade.partner = "Other".into();
        let mut model = UiModel::default();
        let mut runtime = ScreenUiRuntime::default();
        match shown {
            Shown::Window(window) => {
                xlqy_core::reduce(&mut model, UiEvent::OpenWindow(window));
            }
            Shown::Panel(open) => open(&mut runtime.v3_hud),
        }
        Self { context, runtime, world, model, shown }
    }

    fn pass(&mut self, input: Vec<egui::Event>) -> (UiRenderTree, Vec<UiEvent>) {
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let plane = SourcePlane::from_viewport(bounds);
        let view = xlqy_core::build_view(&self.model, &self.world);
        let assets = ScreenAssets::default();
        let (mut trace, mut events) = (UiRenderTree::default(), Vec::new());
        let raw = egui::RawInput { screen_rect: Some(bounds), events: input, ..Default::default() };
        let context = self.context.clone();
        let _ = context.run_ui(raw, |ui| {
            let ctx = ui.ctx();
            crate::screen_ui::fonts::apply_text_styles(ctx, plane.scale);
            match self.shown {
                Shown::Window(window) => draw_window(
                    ctx,
                    plane,
                    window,
                    &view,
                    &self.world,
                    &self.model,
                    &[],
                    None,
                    &assets,
                    0.0,
                    &mut self.runtime,
                    &mut events,
                    &mut trace,
                ),
                Shown::Panel(_) => {
                    let mut rects = Vec::new();
                    let hud = &mut self.runtime.v3_hud;
                    v3_panels::draw_v3_hud_overlay(ctx, plane, &self.world, hud, &mut rects, &mut events, &mut trace);
                }
            }
        });
        (trace, events)
    }

    /// A mouse press at `at`: move, down, up. The events of all three.
    fn click(&mut self, at: egui::Pos2) -> Vec<UiEvent> {
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        let inputs = [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)]];
        inputs.into_iter().flat_map(|input| self.pass(input).1).collect()
    }
}

fn every_place() -> impl Iterator<Item = (Shown, GuideTopic)> {
    let windows = WINDOWS.into_iter().map(|(window, topic)| (Shown::Window(window), topic));
    windows.chain(PANELS.into_iter().map(|(open, topic)| (Shown::Panel(open), topic)))
}

fn rect(node: &UiRenderNode) -> egui::Rect {
    let r = node.rect.expect("a place");
    let f = |v: i32| v as f32 / 100.0;
    egui::Rect::from_min_size(egui::pos2(f(r.x), f(r.y)), egui::vec2(f(r.width), f(r.height)))
}

/// The one node with the painted 「?」.
fn key(trace: &UiRenderTree) -> Result<UiRenderNode, String> {
    let painted = |paint: &UiPaintTrace| matches!(paint, UiPaintTrace::Text { role, .. } if role == "guide");
    let keys: Vec<_> = trace.nodes.iter().filter(|node| node.paint.iter().any(painted)).collect();
    match keys[..] {
        [key] => Ok(key.clone()),
        _ => Err(format!("{} keys", keys.len())),
    }
}

fn opens(shown: Shown, topic: GuideTopic) -> Result<(), String> {
    let mut screen = Screen::new(shown);
    let (trace, _) = screen.pass(Vec::new());
    let events = screen.click(rect(&key(&trace)?).center());
    let opened: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            UiEvent::OpenGuide(topic) => Some(*topic),
            _ => None,
        })
        .collect();
    (opened == [topic]).then_some(()).ok_or(format!("opened {opened:?}"))
}

fn lies_free(shown: Shown) -> Result<(), String> {
    let (trace, _) = Screen::new(shown).pass(Vec::new());
    let key = key(&trace)?;
    let covered = trace.nodes.iter().find(|other| {
        other.id != key.id
            && other.interaction.as_deref() == Some("typed_ui_event")
            && other.rect.is_some()
            && rect(other).shrink(0.01).intersects(rect(&key))
    });
    covered.map_or(Ok(()), |other| Err(format!("over {}", other.id)))
}

/// All faults at once, one line each.
fn faults(check: impl Fn(Shown, GuideTopic) -> Result<(), String>) -> Vec<String> {
    every_place()
        .enumerate()
        .filter_map(|(row, (shown, topic))| Some(format!("row {row}, {topic:?}: {}", check(shown, topic).err()?)))
        .collect()
}

#[test]
fn the_key_of_every_window_opens_its_tutorial() {
    // Act
    let faults = faults(opens);

    // Assert
    assert!(faults.is_empty(), "{faults:#?}");
}

#[test]
fn the_key_lies_on_no_other_control() {
    // Act
    let faults = faults(|shown, _| lies_free(shown));

    // Assert
    assert!(faults.is_empty(), "{faults:#?}");
}
