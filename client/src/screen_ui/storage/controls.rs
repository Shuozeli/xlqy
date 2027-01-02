//! Shared controls for the desktop and ordinary web warehouse.
use crate::screen_ui::frame::ScreenFrame;
use bevy_egui::egui::{self, Color32};
use xlqy_core::{warehouse::Edit, StorageView, UiEvent};
use xlqy_testkit::UiNodeKind;

const GOLD: Color32 = Color32::from_rgb(247, 209, 137);
const INK: Color32 = Color32::from_rgb(23, 36, 36);

fn control(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    key: &str,
    place: (f32, f32, f32),
    label: &str,
    active: bool,
    action: Option<UiEvent>,
) {
    let id = format!("storage.{key}");
    let (x, y, w) = place;
    let rect = frame.rect(x, y, w, 21.0);
    let response = frame.interact(ui, &id, rect);
    let enabled = action.is_some();
    let fill = if active {
        GOLD
    } else if enabled && response.hovered() {
        Color32::from_rgb(59, 106, 95)
    } else {
        Color32::from_rgb(36, 63, 60)
    };
    ui.painter().rect_filled(rect, 3.0, fill);
    let color = if active {
        INK
    } else if enabled {
        GOLD
    } else {
        Color32::GRAY
    };
    let font = egui::FontId::proportional(11.5 * frame.plane.scale);
    let width = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), color)
        .size()
        .x;
    let ratio = (rect.width() * 0.96 / width.max(1.)).min(1.);
    let size = ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(font.size * ratio),
        color,
    );
    if let Some(event) = action.filter(|_| response.clicked()) {
        frame.events.push(event);
    }
    frame.record(
        &id,
        "window.Storage",
        UiNodeKind::Button,
        (x, y, w, 21.0),
        Vec::new(),
        Some("typed_ui_event"),
    );
    frame.observe_text(&id, label, 11.5 * ratio, size.size());
    frame.resolve_geometry(&id, Some((x, y, w, 21.0)), Some((x, y, w, 21.0)));
}

pub(super) fn draw(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, view: &StorageView) {
    let sel = &view.selection;
    let s = frame.plane.scale;
    let edit = UiEvent::StorageEdit;
    ui.painter()
        .rect_filled(frame.rect(5., 55., 299., 300.), 2., INK);
    for (i, (name, label, mode)) in [
        ("single", xlqy_core::tr!("仓库"), None),
        ("put", xlqy_core::tr!("批量存入"), Some(true)),
        ("take", xlqy_core::tr!("批量取出"), Some(false)),
    ]
    .into_iter()
    .enumerate()
    {
        control(
            ui,
            frame,
            name,
            (7. + i as f32 * 68., 57., 65.),
            label,
            sel.deposit == mode,
            (!view.carrying && sel.deposit != mode).then_some(edit(Edit::Mode(mode))),
        );
    }
    let source = if sel.deposit == Some(true) {
        xlqy_core::tr!("包")
    } else {
        xlqy_core::tr!("仓")
    };
    ui.painter().text(
        frame.rect(211., 57., 90., 21.).center(),
        egui::Align2::CENTER_CENTER,
        format!("{source} {}/{}", view.used, view.capacity),
        egui::FontId::proportional(11. * s),
        GOLD,
    );

    let mut query = sel.query.clone();
    let rect = frame.rect(7., 81., 140., 21.);
    let response = ui.put(
        rect,
        egui::TextEdit::singleline(&mut query)
            .font(egui::FontId::proportional(11. * s))
            .hint_text(xlqy_core::tr!("搜索所有页"))
            .char_limit(36),
    );
    if response.changed() {
        frame.events.push(edit(Edit::Query(query)));
    }
    control(
        ui,
        frame,
        "previous",
        (151., 81., 34.),
        xlqy_core::tr!("上页"),
        false,
        sel.page.checked_sub(1).map(|p| edit(Edit::Page(p))),
    );
    control(
        ui,
        frame,
        "next",
        (267., 81., 34.),
        xlqy_core::tr!("下页"),
        false,
        (sel.page + 1 < view.pages).then_some(edit(Edit::Page(sel.page + 1))),
    );
    let mut page = sel.page + 1;
    let pager = ui.put(
        frame.rect(187., 81., 78., 21.),
        egui::DragValue::new(&mut page)
            .range(1..=view.pages)
            .suffix(format!("/{}", view.pages))
            .speed(0.15),
    );
    if pager.changed() {
        frame.events.push(edit(Edit::Page(page.saturating_sub(1))));
    }
    for slot in 0..40 {
        let (x, y, w, h) = super::layout::slot(slot);
        let rect = frame.rect(x, y, w, h);
        ui.painter()
            .rect_filled(rect, 2., Color32::from_rgb(16, 27, 29));
        ui.painter().rect_stroke(
            rect,
            2.,
            (s, Color32::from_rgb(84, 83, 60)),
            egui::StrokeKind::Inside,
        );
    }
    let note = |text: &str| {
        ui.painter().text(
            frame.rect(7., 292., 294., 25.).center(),
            egui::Align2::CENTER_CENTER,
            text,
            egui::FontId::proportional(11.5 * s),
            GOLD,
        );
    };
    let Some(deposit) = sel.deposit else {
        note(if view.slots.is_empty() {
            xlqy_core::tr!("没有匹配的物品")
        } else if view.carrying {
            xlqy_core::tr!("点击目标格放下物品")
        } else {
            xlqy_core::tr!("可跨页移动物品，点击页码跳页")
        });
        return;
    };
    let visible: Vec<_> = view
        .slots
        .iter()
        .filter(|cell| cell.item.is_some() && cell.guard != 0)
        .map(|cell| (cell.index as u16, cell.guard))
        .collect();
    let all = visible
        .iter()
        .all(|(slot, _)| sel.picked.contains_key(slot));
    let n = sel.picked.len();
    let overflow = n + visible
        .iter()
        .filter(|(slot, _)| !sel.picked.contains_key(slot))
        .count()
        > xlqy_core::STORE_BATCH_LIMIT;
    let verb = if deposit {
        xlqy_core::tr!("存入")
    } else {
        xlqy_core::tr!("取出")
    };
    let dest = if deposit {
        xlqy_core::tr!("仓库")
    } else {
        xlqy_core::tr!("背包")
    };
    if view.stale {
        note(xlqy_core::tr!("物品已变化，请清空后重选"));
    } else if sel.confirming {
        note(&xlqy_core::tr!(fmt "确认整组{verb} {n} 组？空间不足将全部取消"));
    } else if overflow {
        note(&xlqy_core::tr!(fmt "已选 {n}/40 组 · 全选超限，请逐个选择"));
    } else if view.slots.is_empty() {
        note(xlqy_core::tr!("没有匹配的物品"));
    } else {
        note(&xlqy_core::tr!(
            "已选 {n}/40 组 · {dest}空余 {} 格 · 同类优先叠放",
            view.target_free
        ));
    }
    control(
        ui,
        frame,
        "select",
        (7., 323., 96.),
        if all && !visible.is_empty() {
            xlqy_core::tr!("取消本页")
        } else {
            xlqy_core::tr!("全选本页")
        },
        false,
        (!visible.is_empty() && !overflow).then_some(edit(Edit::Toggle(visible))),
    );
    control(
        ui,
        frame,
        "clear",
        (106., 323., 72.),
        if sel.confirming {
            xlqy_core::tr!("返回")
        } else {
            xlqy_core::tr!("清空")
        },
        false,
        (n > 0).then_some(edit(if sel.confirming {
            Edit::Review(false)
        } else {
            Edit::Clear
        })),
    );
    let submit = if sel.confirming {
        UiEvent::StoreBatch {
            deposit,
            picks: sel.picked.iter().map(|(&i, &g)| (i, g)).collect(),
        }
    } else {
        edit(Edit::Review(true))
    };
    let label = if sel.confirming {
        xlqy_core::tr!(fmt "确认{verb}")
    } else {
        xlqy_core::tr!(fmt "{verb} {n} 组")
    };
    let ready = n > 0 && !view.stale && !view.carrying;
    control(
        ui,
        frame,
        "submit",
        (181., 323., 120.),
        &label,
        ready,
        ready.then_some(submit),
    );
}
