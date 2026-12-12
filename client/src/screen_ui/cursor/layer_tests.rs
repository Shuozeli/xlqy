//! The source cursor stays visible over every top-layer screen surface.
//!
//! Owner report (0.8.11) 「宝石镶嵌为什么看不到鼠标啊」: the OS cursor is
//! hidden while the source cursor is drawn (`system_cursor`), so the source
//! cursor must be painted above every window, including the remake-only
//! Tooltip-order windows that open after it and the egui windows a click
//! raises. Each case is rasterized by the software egui renderer: the pixel
//! under the traced cursor image must be the cursor texture's colour.

use std::sync::Arc;

use bevy_egui::egui::{self, load, Color32, Pos2};
use xlqy_core::equipment_inlay::{
    EquipmentInlayReject, EquipmentInlayRowSnapshot, EquipmentInlaySnapshot, EquipmentInlayState,
    EquipmentInlayUiEvent,
};
use xlqy_core::equipment_progression::InlayStat;
use xlqy_core::equipment_recycle::{EquipmentRecycleState, EquipmentRecycleUiEvent};
use xlqy_core::equipment_refine::{EquipmentRefineState, EquipmentRefineUiEvent};
use xlqy_core::equipment_upgrade::EquipmentUpgradeState;
use xlqy_core::{build_view, reduce, UiEvent, UiModel, WindowId};
use xlqy_testkit::UiRenderTree;

use crate::screen_ui::activity_hub::snapshot_tests::EguiSoftwareRenderer;
use crate::screen_ui::assets::ScreenAssets;
use crate::screen_ui::root::SourcePlane;

/// The cursor texture colour; nothing else in the UI paints pure magenta.
const CURSOR_INK: Color32 = Color32::from_rgb(255, 0, 255);

/// Answers every image request with one ready magenta texture, so the
/// cursor frame paints without the asset server.
struct ReadyCursorLoader(egui::TextureHandle);

impl load::TextureLoader for ReadyCursorLoader {
    fn id(&self) -> &str {
        "xlqy.test.ready-cursor"
    }

    fn load(
        &self,
        _ctx: &egui::Context,
        _uri: &str,
        _options: egui::TextureOptions,
        _hint: load::SizeHint,
    ) -> load::TextureLoadResult {
        Ok(load::TexturePoll::Ready {
            texture: load::SizedTexture::from_handle(&self.0),
        })
    }

    fn forget(&self, _uri: &str) {}

    fn forget_all(&self) {}

    fn byte_size(&self) -> usize {
        0
    }
}

type DrawWindow = Box<dyn Fn(&egui::Context, SourcePlane, &mut Vec<egui::Rect>, &mut Vec<UiEvent>, &mut UiRenderTree)>;

struct Surface {
    name: &'static str,
    draw: DrawWindow,
}

fn inlay() -> DrawWindow {
    let mut state = EquipmentInlayState::default();
    state.apply_ui(EquipmentInlayUiEvent::Open);
    state.receive(EquipmentInlaySnapshot {
        reject: EquipmentInlayReject::None,
        message: String::new(),
        item_name: "霜冥刃".into(),
        item_class: 3,
        total_stacks: 0,
        rows: vec![EquipmentInlayRowSnapshot {
            stat: InlayStat::Life,
            tier: 1,
            gem: "生命宝石".into(),
            stacks: 0,
            total_bonus: 0,
            next_bonus: 100,
            next_cost: 1,
            gems_available: 3,
        }],
    });
    let view = xlqy_core::equipment_inlay::view(&state).expect("inlay view");
    Box::new(move |ctx, plane, rects, events, trace| {
        crate::screen_ui::equipment_inlay::draw(ctx, plane, &view, rects, events, trace);
    })
}

fn recycle() -> DrawWindow {
    let mut state = EquipmentRecycleState::default();
    state.apply_ui(EquipmentRecycleUiEvent::Open);
    let view = xlqy_core::equipment_recycle::view(&state).expect("recycle view");
    Box::new(move |ctx, plane, rects, events, trace| {
        crate::screen_ui::equipment_recycle::draw(ctx, plane, &view, rects, events, trace);
    })
}

fn refine() -> DrawWindow {
    let mut state = EquipmentRefineState::default();
    state.apply_ui(EquipmentRefineUiEvent::Open);
    let view = xlqy_core::equipment_refine::view(&state).expect("refine view");
    Box::new(move |ctx, plane, rects, events, trace| {
        crate::screen_ui::equipment_refine::draw(ctx, plane, &view, rects, events, trace);
    })
}

fn upgrade() -> DrawWindow {
    let state = EquipmentUpgradeState { open: true, ..Default::default() };
    let view = xlqy_core::equipment_upgrade::view(&state).expect("upgrade view");
    Box::new(move |ctx, plane, rects, events, trace| {
        crate::screen_ui::equipment_upgrade::draw(ctx, plane, &view, rects, events, trace);
    })
}

fn opened(window: WindowId) -> xlqy_core::ViewState {
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::OpenWindow(window));
    build_view(&model, &Default::default())
}

fn activity_hub() -> DrawWindow {
    let hub = opened(WindowId::ActivityHub).activity_hub.expect("hub view");
    Box::new(move |ctx, plane, rects, events, trace| {
        crate::screen_ui::activity_hub::draw(ctx, plane, &hub, 0.0, rects, events, trace);
    })
}

fn system() -> DrawWindow {
    let system = opened(WindowId::System).system.expect("system view");
    Box::new(move |ctx, plane, rects, events, trace| {
        crate::screen_ui::system::draw(ctx, plane, &system, rects, events, trace);
    })
}

/// Any other egui window or modal a later change adds.
fn plain_window(order: egui::Order) -> DrawWindow {
    Box::new(move |ctx, _plane, rects, _events, _trace| {
        let window = egui::Window::new("plain")
            .id(egui::Id::new(("xlqy.test.plain-window", order)))
            .order(order)
            .fixed_rect(egui::Rect::from_min_size(egui::pos2(200.0, 150.0), egui::vec2(400.0, 300.0)))
            .show(ctx, |ui| ui.label("窗口"));
        rects.extend(window.map(|inner| inner.response.rect));
    })
}

fn modal() -> DrawWindow {
    Box::new(|ctx, _plane, rects, _events, _trace| {
        let modal = egui::Modal::new(egui::Id::new("xlqy.test.modal")).show(ctx, |ui| {
            ui.set_min_size(egui::vec2(300.0, 200.0));
            ui.label("确认");
        });
        rects.push(modal.response.rect);
    })
}

fn surfaces() -> Vec<Surface> {
    vec![
        Surface { name: "宝石镶嵌", draw: inlay() },
        Surface { name: "装备回收", draw: recycle() },
        Surface { name: "欧冶子 洗练", draw: refine() },
        Surface { name: "欧冶子 升级", draw: upgrade() },
        Surface { name: "活动中心", draw: activity_hub() },
        Surface { name: "系统设置", draw: system() },
        Surface { name: "egui Middle window", draw: plain_window(egui::Order::Middle) },
        Surface { name: "egui Tooltip window", draw: plain_window(egui::Order::Tooltip) },
        Surface { name: "egui modal", draw: modal() },
    ]
}

struct Pass {
    pixels: Vec<u8>,
    trace: UiRenderTree,
    os_cursor_hidden: bool,
    window: Option<egui::Rect>,
}

fn pass(
    renderer: &mut EguiSoftwareRenderer,
    assets: &ScreenAssets,
    surface: Option<&Surface>,
    input: Vec<egui::Event>,
) -> Pass {
    let mut hidden = false;
    let mut window = None;
    let (pixels, trace, _) = renderer.render_frame(input, None, |ctx, plane, events, trace| {
        let mut rects = Vec::new();
        if let Some(surface) = surface {
            (surface.draw)(ctx, plane, &mut rects, events, trace);
        }
        window = rects.first().copied();
        hidden = super::draw_source(
            ctx,
            plane,
            assets,
            (&Default::default(), &Default::default()),
            (bevy::prelude::Vec2::ZERO, 1.0),
            0,
            &rects,
            None,
            false,
            trace,
        );
    });
    Pass { pixels, trace, os_cursor_hidden: hidden, window }
}

fn pointer_events(pos: Pos2, pressed: Option<bool>) -> Vec<egui::Event> {
    let mut events = vec![egui::Event::PointerMoved(pos)];
    if let Some(pressed) = pressed {
        events.push(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        });
    }
    events
}

/// Magenta-dominant: the rasterizer's sampling and an egui window's
/// translucent shadow tint the cursor a little, but no UI paints magenta.
fn is_cursor_ink(color: Color32) -> bool {
    let (r, g, b) = (i32::from(color.r()), i32::from(color.g()), i32::from(color.b()));
    r > 2 * g + 100 && b > 2 * g + 100
}

/// The colour at the centre of the traced cursor image.
fn ink_under_cursor(pass: &Pass) -> Option<Color32> {
    let node = pass.trace.nodes.iter().find(|node| node.id == "cursor.source")?;
    let rect = node.rect.as_ref()?;
    let x = ((rect.x + rect.width / 2) / 100) as usize;
    let y = ((rect.y + rect.height / 2) / 100) as usize;
    let index = (y * 800 + x) * 4;
    let px = pass.pixels.get(index..index + 3)?;
    Some(Color32::from_rgb(px[0], px[1], px[2]))
}

/// The world is on screen with the source cursor first; then the surface
/// opens under the pointer and is clicked (which raises an egui window).
fn cursor_over(surface: &Surface) -> Pass {
    let mut renderer = EguiSoftwareRenderer::new();
    let texture = renderer.ctx.load_texture(
        "xlqy.test.cursor",
        egui::ColorImage::new([32, 32], vec![CURSOR_INK; 32 * 32]),
        egui::TextureOptions::NEAREST,
    );
    renderer.ctx.add_texture_loader(Arc::new(ReadyCursorLoader(texture)));
    let assets = ScreenAssets::default();
    let world = Pos2::new(60.0, 560.0);
    pass(&mut renderer, &assets, None, pointer_events(world, None));
    pass(&mut renderer, &assets, None, pointer_events(world, None));
    let opened = pass(&mut renderer, &assets, Some(surface), pointer_events(world, None));
    let window = opened.window.unwrap_or_else(|| panic!("{} drew no window", surface.name));
    let pointer = window.center();
    pass(&mut renderer, &assets, Some(surface), pointer_events(pointer, None));
    pass(&mut renderer, &assets, Some(surface), pointer_events(pointer, Some(true)));
    pass(&mut renderer, &assets, Some(surface), pointer_events(pointer, Some(false)));
    pass(&mut renderer, &assets, Some(surface), pointer_events(pointer, None))
}

#[test]
fn the_source_cursor_is_painted_above_every_top_layer_window() {
    for surface in surfaces() {
        // Arrange / Act
        let pass = cursor_over(&surface);

        // Assert: the OS cursor is hidden only because ours is on top.
        assert!(pass.os_cursor_hidden, "{}: the source cursor was not drawn", surface.name);
        let ink = ink_under_cursor(&pass);
        assert!(
            ink.is_some_and(is_cursor_ink),
            "{}: the window covers the source cursor while the OS cursor is hidden ({ink:?})",
            surface.name
        );
    }
}

#[test]
fn the_os_cursor_stays_visible_until_the_source_cursor_texture_is_ready() {
    // Arrange: no loader answers, as before the cursor frames download.
    let mut renderer = EguiSoftwareRenderer::new();
    let assets = ScreenAssets::default();
    let pointer = Pos2::new(400.0, 300.0);

    // Act
    let pass = pass(&mut renderer, &assets, None, pointer_events(pointer, None));

    // Assert
    assert!(!pass.os_cursor_hidden, "no cursor at all while the frames load");
}
