//! Egui painter for the live animated sprite & cloth aura preview stage.

use bevy_egui::egui::{self, Align2, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};
use xlqy_core::i18n::display_name;
use xlqy_core::v3_ui::{aura_tint_rgb_u8, WardrobePreviewDraft};
use xlqy_core::world::WorldSnapshot;

use crate::runtime_config::asset_urls::static_asset_url;
use crate::runtime_config::wardrobe_preview as frame_uris;
use crate::screen_ui::activity_hub::theme;
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};

use super::preview::{
    compose_mount_preview_uri, compose_pet_preview_uri, compose_player_preview_uri,
    effective_preview_look, mount_prof_gender, player_variant, preview_pet_target,
    MOUNTED_AURA_LIFT, STAND_FRAMES, STAND_FRAME_MS,
};

/// Paint the animated preview sprite (+ tinted cloth aura) inside `med_src`.
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_animated_stage(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    med_src: SourceRect,
    world: &WorldSnapshot,
    draft: &WardrobePreviewDraft,
    tab: u8,
    hovered_pet: Option<&str>,
    last_preview_uri: &mut Option<(String, String)>,
    now: f64,
) -> String {
    let s = frame.plane.scale;
    let med_rect = frame.rect(med_src.0, med_src.1, med_src.2, med_src.3);
    let look = effective_preview_look(world, draft, tab);
    let [tr, tg, tb] = aura_tint_rgb_u8(look.aura_tint);
    let now_ms = (now.max(0.0) * 1000.0) as u64;
    let body_ticks = if draft.playing { now_ms / STAND_FRAME_MS } else { 0 };
    let frame_idx = (body_ticks % u64::from(STAND_FRAMES)) as u32;

    ui.painter().rect_filled(
        med_rect,
        CornerRadius::same((9.0 * s) as u8),
        Color32::from_rgba_unmultiplied(12, 18, 28, 224),
    );
    let pulse = 0.5 + 0.5 * (now * 2.2).sin() as f32;
    let pedestal = Pos2::new(med_rect.center().x, med_rect.bottom() - 28.0 * s);
    ui.painter().circle_filled(
        pedestal,
        34.0 * s,
        Color32::from_rgba_unmultiplied(tr, tg, tb, (22.0 + 16.0 * pulse) as u8),
    );

    let (group_key, uri_opt, caption, is_mounted, show_aura) = if tab == 3 {
        if let Some((chr, label)) = preview_pet_target(world, draft, hovered_pet) {
            let uri = compose_pet_preview_uri(world, chr, draft.direction, now_ms, draft.playing);
            (format!("pet:{chr}:{}", draft.direction), uri, label, false, false)
        } else {
            ("pet:none".into(), None, xlqy_core::tr!("暂无宠物预览").to_owned(), false, false)
        }
    } else if tab == 2 {
        let (prof_slug, gender_slug) = mount_prof_gender(world);
        let uri = compose_mount_preview_uri(
            prof_slug,
            gender_slug,
            look.mount_id,
            draft.direction,
            frame_idx,
            look.cloth,
            look.weapon,
            look.weapon_class,
        );
        let label = xlqy_core::tr!("{}号坐骑 · 骑乘预览", look.mount_id);
        (
            format!("mount:{}:{}:{}:{}", look.mount_id, look.cloth, look.weapon, draft.direction),
            uri,
            label,
            true,
            look.cloth_class > 0,
        )
    } else {
        let variant = player_variant(world);
        let uri = compose_player_preview_uri(
            &variant,
            draft.direction,
            frame_idx,
            look.cloth,
            look.weapon,
            look.weapon_class,
        );
        let label = if world.char.name.is_empty() {
            xlqy_core::tr!("侠客幻形预览").to_owned()
        } else {
            format!("{} · {}", world.char.name, display_name(&world.char.prof))
        };
        (
            format!(
                "player:{variant}:{}:{}:{}:{}",
                look.cloth, look.weapon, look.weapon_class, draft.direction
            ),
            uri,
            label,
            false,
            look.cloth_class > 0,
        )
    };

    let options = crate::screen_ui::root::sampling::ui_texture_options();
    let mut active_draw: Option<(String, Vec2)> = None;
    let mut is_loading = false;
    if let Some(uri) = uri_opt {
        match ui
            .ctx()
            .try_load_texture(&uri, options, egui::load::SizeHint::default())
        {
            Ok(egui::load::TexturePoll::Ready { texture }) => {
                *last_preview_uri = Some((group_key.clone(), uri.clone()));
                active_draw = Some((uri, texture.size));
            }
            Ok(egui::load::TexturePoll::Pending { .. }) => {
                is_loading = true;
                if let Some((prev_group, prev_uri)) = last_preview_uri.as_ref() {
                    if *prev_group == group_key {
                        if let Ok(egui::load::TexturePoll::Ready { texture }) = ui
                            .ctx()
                            .try_load_texture(prev_uri, options, egui::load::SizeHint::default())
                        {
                            active_draw = Some((prev_uri.clone(), texture.size));
                            is_loading = false;
                        }
                    }
                }
            }
            Err(_) => {}
        }
    }

    let viewport = Rect::from_min_max(
        Pos2::new(med_rect.left() + 4.0 * s, med_rect.top() + 18.0 * s),
        Pos2::new(med_rect.right() - 4.0 * s, med_rect.bottom() - 22.0 * s),
    );
    if let Some((draw_uri, tex_size)) = active_draw {
        let sprite_rect = contain_rect(viewport, tex_size, if tab == 3 { 1.35 } else { 1.28 });
        let mut child_ui = ui.new_child(egui::UiBuilder::new().max_rect(med_rect));
        child_ui.set_clip_rect(med_rect);
        egui::Image::from_uri(draw_uri)
            .texture_options(options)
            .fit_to_exact_size(sprite_rect.size())
            .paint_at(&child_ui, sprite_rect);

        if show_aura {
            paint_cloth_aura(
                &child_ui,
                sprite_rect,
                tex_size,
                look.cloth_class,
                look.aura_tint,
                body_ticks,
                is_mounted,
                options,
            );
        }
    } else {
        let msg = if is_loading {
            xlqy_core::tr!("正在加载预览...")
        } else {
            xlqy_core::tr!("预览准备中")
        };
        ui.painter().circle_stroke(
            viewport.center(),
            16.0 * s,
            Stroke::new(1.5 * s, Color32::from_rgba_unmultiplied(tr, tg, tb, 165)),
        );
        glass::text(
            ui,
            frame,
            (med_src.0 + 6.0, med_src.1 + med_src.3 * 0.5 + 14.0, med_src.2 - 12.0, 16.0),
            (msg, 8.6, theme::LABEL_2),
            Align2::CENTER_CENTER,
        );
    }

    caption
}

fn contain_rect(bounds: Rect, tex_size: Vec2, zoom: f32) -> Rect {
    let tw = tex_size.x.max(1.0);
    let th = tex_size.y.max(1.0);
    let fit = (bounds.width() / tw).min(bounds.height() / th) * zoom;
    Rect::from_center_size(bounds.center(), Vec2::new(tw * fit, th * fit))
}

#[allow(clippy::too_many_arguments)]
fn paint_cloth_aura(
    ui: &egui::Ui,
    sprite_rect: Rect,
    sprite_tex: Vec2,
    cloth_class: u8,
    aura_tint: u8,
    body_ticks: u64,
    mounted: bool,
    options: egui::TextureOptions,
) {
    let Some(aura) = frame_uris::cloth_aura_frame(cloth_class, body_ticks) else {
        return;
    };
    let sheet_uri = static_asset_url(&format!("assets/{}", aura.sheet));
    let Ok(egui::load::TexturePoll::Ready { texture }) = ui
        .ctx()
        .try_load_texture(&sheet_uri, options, egui::load::SizeHint::default())
    else {
        return;
    };
    let sw = texture.size.x.max(1.0);
    let sh = texture.size.y.max(1.0);
    let uv = Rect::from_min_max(
        Pos2::new(aura.x as f32 / sw, aura.y as f32 / sh),
        Pos2::new((aura.x + aura.width) as f32 / sw, (aura.y + aura.height) as f32 / sh),
    );
    let scale_x = sprite_rect.width() / sprite_tex.x.max(1.0);
    let scale_y = sprite_rect.height() / sprite_tex.y.max(1.0);
    let ground_x = sprite_rect.left() + (sprite_tex.x * 0.5) * scale_x;
    let ground_y = sprite_rect.top() + (sprite_tex.y * 0.667) * scale_y
        - if mounted { MOUNTED_AURA_LIFT * scale_y } else { 0.0 };
    let aura_rect = Rect::from_min_size(
        Pos2::new(
            ground_x - aura.center_x as f32 * scale_x,
            ground_y - aura.center_y as f32 * scale_y,
        ),
        Vec2::new(aura.width as f32 * scale_x, aura.height as f32 * scale_y),
    );
    let [tr, tg, tb] = aura_tint_rgb_u8(aura_tint);
    egui::Image::from_uri(sheet_uri)
        .uv(uv)
        .tint(Color32::from_rgba_unmultiplied(tr, tg, tb, 235))
        .texture_options(options)
        .fit_to_exact_size(aura_rect.size())
        .paint_at(ui, aura_rect);
}
