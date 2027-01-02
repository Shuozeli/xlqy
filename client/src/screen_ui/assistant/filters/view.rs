use super::super::source_controls::{observe, source_checkbox};
use crate::screen_ui::frame::ScreenFrame;
use bevy_egui::egui;
use xlqy_core::{
    assistant::filters::{Command, Config, Edit, Kind, View, MONSTER_GRADES},
    UiEvent,
};
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

pub fn draw(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, view: &View) {
    if !view.legacy.is_empty() {
        super::legacy::draw(ui, frame, &view.legacy);
        return;
    }
    let origin = ui.max_rect().min;
    let scale = frame.plane.scale;
    let rect = |x, y, w, h| {
        egui::Rect::from_min_size(origin + egui::vec2(x, y) * scale, egui::vec2(w, h) * scale)
    };
    for (kind, x, y, height, title, caption) in [
        (
            Kind::Pickup,
            8.0,
            8.0,
            145.0,
            xlqy_core::tr!("拾取过滤（每行一个名称）"),
            xlqy_core::tr!("只拾取名单中的物品（全名）"),
        ),
        (
            Kind::Combat,
            216.0,
            8.0,
            145.0,
            xlqy_core::tr!("打怪 · 只打勾选的品质"),
            xlqy_core::tr!("按全名过滤（每行一个）"),
        ),
        (
            Kind::Gather,
            8.0,
            157.0,
            137.0,
            xlqy_core::tr!("采集过滤（每行一个名称）"),
            xlqy_core::tr!("只采集名单中的资源（全名）"),
        ),
        (
            Kind::Mine,
            216.0,
            157.0,
            137.0,
            xlqy_core::tr!("挖矿过滤（每行一个名称）"),
            xlqy_core::tr!("只挖掘名单中的矿藏（全名）"),
        ),
    ] {
        let prefix = format!("assistant.filters.{}", kind.activity());
        let group = rect(x, y, 201.0, height);
        super::super::source_controls::glass_group_box(ui, group, scale);
        ui.put(rect(x + 8.0, y - 6.0, 184.0, 14.0), egui::Label::new(title));
        frame.record(
            format!("{prefix}.group"),
            "assistant.page",
            UiNodeKind::Window,
            frame.plane.source_rect(group),
            vec![UiPaintTrace::Text {
                role: "group.title".into(),
                value: title.into(),
                color: "#000000".into(),
                font_size_centi: 1200,
            }],
            None,
        );
        let config = view.config.get(kind);
        let mut enabled = config.enabled;
        let check = rect(
            x + 16.0,
            y + 16.0,
            if kind == Kind::Pickup { 169.0 } else { 161.0 },
            17.0,
        );
        let response = source_checkbox(
            ui,
            check,
            &format!("{prefix}.enabled.control"),
            &mut enabled,
            caption,
            scale,
        );
        observe(
            frame,
            &format!("{prefix}.enabled"),
            &response,
            caption,
            ui.is_enabled(),
        );
        if response.changed() {
            frame
                .events
                .push(UiEvent::AssistantFilters(Command::Edit(Edit::Enabled(
                    kind, enabled,
                ))));
        }
        // 自动打怪 also chooses monster grades: two rows between switch and Memo.
        let grades = if kind == Kind::Combat { 38.0 } else { 0.0 };
        if kind == Kind::Combat {
            grade_row(ui, frame, &view.config, &rect, x + 16.0, y + 38.0, scale);
        }
        let offset = 40.0 + grades;
        let warning = super::controls::warning(
            ui, frame, view, kind, rect(x + 8.0, y + offset, 185.0, 16.0),
        );
        let top = offset + if warning { 17.0 } else { 0.0 };
        let memo = rect(x + 16.0, y + top, 169.0, height - 16.0 - top);
        frame.record(
            format!("{prefix}.memo"),
            format!("{prefix}.group"),
            UiNodeKind::Window,
            frame.plane.source_rect(memo),
            vec![],
            Some("vertical_scroll"),
        );
        let mut text = config.lines.join("\n");
        ui.scope_builder(egui::UiBuilder::new().max_rect(memo), |ui| {
            ui.set_clip_rect(memo.intersect(ui.clip_rect()));
            egui::ScrollArea::vertical()
                .id_salt(format!("{prefix}.scroll"))
                .max_height(memo.height())
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                .show(ui, |ui| {
                    let response = ui.add_sized(
                        egui::vec2(ui.available_width(), memo.height()),
                        egui::TextEdit::multiline(&mut text)
                            .id(egui::Id::new(format!("{prefix}.lines")))
                            .desired_width(f32::INFINITY),
                    );
                    observe(
                        frame,
                        &format!("{prefix}.lines"),
                        &response,
                        &text,
                        ui.is_enabled(),
                    );
                    frame.interactive_rects.pop();
                    frame
                        .interactive_rects
                        .push(response.rect.intersect(ui.clip_rect()));
                    if response.changed() {
                        frame
                            .events
                            .push(UiEvent::AssistantFilters(Command::Edit(Edit::Lines(
                                kind,
                                text.clone(),
                            ))));
                    }
                });
        });
    }
    ui.allocate_rect(rect(0.0, 0.0, 427.0, 297.0), egui::Sense::hover());
}

/// 白怪 绿怪 蓝怪 / 紫怪 金怪: which grades 自动打怪 attacks.
fn grade_row(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    config: &Config,
    rect: &impl Fn(f32, f32, f32, f32) -> egui::Rect,
    x: f32,
    y: f32,
    scale: f32,
) {
    const WIDTH: f32 = 56.0;
    super::controls::select_all(
        ui, frame, rect(x + WIDTH * 2.0, y + 18.0, WIDTH, 17.0), config.attacks_no_grade(),
    );
    for (index, (grade, _)) in MONSTER_GRADES.into_iter().enumerate() {
        let id = format!("assistant.filters.4.grade.{grade}");
        let name = [
            xlqy_core::tr!("白怪"),
            xlqy_core::tr!("绿怪"),
            xlqy_core::tr!("蓝怪"),
            xlqy_core::tr!("紫怪"),
            xlqy_core::tr!("金怪"),
        ][index];
        let mut attack = config.attacks_grade(grade);
        let response = source_checkbox(
            ui,
            rect(
                x + WIDTH * (index % 3) as f32,
                y + 18.0 * (index / 3) as f32,
                WIDTH - 1.0,
                17.0,
            ),
            &format!("{id}.control"),
            &mut attack,
            name,
            scale,
        )
        .on_hover_text(xlqy_core::tr!("勾上的颜色才打，和名单同时生效"));
        observe(frame, &id, &response, name, ui.is_enabled());
        if response.changed() {
            frame
                .events
                .push(UiEvent::AssistantFilters(Command::Edit(Edit::AttackGrade(
                    grade, attack,
                ))));
        }
    }
}
