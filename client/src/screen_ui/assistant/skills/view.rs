use super::super::source_controls::{editable, observe, source_checkbox};
use crate::screen_ui::frame::ScreenFrame;
use bevy_egui::egui;
use xlqy_core::{assistant::AssistantSkillEdit as Edit, AssistantQuickSlot, UiEvent};
use xlqy_wire::AssistantConfigState;

/// Assistant.dfm GroupBox16/6: six attack rows and four support rows, with
/// per-row dropdowns. No picker is appended below the fixed page/footer.
pub fn draw(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, config: &AssistantConfigState) {
    let origin = ui.max_rect().min;
    let s = frame.plane.scale;
    let rect =
        |x, y, w, h| egui::Rect::from_min_size(origin + egui::vec2(x, y) * s, egui::vec2(w, h) * s);
    for (support, group, title, top, height) in [
        (false, "attack", xlqy_core::tr!("攻击技能"), 4.0, 169.0),
        (true, "buff", xlqy_core::tr!("辅助技能"), 176.0, 121.0),
    ] {
        ui.painter().rect_stroke(
            rect(8.0, top, 409.0, height),
            0.0,
            egui::Stroke::new(s, egui::Color32::GRAY),
            egui::StrokeKind::Inside,
        );
        ui.put(rect(16.0, top - 1.0, 64.0, 14.0), egui::Label::new(title));
        let slots = if support {
            &config.support_skills
        } else {
            &config.attack_skills
        };
        for index in 0..if support { 4 } else { 6 } {
            let y = top + 16.0 + index as f32 * 24.0;
            let combo_y = y + if support && index > 0 { 1.0 } else { 0.0 };
            let id = format!("assistant.skill.{group}.{index}");
            let slot = slots.get(index);
            let key = slot
                .and_then(|slot| slot.quick_slot)
                .and_then(AssistantQuickSlot::from_index);
            // A row the server never stored shows the source first-open key
            // (Assistant.cpp:139-148, ItemIndex 0..9 = F1..F10), which the
            // editor materializes on the first edit. A stored legacy row
            // without a key still reads 未配置.
            let shown = match slot {
                None => Some(default_key(support, index)),
                Some(_) => key,
            };
            let label = shown.map_or(xlqy_core::tr!("未配置"), |key| key.label());
            let mut enabled = slot
                .is_some_and(|slot| !slot.disabled && key.is_some() && slot.skill_id.is_empty());
            let response = source_checkbox(
                ui,
                rect(24.0, y + 3.0, 81.0, 17.0),
                &format!("{id}.toggle.control"),
                &mut enabled,
                &format!("{title}{}：", index + 1),
                s,
            );
            observe(
                frame,
                &format!("{id}.toggle"),
                &response,
                if enabled { xlqy_core::tr!("开") } else { xlqy_core::tr!("关") },
                ui.is_enabled(),
            );
            if response.changed() {
                frame.events.push(UiEvent::AssistantSkill(Edit::Enabled {
                    support,
                    index,
                    enabled,
                }));
            }
            let layer = ui.layer_id();
            let selector_width = if support { 89.0 } else { 90.0 };
            ui.scope_builder(
                egui::UiBuilder::new().max_rect(rect(112.0, combo_y, selector_width, 20.0)),
                |ui| {
                    let combo = ui.push_id((&id, "key"), |ui| {
                        ui.put(ui.max_rect(), egui::Button::new(format!("{label} ▾")))
                    });
                    egui::Popup::menu(&combo.inner)
                        // egui's default zero-gap upward placement can overlap
                        // the final F10 choice with this owner button. A real
                        // center click then closes the popup without emitting
                        // the source selection. Keep every menu row separate.
                        .gap(4.0 * s)
                        .width(selector_width * s)
                        .show(|ui| {
                            // Keep the popup above its foreground owner and footer.
                            // egui only nests layers of the same order (debug assert otherwise).
                            if layer.order == ui.layer_id().order {
                                ui.ctx().set_sublayer(layer, ui.layer_id());
                            }
                            for choice in AssistantQuickSlot::ALL {
                                let response =
                                    ui.selectable_label(key == Some(choice), choice.label());
                                observe(
                                    frame,
                                    &format!("{id}.choice.{}", choice.index()),
                                    &response,
                                    choice.label(),
                                    ui.is_enabled(),
                                );
                                if response.clicked() {
                                    frame.events.push(UiEvent::AssistantSkill(Edit::Select {
                                        support,
                                        index,
                                        key: choice,
                                    }));
                                }
                            }
                        });
                    observe(
                        frame,
                        &format!("{id}.select"),
                        &combo.inner,
                        label,
                        ui.is_enabled(),
                    );
                },
            );
            ui.put(
                rect(216.0, y + 5.0, 60.0, 12.0),
                egui::Label::new(xlqy_core::tr!("间隔时间：")),
            );
            ui.put(rect(376.0, y + 5.0, 16.0, 12.0), egui::Label::new(xlqy_core::tr!("秒")));
            let seconds = slot.map_or(if support { 30 } else { 3 }, |slot| {
                slot.min_interval_ms / 1000
            });
            // Assistant.dfm ComboBox81..84 all list 100..600.
            let choices: Vec<String> = if support {
                (1..=6).map(|n| (n * 100).to_string()).collect()
            } else {
                (1..=10).map(|n| n.to_string()).collect()
            };
            if let Some(value) = editable(
                ui,
                frame,
                &format!("{id}.interval"),
                rect(280.0, combo_y, 89.0, 20.0),
                &seconds.to_string(),
                &choices,
                None,
            ) {
                if let Ok(seconds) = value.parse() {
                    frame.events.push(UiEvent::AssistantSkill(Edit::Interval {
                        support,
                        index,
                        seconds,
                    }));
                }
            }
        }
    }
}

/// Source first-open quick key of an attack (F1..F6) or support (F7..F10) row.
fn default_key(support: bool, index: usize) -> AssistantQuickSlot {
    AssistantQuickSlot::ALL[index + if support { 6 } else { 0 }]
}
