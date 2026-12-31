//! Complete structural (`UiRenderTree`) & visual (pixel-rasterized `egui`)
//! snapshot tests for the modernized minimap activity shortcuts, floating
//! daily tracker, and standalone Activity Hub, plus a deterministic frame
//! exporter for generating the real-UI interactive demo GIF.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use bevy_egui::egui::{self, Color32, ImageData, Pos2, Rect, TextureId};
use xlqy_core::activity_hub::{badges, project_tracker, ActivityHubEvent, ActivityTab};
use xlqy_core::activity_shortcuts::ActivityShortcut;
use xlqy_core::afk::{AfkCommission, AfkStatus};
use xlqy_core::welfare::{
    WelfareAchievement, WelfareChest, WelfareMilestone, WelfareSeasonLevel, WelfareStatus,
    WelfareWeeklyChest,
};
use xlqy_core::world::{Quest, QuestObj, WorldSnapshot};
use xlqy_core::{build_view, reduce, UiEvent, UiModel};
use xlqy_testkit::UiRenderTree;

use super::theme;
use crate::screen_ui::{
    frame::ScreenFrame,
    hud::{activity_shortcuts, daily_tracker},
    root::SourcePlane,
};

const W: usize = 800;
const H: usize = 600;
const BOUNDS: Rect = Rect {
    min: Pos2::ZERO,
    max: Pos2::new(W as f32, H as f32),
};

// ─────────────────────────────────────────────────────────────────────────────
// Pure-Rust Software Rasterizer for Real egui::FullOutput (zero GPU needed)
// ─────────────────────────────────────────────────────────────────────────────

struct TextureBuf {
    w: usize,
    h: usize,
    /// Premultiplied RGBA bytes.
    rgba: Vec<u8>,
}

pub(crate) struct EguiSoftwareRenderer {
    pub(crate) ctx: egui::Context,
    textures: HashMap<TextureId, TextureBuf>,
}

impl EguiSoftwareRenderer {
    pub(crate) fn new() -> Self {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::screen_ui::fonts::definitions());
        let init = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(BOUNDS),
                ..Default::default()
            },
            |ui| crate::screen_ui::fonts::apply_text_styles(ui.ctx(), 1.0),
        );
        let mut this = Self {
            ctx,
            textures: HashMap::new(),
        };
        this.apply_textures(&init.textures_delta);
        this
    }

    fn apply_textures(&mut self, delta: &egui::TexturesDelta) {
        for (id, image_delta) in &delta.set {
            let (src_w, src_h, src_rgba) = match &image_delta.image {
                ImageData::Color(c) => {
                    let mut bytes = Vec::with_capacity(c.pixels.len() * 4);
                    for p in &c.pixels {
                        bytes.extend_from_slice(&p.to_array());
                    }
                    (c.size[0], c.size[1], bytes)
                }
            };
            if let Some([ox, oy]) = image_delta.pos {
                if let Some(tex) = self.textures.get_mut(id) {
                    for y in 0..src_h {
                        for x in 0..src_w {
                            let dx = ox + x;
                            let dy = oy + y;
                            if dx < tex.w && dy < tex.h {
                                let si = (y * src_w + x) * 4;
                                let di = (dy * tex.w + dx) * 4;
                                tex.rgba[di..di + 4].copy_from_slice(&src_rgba[si..si + 4]);
                            }
                        }
                    }
                }
            } else {
                self.textures.insert(
                    *id,
                    TextureBuf {
                        w: src_w,
                        h: src_h,
                        rgba: src_rgba,
                    },
                );
            }
        }
        for id in &delta.free {
            self.textures.remove(id);
        }
    }

    pub(crate) fn render_frame(
        &mut self,
        input: Vec<egui::Event>,
        cursor_overlay: Option<(Pos2, bool)>,
        mut draw_fn: impl FnMut(&egui::Context, SourcePlane, &mut Vec<UiEvent>, &mut UiRenderTree),
    ) -> (Vec<u8>, UiRenderTree, Vec<UiEvent>) {
        let plane = SourcePlane::from_viewport(BOUNDS);
        let mut trace = UiRenderTree {
            logical_size: [W as u32, H as u32],
            ..UiRenderTree::default()
        };
        let mut events = Vec::new();
        let output = self.ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(BOUNDS),
                events: input,
                ..Default::default()
            },
            |ui| {
                draw_fn(ui.ctx(), plane, &mut events, &mut trace);
            },
        );
        self.apply_textures(&output.textures_delta);
        let primitives = self.ctx.tessellate(output.shapes, 1.0);

        let mut fb = procedural_hangzhou_backdrop();
        for prim in &primitives {
            if let egui::epaint::Primitive::Mesh(mesh) = &prim.primitive {
                self.rasterize_mesh(&mut fb, mesh, prim.clip_rect);
            }
        }
        if let Some((pos, clicking)) = cursor_overlay {
            draw_cursor_overlay(&mut fb, pos, clicking);
        }
        trace.nodes.sort_by(|a, b| a.id.cmp(&b.id));
        (fb, trace, events)
    }

    fn rasterize_mesh(&self, fb: &mut [u8], mesh: &egui::Mesh, clip: Rect) {
        let tex = self.textures.get(&mesh.texture_id);
        let min_x = (clip.min.x.floor() as i32).clamp(0, W as i32 - 1);
        let max_x = (clip.max.x.ceil() as i32).clamp(0, W as i32 - 1);
        let min_y = (clip.min.y.floor() as i32).clamp(0, H as i32 - 1);
        let max_y = (clip.max.y.ceil() as i32).clamp(0, H as i32 - 1);

        for tri in mesh.indices.chunks_exact(3) {
            let v0 = mesh.vertices[tri[0] as usize];
            let v1 = mesh.vertices[tri[1] as usize];
            let v2 = mesh.vertices[tri[2] as usize];
            let area = edge(v0.pos, v1.pos, v2.pos);
            if area.abs() < 1e-4 {
                continue;
            }
            let inv_area = 1.0 / area;

            let bx0 = v0.pos.x.min(v1.pos.x).min(v2.pos.x).floor() as i32;
            let bx1 = v0.pos.x.max(v1.pos.x).max(v2.pos.x).ceil() as i32;
            let by0 = v0.pos.y.min(v1.pos.y).min(v2.pos.y).floor() as i32;
            let by1 = v0.pos.y.max(v1.pos.y).max(v2.pos.y).ceil() as i32;

            let x0 = bx0.max(min_x);
            let x1 = bx1.min(max_x);
            let y0 = by0.max(min_y);
            let y1 = by1.min(max_y);

            for y in y0..=y1 {
                let py = y as f32 + 0.5;
                for x in x0..=x1 {
                    let px = x as f32 + 0.5;
                    let p = Pos2::new(px, py);
                    let w0 = edge(v1.pos, v2.pos, p) * inv_area;
                    let w1 = edge(v2.pos, v0.pos, p) * inv_area;
                    let w2 = edge(v0.pos, v1.pos, p) * inv_area;
                    if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                        continue;
                    }
                    let r = w0 * v0.color.r() as f32
                        + w1 * v1.color.r() as f32
                        + w2 * v2.color.r() as f32;
                    let g = w0 * v0.color.g() as f32
                        + w1 * v1.color.g() as f32
                        + w2 * v2.color.g() as f32;
                    let b = w0 * v0.color.b() as f32
                        + w1 * v1.color.b() as f32
                        + w2 * v2.color.b() as f32;
                    let a = w0 * v0.color.a() as f32
                        + w1 * v1.color.a() as f32
                        + w2 * v2.color.a() as f32;

                    let (sr, sg, sb, sa) = if let Some(t) = tex {
                        let u = (w0 * v0.uv.x + w1 * v1.uv.x + w2 * v2.uv.x).clamp(0.0, 1.0);
                        let v = (w0 * v0.uv.y + w1 * v1.uv.y + w2 * v2.uv.y).clamp(0.0, 1.0);
                        let tx = ((u * t.w as f32) as usize).min(t.w.saturating_sub(1));
                        let ty = ((v * t.h as f32) as usize).min(t.h.saturating_sub(1));
                        let ti = (ty * t.w + tx) * 4;
                        (
                            (r * t.rgba[ti] as f32 / 255.0).clamp(0.0, 255.0),
                            (g * t.rgba[ti + 1] as f32 / 255.0).clamp(0.0, 255.0),
                            (b * t.rgba[ti + 2] as f32 / 255.0).clamp(0.0, 255.0),
                            (a * t.rgba[ti + 3] as f32 / 255.0).clamp(0.0, 255.0),
                        )
                    } else {
                        (r, g, b, a)
                    };

                    let di = (y as usize * W + x as usize) * 4;
                    let inv_a = 1.0 - (sa / 255.0);
                    fb[di] = (sr + fb[di] as f32 * inv_a).clamp(0.0, 255.0) as u8;
                    fb[di + 1] = (sg + fb[di + 1] as f32 * inv_a).clamp(0.0, 255.0) as u8;
                    fb[di + 2] = (sb + fb[di + 2] as f32 * inv_a).clamp(0.0, 255.0) as u8;
                    fb[di + 3] = 255;
                }
            }
        }
    }
}

#[inline]
fn edge(a: Pos2, b: Pos2, c: Pos2) -> f32 {
    (c.x - a.x) * (b.y - a.y) - (c.y - a.y) * (b.x - a.x)
}

/// Pure-math Hangzhou ink-mist game viewport backdrop for crisp visual snapshots.
fn procedural_hangzhou_backdrop() -> Vec<u8> {
    let mut fb = vec![0u8; W * H * 4];
    for y in 0..H {
        let fy = y as f32 / H as f32;
        let base_r = (11.0 + fy * 14.0) as f32;
        let base_g = (22.0 + fy * 22.0) as f32;
        let base_b = (30.0 + fy * 20.0) as f32;
        for x in 0..W {
            let fx = x as f32;
            let m1 = 350.0 - ((fx * 0.008).sin() * 44.0 + (fx * 0.021).cos() * 18.0);
            let m2 = 435.0 - ((fx * 0.006 + 1.7).sin() * 34.0 + (fx * 0.017).cos() * 12.0);
            let mut r = base_r;
            let mut g = base_g;
            let mut b = base_b;
            if y as f32 > m1 {
                r *= 0.78;
                g *= 0.88;
                b *= 0.90;
            }
            if y as f32 > m2 {
                r *= 0.72;
                g *= 0.80;
                b *= 0.82;
            }
            // Subtle isometric courtyard stone lines
            if ((x + y * 2) % 64 == 0 || (x + 1200 - y * 2) % 64 == 0) && y > 18 && y < 535 {
                r += 6.0;
                g += 8.0;
                b += 7.0;
            }
            let i = (y * W + x) * 4;
            fb[i] = r.clamp(0.0, 255.0) as u8;
            fb[i + 1] = g.clamp(0.0, 255.0) as u8;
            fb[i + 2] = b.clamp(0.0, 255.0) as u8;
            fb[i + 3] = 255;
        }
    }
    fb
}

fn draw_cursor_overlay(fb: &mut [u8], pos: Pos2, clicking: bool) {
    let cx = pos.x.round() as i32;
    let cy = pos.y.round() as i32;
    if clicking {
        for dy in -14..=14 {
            for dx in -14..=14 {
                let d2 = dx * dx + dy * dy;
                if (81..=144).contains(&d2) {
                    put_px(fb, cx + dx, cy + dy, [248, 221, 155, 220]);
                }
            }
        }
    }
    // Crisp white/gold pointer triangle
    for dy in 0..14 {
        for dx in 0..=(dy * 7 / 10) {
            let border = dx == 0 || dx == dy * 7 / 10 || dy == 13;
            let col = if border { [24, 18, 10, 255] } else { [250, 246, 232, 255] };
            put_px(fb, cx + dx, cy + dy, col);
        }
    }
}

fn put_px(fb: &mut [u8], x: i32, y: i32, rgba: [u8; 4]) {
    if x < 0 || y < 0 || x >= W as i32 || y >= H as i32 {
        return;
    }
    let i = (y as usize * W + x as usize) * 4;
    let a = rgba[3] as f32 / 255.0;
    fb[i] = (rgba[0] as f32 * a + fb[i] as f32 * (1.0 - a)) as u8;
    fb[i + 1] = (rgba[1] as f32 * a + fb[i + 1] as f32 * (1.0 - a)) as u8;
    fb[i + 2] = (rgba[2] as f32 * a + fb[i + 2] as f32 * (1.0 - a)) as u8;
    fb[i + 3] = 255;
}

pub(crate) fn save_png(path: &Path, fb: &[u8]) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create png parent");
    }
    let file = std::fs::File::create(path).expect("create png");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), W as u32, H as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().expect("png header");
    writer.write_image_data(fb).expect("png data");
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

// ─────────────────────────────────────────────────────────────────────────────
// Rich Realistic Game Fixture (Real XLQY2 Rewards, Commissions, Quests)
// ─────────────────────────────────────────────────────────────────────────────

pub(super) fn demo_fixture() -> (UiModel, WorldSnapshot) {
    let mut model = UiModel::default();
    model.activity_hub.clock_override = Some((19, 15, false));
    model.activity_hub.welfare = Some(WelfareStatus {
        points: 65,
        points_cap: 100,
        chests: vec![
            WelfareChest {
                tier: 0,
                points_required: 20,
                claimed: true,
                claimable: false,
                contents: "铜钱×20000、元神×20".into(),
            },
            WelfareChest {
                tier: 1,
                points_required: 40,
                claimed: true,
                claimable: false,
                contents: "强化宝石×1".into(),
            },
            WelfareChest {
                tier: 2,
                points_required: 60,
                claimed: false,
                claimable: true,
                contents: "幸运符×1、洗练石×1".into(),
            },
            WelfareChest {
                tier: 3,
                points_required: 80,
                claimed: false,
                claimable: false,
                contents: "强化宝石×2、元宝×20".into(),
            },
            WelfareChest {
                tier: 4,
                points_required: 100,
                claimed: false,
                claimable: false,
                contents: "神器碎片×1、洗练石×2".into(),
            },
        ],
        account_claimers: 1,
        account_claimers_max: 2,
        account_slot_held: true,
        sign_month: 202611,
        sign_month_days: 30,
        sign_mask: 0b0000_0000_0000_1111_1111_1011_1111_1111, // 19 signed days
        signed_today: false,
        sign_today: 21,
        sign_daily_contents: "铜钱×10000、元神×10".into(),
        sign_milestones: vec![
            WelfareMilestone {
                days: 7,
                reached: true,
                contents: "元宝×30、强化宝石×2".into(),
            },
            WelfareMilestone {
                days: 14,
                reached: true,
                contents: "元宝×50、洗练石×2".into(),
            },
            WelfareMilestone {
                days: 21,
                reached: false,
                contents: "元宝×80、强化宝石×3".into(),
            },
            WelfareMilestone {
                days: 28,
                reached: false,
                contents: "元宝×120、神器碎片×1".into(),
            },
        ],
        week_item_gold: 140,
        week_item_gold_cap: 500,
        week_points: 320,
        weekly_chests: vec![
            WelfareWeeklyChest {
                tier: 0,
                points_required: 300,
                claimed: false,
                claimable: true,
                contents: "元宝×30、强化宝石×2".into(),
            },
            WelfareWeeklyChest {
                tier: 1,
                points_required: 500,
                claimed: false,
                claimable: false,
                contents: "元宝×50、洗练石×2".into(),
            },
            WelfareWeeklyChest {
                tier: 2,
                points_required: 700,
                claimed: false,
                claimable: false,
                contents: "元宝×80、神器碎片×1".into(),
            },
        ],
        season_active: true,
        season_id: 1,
        season_name: "第一赛季".into(),
        season_points: 1245,
        season_level: 12,
        season_level_max: 50,
        season_points_per_level: 100,
        season_levels: vec![
            WelfareSeasonLevel {
                level: 11,
                points_required: 1100,
                claimed: false,
                claimable: true,
                major: false,
                contents: "强化宝石×1".into(),
            },
            WelfareSeasonLevel {
                level: 12,
                points_required: 1200,
                claimed: false,
                claimable: true,
                major: false,
                contents: "洗练石×1".into(),
            },
        ],
        achievements: vec![
            WelfareAchievement {
                id: "tower_20".into(),
                name: "初登通天".into(),
                category: "副本".into(),
                description: "通天塔达到20层".into(),
                progress: 20,
                target: 20,
                achieved: true,
                claimed: false,
                contents: "元宝×40、洗练石×2".into(),
            },
            WelfareAchievement {
                id: "cycle_100".into(),
                name: "勤修苦练".into(),
                category: "日常".into(),
                description: "累计完成100次循环任务".into(),
                progress: 64,
                target: 100,
                achieved: false,
                claimed: false,
                contents: "元神×200".into(),
            },
        ],
        ..WelfareStatus::default()
    });
    model.assistant.tasks.afk = Some(AfkStatus {
        cycle_done_today: 4,
        cycle_max: 10,
        offline_enabled: true,
        commissions: vec![
            AfkCommission {
                kind: 0,
                target: "毒蟾蜍".into(),
                map: "太湖".into(),
                required: 40,
                progress: 26,
                accepted: true,
                completed: false,
                reward: "元神×60、铜钱×20000".into(),
            },
            AfkCommission {
                kind: 0,
                target: "竹叶青".into(),
                map: "武夷山".into(),
                required: 40,
                progress: 0,
                accepted: false,
                completed: false,
                reward: "元神×60、铜钱×20000".into(),
            },
            AfkCommission {
                kind: 1,
                target: "三级药草".into(),
                map: "太湖".into(),
                required: 10,
                progress: 10,
                accepted: true,
                completed: true,
                reward: "元神×60、铜钱×20000".into(),
            },
        ],
        ..AfkStatus::default()
    });
    let mut world = WorldSnapshot::default();
    world.char.name = "青云剑客".into();
    world.char.level = 68;
    world.quests = vec![
        Quest {
            id: "main/hangzhou_intro".into(),
            title: "杭州城奇遇".into(),
            status: "进行中".into(),
            activity: false,
            ..Quest::default()
        },
        Quest {
            id: "activity:daily/tower".into(),
            revision: 9,
            title: "通天塔挑战".into(),
            status: "进行中".into(),
            location: "杭州城".into(),
            reward_text: "元神×30、铜钱×10000".into(),
            activity: true,
            objectives: vec![QuestObj {
                kind: "scripted".into(),
                target: "通天塔".into(),
                progress: 0,
                required: 1,
                complete: false,
            }],
            ..Quest::default()
        },
        Quest {
            id: "activity:daily/beast_valley".into(),
            revision: 10,
            title: "灵兽谷试炼".into(),
            status: "已完成".into(),
            location: "天乾".into(),
            reward_text: "元神×30、铜钱×10000".into(),
            activity: true,
            objectives: vec![QuestObj {
                kind: "scripted".into(),
                target: "灵兽谷".into(),
                progress: 1,
                required: 1,
                complete: true,
            }],
            ..Quest::default()
        },
    ];
    (model, world)
}

/// Paint the real HUD shortcuts + floating daily tracker + procedural minimap
/// frame + optional ActivityHub modal for DSL tests and review GIF recording.
pub(super) fn draw_full_demo_scene(
    ctx: &egui::Context,
    plane: SourcePlane,
    model: &UiModel,
    world: &WorldSnapshot,
    now: f64,
    events: &mut Vec<UiEvent>,
    trace: &mut UiRenderTree,
) {
    let mut interactive = Vec::new();
    let mut frame = ScreenFrame::new(plane, &mut interactive, events, trace);
    let view = build_view(model, world);
    let b = badges(model, world);
    let tracker = project_tracker(model, world);

    egui::Area::new("xlqy.demo.hud".into())
        .order(egui::Order::Background)
        .interactable(false)
        .fixed_pos(plane.origin)
        .show(ctx, |ui| {
            ui.set_min_size(plane.rect.size());
            // Top bar chrome (800x18) — sleek iOS dark translucent status bar
            let top_r = frame.rect(0.0, 0.0, 800.0, 18.0);
            super::fx::paint_glass_surface(
                ui.painter(),
                top_r,
                0.0,
                theme::SHEET_BG,
                theme::SEPARATOR,
                Color32::TRANSPARENT,
                0.8,
            );
            ui.painter().text(
                egui::pos2(10.0, 9.0),
                egui::Align2::LEFT_CENTER,
                "仙侣奇缘 II · 杭州城 (142, 88)",
                egui::FontId::proportional(10.5),
                theme::LABEL,
            );
            ui.painter().text(
                egui::pos2(790.0, 9.0),
                egui::Align2::RIGHT_CENTER,
                format!("青云剑客 Lv.68   今日活跃 {}/{}", b.daily_points, b.daily_points_cap),
                egui::FontId::proportional(10.5),
                theme::LABEL_2,
            );

            // Procedural minimap frame at (640, 17, 160, 120) — Apple Maps dark widget style
            let mm = frame.rect(640.0, 17.0, 160.0, 120.0);
            super::fx::paint_drop_shadow(ui.painter(), mm, 12.0, 5.0);
            super::fx::paint_glass_surface(
                ui.painter(),
                mm,
                12.0,
                theme::SHEET_BG,
                theme::GLASS_EDGE,
                theme::GLASS_SPECULAR,
                1.0,
            );
            let inner = mm.shrink(4.0);
            ui.painter().rect_filled(inner, 9.0, Color32::from_rgb(18, 30, 42));
            // West Lake canal + avenues inside minimap
            ui.painter().rect_filled(
                Rect::from_min_size(inner.min, egui::vec2(32.0, inner.height())),
                6.0,
                Color32::from_rgb(20, 62, 84),
            );
            ui.painter().line_segment(
                [egui::pos2(inner.left() + 34.0, inner.center().y), egui::pos2(inner.right(), inner.center().y)],
                egui::Stroke::new(3.0, theme::rgba(255, 255, 255, 36)),
            );
            ui.painter().line_segment(
                [egui::pos2(inner.left() + 86.0, inner.top()), egui::pos2(inner.left() + 86.0, inner.bottom())],
                egui::Stroke::new(3.0, theme::rgba(255, 255, 255, 36)),
            );
            super::fx::paint_live_dot(ui.painter(), inner.center(), 3.0, now);
            ui.painter().text(
                egui::pos2(inner.left() + 6.0, inner.top() + 9.0),
                egui::Align2::LEFT_CENTER,
                "杭州城",
                egui::FontId::proportional(9.5),
                theme::LABEL,
            );

            // Real production minimap-adjacent 6 activity shortcuts!
            activity_shortcuts::draw(ui, &mut frame, 640.0, &b, now);
            // Real production standalone floating Daily Mini-Tracker!
            daily_tracker::draw(ui, &mut frame, daily_tracker::top(true, Some(120.0), 0), &tracker, now);
        });

    if let Some(hub) = view.activity_hub.as_ref() {
        super::draw(ctx, plane, hub, now, &mut interactive, events, trace);
    }
}

pub(super) fn center_of(trace: &UiRenderTree, id: &str) -> Pos2 {
    let node = trace
        .nodes
        .iter()
        .find(|n| n.id == id)
        .unwrap_or_else(|| panic!("node {id} not found in trace"));
    let r = node.rect.as_ref().expect("node rect");
    Pos2::new(
        (r.x as f32 + r.width as f32 * 0.5) / 100.0,
        (r.y as f32 + r.height as f32 * 0.5) / 100.0,
    )
}

pub(super) fn click_node(
    renderer: &mut EguiSoftwareRenderer,
    model: &UiModel,
    world: &WorldSnapshot,
    id: &str,
) -> (Pos2, Vec<UiEvent>) {
    let (_, trace, _) = renderer.render_frame(Vec::new(), None, |ctx, plane, ev, tr| {
        draw_full_demo_scene(ctx, plane, model, world, 1.25, ev, tr);
    });
    let pos = center_of(&trace, id);
    let _ = renderer.render_frame(
        vec![egui::Event::PointerMoved(pos)],
        Some((pos, false)),
        |ctx, plane, ev, tr| draw_full_demo_scene(ctx, plane, model, world, 1.25, ev, tr),
    );
    let mut emitted = Vec::new();
    for pressed in [true, false] {
        let (_, _, ev) = renderer.render_frame(
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            }],
            Some((pos, pressed)),
            |ctx, plane, ev, tr| draw_full_demo_scene(ctx, plane, model, world, 1.25, ev, tr),
        );
        emitted.extend(ev);
    }
    (pos, emitted)
}

pub(super) fn rect_of(trace: &UiRenderTree, id: &str) -> Option<(f32, f32, f32, f32)> {
    let node = trace.nodes.iter().find(|n| n.id == id)?;
    let r = node.rect.as_ref()?;
    Some((
        r.x as f32 / 100.0,
        r.y as f32 / 100.0,
        r.width as f32 / 100.0,
        r.height as f32 / 100.0,
    ))
}

fn rects_overlap(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

pub(super) fn assert_no_hud_overlaps(trace: &UiRenderTree, label: &str) {
    let minimap = (640.0_f32, 17.0, 160.0, 120.0);
    let top_bar = (0.0_f32, 0.0, 800.0, 18.0);
    let bottom_hud = (0.0_f32, 535.0, 800.0, 65.0);
    let shortcuts = rect_of(trace, "hud.activity-shortcuts").expect("shortcuts rect");
    let tracker = rect_of(trace, "hud.daily-tracker").expect("tracker rect");

    let mut named = vec![
        ("minimap", minimap),
        ("top_bar", top_bar),
        ("bottom_hud", bottom_hud),
        ("hud.activity-shortcuts", shortcuts),
        ("hud.daily-tracker", tracker),
    ];
    if let Some(hub) = rect_of(trace, "window.ActivityHub") {
        named.push(("window.ActivityHub", hub));
    }
    for i in 0..named.len() {
        for j in (i + 1)..named.len() {
            if matches!((named[i].0, named[j].0), ("minimap", "top_bar") | ("top_bar", "minimap")) {
                continue;
            }
            assert!(
                !rects_overlap(named[i].1, named[j].1),
                "{label}: {:?} ({:?}) overlaps {:?} ({:?})",
                named[i].0,
                named[i].1,
                named[j].0,
                named[j].1,
            );
        }
    }
}

/// Visual sanity check: confirms `now`-driven micro-animations & Dynamic Island
/// toast genuinely update rendered pixels (review evidence; DSL tests in
/// `dsl_tests.rs` own semantic & structural pass/fail contracts).
#[test]
fn review_evidence_live_fx_animations_and_toast_update_pixels_over_time() {
    let mut renderer = EguiSoftwareRenderer::new();
    let (mut model, world) = demo_fixture();
    reduce(&mut model, UiEvent::ActivityShortcut(ActivityShortcut::Daily));

    for _ in 0..2 {
        let _ = renderer.render_frame(Vec::new(), None, |ctx, plane, ev, tr| {
            draw_full_demo_scene(ctx, plane, &model, &world, 0.2, ev, tr);
        });
    }
    let (fb_t1, trace, _) = renderer.render_frame(Vec::new(), None, |ctx, plane, ev, tr| {
        draw_full_demo_scene(ctx, plane, &model, &world, 0.2, ev, tr);
    });
    let (fb_t2, _, _) = renderer.render_frame(Vec::new(), None, |ctx, plane, ev, tr| {
        draw_full_demo_scene(ctx, plane, &model, &world, 0.9, ev, tr);
    });
    assert_ne!(fnv1a64(&fb_t1), fnv1a64(&fb_t2), "ambient FX must animate with `now`");

    let p_chest = center_of(&trace, "activity-hub.daily.chest.2");
    super::trigger_burst(&renderer.ctx, p_chest, 1.0, false, "已领60点宝箱！");
    let (fb_b1, _, _) = renderer.render_frame(Vec::new(), None, |ctx, plane, ev, tr| {
        draw_full_demo_scene(ctx, plane, &model, &world, 1.08, ev, tr);
    });
    let (fb_b2, _, _) = renderer.render_frame(Vec::new(), None, |ctx, plane, ev, tr| {
        draw_full_demo_scene(ctx, plane, &model, &world, 1.32, ev, tr);
    });
    assert_ne!(fnv1a64(&fb_b1), fnv1a64(&fb_b2), "Dynamic Island toast must animate");

    if let Ok(dir) = std::env::var("XLQY_PREVIEW_OUT_DIR") {
        let out = PathBuf::from(dir);
        save_png(&out.join("preview_activity_hub_daily.png"), &fb_t1);
        reduce(&mut model, UiEvent::ActivityHub(ActivityHubEvent::SelectTab(ActivityTab::Dungeon)));
        for _ in 0..2 {
            let _ = renderer.render_frame(Vec::new(), None, |ctx, plane, ev, tr| {
                draw_full_demo_scene(ctx, plane, &model, &world, 2.2, ev, tr);
            });
        }
        let (fb_d, _, _) = renderer.render_frame(Vec::new(), None, |ctx, plane, ev, tr| {
            draw_full_demo_scene(ctx, plane, &model, &world, 2.5, ev, tr);
        });
        save_png(&out.join("preview_activity_hub_dungeon.png"), &fb_d);
    }
}

/// Deterministic animated demo frame exporter (~68 smooth live-FX frames).
#[test]
fn export_demo_gif_frames() {
    let Ok(out_dir) = std::env::var("XLQY_EXPORT_GIF_DIR") else {
        return;
    };
    let out = PathBuf::from(out_dir);
    let mut renderer = EguiSoftwareRenderer::new();
    let (mut model, mut world) = demo_fixture();
    let mut idx = 0usize;
    let mut now = 0.0_f64;

    let mut snap = |renderer: &mut EguiSoftwareRenderer,
                    model: &UiModel,
                    world: &WorldSnapshot,
                    t: f64,
                    cursor: Option<(Pos2, bool)>| {
        let input = cursor
            .map(|(p, _)| vec![egui::Event::PointerMoved(p)])
            .unwrap_or_default();
        let _ = renderer.render_frame(input.clone(), cursor, |ctx, plane, ev, tr| {
            draw_full_demo_scene(ctx, plane, model, world, t, ev, tr);
        });
        let (fb, trace, _) = renderer.render_frame(input, cursor, |ctx, plane, ev, tr| {
            draw_full_demo_scene(ctx, plane, model, world, t, ev, tr);
        });
        save_png(&out.join(format!("frame_{idx:03}.png")), &fb);
        idx += 1;
        trace
    };

    // Warm fonts & layout before frame 0
    for _ in 0..2 {
        let _ = renderer.render_frame(Vec::new(), None, |ctx, plane, ev, tr| {
            draw_full_demo_scene(ctx, plane, &model, &world, now, ev, tr);
        });
    }

    // 1. Idle HUD animated loop (6 frames: sonar red-dots, orbiting jade ring spark, shimmer!)
    let mut t_last = UiRenderTree::default();
    for _ in 0..6 {
        t_last = snap(&mut renderer, &model, &world, now, None);
        now += 0.14;
    }

    // 2. Smooth cursor glide onto "每日" shortcut & click
    let p_daily = center_of(&t_last, "hud.activity-shortcuts.daily");
    let p_start = Pos2::new(500.0, 120.0);
    for step in 1..=3 {
        let f = step as f32 / 3.0;
        let p = Pos2::new(p_start.x + (p_daily.x - p_start.x) * f, p_start.y + (p_daily.y - p_start.y) * f);
        snap(&mut renderer, &model, &world, now, Some((p, false)));
        now += 0.12;
    }
    snap(&mut renderer, &model, &world, now, Some((p_daily, true)));
    now += 0.12;

    // 3. Open standalone ActivityHub on "今日日常" (smooth ambient motes, cloud waves, rotating Bagua!)
    reduce(&mut model, UiEvent::ActivityShortcut(ActivityShortcut::Daily));
    for _ in 0..5 {
        t_last = snap(&mut renderer, &model, &world, now, Some((p_daily, false)));
        now += 0.14;
    }

    // 4. Glide to pulsing 60点 treasure chest & CLAIM -> explosive golden particle burst + floating toast!
    let p_chest = center_of(&t_last, "activity-hub.daily.chest.2");
    for step in 1..=2 {
        let f = step as f32 / 2.0;
        let p = Pos2::new(p_daily.x + (p_chest.x - p_daily.x) * f, p_daily.y + (p_chest.y - p_daily.y) * f);
        snap(&mut renderer, &model, &world, now, Some((p, false)));
        now += 0.12;
    }
    super::trigger_burst(&renderer.ctx, p_chest, now, false, "已领60点宝箱！洗练石×1");
    if let Some(w) = model.activity_hub.welfare.as_mut() {
        w.chests[2].claimed = true;
        w.chests[2].claimable = false;
    }
    model.activity_hub.notice = "已领60点宝箱".into();
    snap(&mut renderer, &model, &world, now + 0.04, Some((p_chest, true)));
    for _ in 0..8 {
        now += 0.12;
        t_last = snap(&mut renderer, &model, &world, now, Some((p_chest, false)));
    }

    // 5. Server pushes while the player hunts: smooth live progress bar tick
    //    26->30->35->40/40 & 活跃度 65->75->85!
    let p_auto = p_chest;
    for (prog, pts) in [(30u16, 65u16), (34, 65), (38, 70), (40, 75), (40, 80), (40, 85)] {
        now += 0.14;
        if let Some(afk) = model.assistant.tasks.afk.as_mut() {
            afk.commissions[0].progress = prog;
            if prog >= 40 {
                afk.commissions[0].completed = true;
                afk.commissions[1].accepted = true;
                afk.commissions[1].progress = (afk.commissions[1].progress + 6).min(18);
            }
        }
        if let Some(w) = model.activity_hub.welfare.as_mut() {
            w.points = pts;
            w.week_points = 320 + u32::from(pts.saturating_sub(65));
            if pts >= 80 {
                w.chests[3].claimable = true;
            }
        }
        if prog == 40 && pts == 75 {
            let p_done = center_of(&t_last, "activity-hub.daily.chest.3");
            super::trigger_burst(&renderer.ctx, p_done, now, false, "毒蟾蜍委托完成！活跃+20");
            model.activity_hub.notice = "毒蟾蜍委托完成".into();
        }
        t_last = snap(&mut renderer, &model, &world, now, Some((p_auto, false)));
    }
    for _ in 0..3 {
        now += 0.14;
        t_last = snap(&mut renderer, &model, &world, now, Some((p_auto, false)));
    }

    // 6. Switch to "福利签到" -> smooth spring-sliding Segmented Control thumb + click "立即签到"!
    let p_welf = center_of(&t_last, "activity-hub.tab.welfare");
    snap(&mut renderer, &model, &world, now, Some((p_welf, true)));
    now += 0.06;
    reduce(&mut model, UiEvent::ActivityHub(ActivityHubEvent::SelectTab(ActivityTab::Welfare)));
    for dt in [0.06, 0.07, 0.08, 0.14] {
        t_last = snap(&mut renderer, &model, &world, now, Some((p_welf, false)));
        now += dt;
    }
    let p_sign = center_of(&t_last, "activity-hub.welfare.sign-in");
    super::trigger_burst(&renderer.ctx, p_sign, now, true, "今日签到成功 · 铜钱+10000");
    if let Some(w) = model.activity_hub.welfare.as_mut() {
        w.signed_today = true;
        w.sign_mask |= 1u32 << 20;
    }
    model.activity_hub.notice = "今日签到成功".into();
    snap(&mut renderer, &model, &world, now + 0.05, Some((p_sign, true)));
    for _ in 0..6 {
        now += 0.12;
        t_last = snap(&mut renderer, &model, &world, now, Some((p_sign, false)));
    }

    // 7. Switch to "周常赛季" -> spring slide + claim 300点周宝箱 -> Dynamic Island toast!
    let p_week = center_of(&t_last, "activity-hub.tab.weekly");
    snap(&mut renderer, &model, &world, now, Some((p_week, true)));
    now += 0.06;
    reduce(&mut model, UiEvent::ActivityHub(ActivityHubEvent::SelectTab(ActivityTab::Weekly)));
    for dt in [0.06, 0.07, 0.08, 0.14] {
        t_last = snap(&mut renderer, &model, &world, now, Some((p_week, false)));
        now += dt;
    }
    let p_wc = center_of(&t_last, "activity-hub.weekly.chest.0");
    super::trigger_burst(&renderer.ctx, p_wc, now, false, "周宝箱已领 · 元宝+30");
    if let Some(w) = model.activity_hub.welfare.as_mut() {
        w.weekly_chests[0].claimed = true;
        w.weekly_chests[0].claimable = false;
        w.week_item_gold = 170;
    }
    model.activity_hub.notice = "周宝箱+30元宝".into();
    snap(&mut renderer, &model, &world, now + 0.05, Some((p_wc, true)));
    for _ in 0..6 {
        now += 0.12;
        t_last = snap(&mut renderer, &model, &world, now, Some((p_wc, false)));
    }

    // 8. Switch to "试炼副本" -> spring slide + select 噩梦 difficulty in mini segmented control
    let p_dung = center_of(&t_last, "activity-hub.tab.dungeon");
    snap(&mut renderer, &model, &world, now, Some((p_dung, true)));
    now += 0.06;
    reduce(&mut model, UiEvent::ActivityHub(ActivityHubEvent::SelectTab(ActivityTab::Dungeon)));
    for dt in [0.06, 0.07, 0.08, 0.14] {
        t_last = snap(&mut renderer, &model, &world, now, Some((p_dung, false)));
        now += dt;
    }
    let p_nm = center_of(&t_last, "activity-hub.dungeon.trial.0.diff.2");
    reduce(
        &mut model,
        UiEvent::ActivityHub(ActivityHubEvent::SelectTrialDifficulty {
            trial_index: 0,
            difficulty: 2,
        }),
    );
    for _ in 0..3 {
        t_last = snap(&mut renderer, &model, &world, now, Some((p_nm, false)));
        now += 0.14;
    }

    // 9. Switch to "活动日历" -> spring slide + Apple Calendar schedule
    let p_cal = center_of(&t_last, "activity-hub.tab.calendar");
    snap(&mut renderer, &model, &world, now, Some((p_cal, true)));
    now += 0.06;
    reduce(&mut model, UiEvent::ActivityHub(ActivityHubEvent::SelectTab(ActivityTab::Calendar)));
    for dt in [0.06, 0.07, 0.08, 0.14, 0.14, 0.14] {
        t_last = snap(&mut renderer, &model, &world, now, Some((p_cal, false)));
        now += dt;
    }

    // 10. Close Hub -> return to live updated HUD (活跃 85/100, 挂机中 shimmering!)
    let p_close = center_of(&t_last, "activity-hub.close");
    snap(&mut renderer, &model, &world, now, Some((p_close, true)));
    now += 0.12;
    reduce(&mut model, UiEvent::ActivityHub(ActivityHubEvent::Close));
    world.quests[1].objectives[0].progress = 1;
    world.quests[1].objectives[0].complete = true;
    world.quests[1].status = "已完成".into();
    for _ in 0..6 {
        snap(&mut renderer, &model, &world, now, None);
        now += 0.14;
    }
    assert!(idx >= 60);
}
