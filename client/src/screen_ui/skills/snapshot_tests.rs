//! Structural, interaction, locale, and visual snapshot tests for the 法术技能
//! window (`KmMySkill`).
//!
//! Covers every profession (`释家`, `道家`, `儒家`) and all four tabs (`0..=3`)
//! against the real shipped `data/skills/` catalogue and `assets/skills/manifest.json`
//! layout through the full `WorldSnapshot -> build_view -> skills::draw` pipeline
//! rendered by `EguiSoftwareRenderer` (no GPU, no browser):
//!
//! 1. **Completeness & geometry**: every player skill in `data/skills/` renders
//!    inside `window.Skill`, with zero overlapping icons/controls, a `"Loaded"`
//!    PNG texture, and non-blank rendered pixels.
//! 2. **Golden layout snapshot**: locks the exact 5x7 skill grid and pixel
//!    coordinates of all 10 tabs in `snapshots/skill_panel_layout.snap`
//!    (regenerate with `XLQY_UPDATE_SKILL_SNAPSHOTS=1`).
//! 3. **Hit-test reachability**: clicking the centre of every skill icon emits
//!    the event for *that* skill (catches z-order occlusion such as the historical
//!    `道家/剑术/015` 万仞穿心 vs `道家/剑术/016` 上善若水 `(90, 318)` collision).
//! 4. **Locale parity**: `Locale::ZhCn` and `Locale::En` render the exact same
//!    skill IDs and coordinates on every profession tab.
//! 5. **Optional PNG snapshot export**: set `XLQY_SKILLS_SNAPSHOT_DIR` to dump
//!    real pixel-rasterized PNGs of every tab for human visual inspection.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bevy_egui::egui::{self, Pos2};
use xlqy_core::i18n::{with_ui_locale, Locale};
use xlqy_core::{
    build_view, reduce, SkillDef, SkillEntry, UiEvent, UiModel, WindowId, WorldSnapshot,
};
use xlqy_testkit::{UiNodeKind, UiRenderTree};

use super::view::WINDOW;
use crate::screen_ui::activity_hub::snapshot_tests::{save_png, EguiSoftwareRenderer};
use crate::screen_ui::assets::ScreenAssets;

const PROFESSIONS: [(&str, &str, [&str; 4]); 3] = [
    ("释家", "buddhist", ["武道", "禅宗", "密宗", "生活"]),
    ("道家", "taoist", ["咒术", "符术", "剑术", "生活"]),
    ("儒家", "scholar", ["火系", "电系", "冰系", "生活"]),
];

struct LocalAssetsBytesLoader {
    assets_root: PathBuf,
}

impl egui::load::BytesLoader for LocalAssetsBytesLoader {
    fn id(&self) -> &str {
        "skills_snapshot_tests::LocalAssetsBytesLoader"
    }

    fn load(&self, _ctx: &egui::Context, uri: &str) -> egui::load::BytesLoadResult {
        let Some(rel) = uri
            .strip_prefix("xlqy://static/assets/")
            .or_else(|| uri.strip_prefix("/assets/"))
            .or_else(|| uri.strip_prefix("assets/"))
        else {
            return Err(egui::load::LoadError::NotSupported);
        };
        let bytes = std::fs::read(self.assets_root.join(rel))
            .map_err(|err| egui::load::LoadError::Loading(err.to_string()))?;
        Ok(egui::load::BytesPoll::Ready {
            size: None,
            bytes: egui::load::Bytes::Shared(bytes.into()),
            mime: Some("image/png".into()),
        })
    }

    fn forget(&self, _uri: &str) {}
    fn forget_all(&self) {}
    fn byte_size(&self) -> usize {
        0
    }
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("client crate lives under repo root")
        .to_path_buf()
}

fn make_renderer() -> EguiSoftwareRenderer {
    let renderer = EguiSoftwareRenderer::new();
    egui_extras::install_image_loaders(&renderer.ctx);
    crate::screen_ui::local_images::install(&renderer.ctx);
    renderer.ctx.add_bytes_loader(Arc::new(LocalAssetsBytesLoader {
        assets_root: repo_root().join("assets"),
    }));
    renderer
}

/// Load all 166 player-learnable skills directly from `data/skills/{释家,道家,儒家,生活}`
/// sorted by canonical `skill_id`, mirroring `server/crates/server/src/snapshot.rs`.
fn load_player_skill_defs() -> Vec<SkillDef> {
    let skills_root = repo_root().join("data/skills");
    let mut defs = Vec::new();
    for dir_name in ["释家", "道家", "儒家", "生活"] {
        let dir = skills_root.join(dir_name);
        let mut stack = vec![dir];
        while let Some(cur) = stack.pop() {
            for entry in std::fs::read_dir(&cur).expect("read data/skills subdir") {
                let path = entry.expect("dir entry").path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().and_then(|ext| ext.to_str()) == Some("json") {
                    let raw = std::fs::read_to_string(&path).expect("read skill json");
                    let value: serde_json::Value =
                        serde_json::from_str(&raw).expect("parse skill json");
                    let Some(id) = value["id"].as_str() else {
                        continue;
                    };
                    let kind = value["kind"].as_i64().unwrap_or(0);
                    let page = if (1..=4).contains(&kind) { kind - 1 } else { -1 };
                    defs.push(SkillDef {
                        skill_id: id.to_owned(),
                        name: value["name"].as_str().unwrap_or("").to_owned(),
                        page,
                        func: value["func_name"].as_str().unwrap_or("ATTACK").to_owned(),
                        max_level: value["max_level"].as_i64().unwrap_or(10),
                        unlock_req_level: value["unlock"]["req_level"].as_i64().unwrap_or(0),
                        unlock_req_numen: value["unlock"]["req_numen"].as_i64().unwrap_or(0),
                        req_profession: value["req_profession"].as_str().unwrap_or("").to_owned(),
                        description: value["description"].as_str().unwrap_or("").to_owned(),
                        wu_xing: value["wu_xing"].as_str().unwrap_or("").to_owned(),
                        ..Default::default()
                    });
                }
            }
        }
    }
    defs.sort_unstable_by(|a, b| a.skill_id.cmp(&b.skill_id));
    defs
}

/// Build a `WorldSnapshot` for `profession` with every player skill learned at level 1.
fn world_for(profession: &str, defs: &[SkillDef], all_learned: bool) -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.name = "技能快照测试".into();
    world.char.prof = profession.to_owned();
    world.char.level = 99;
    world.char.fight_pts = 50;
    world.char.live_pts = 20;
    world.skill_defs = Arc::new(defs.to_vec());
    if all_learned {
        let prefix = format!("{profession}/");
        world.skills = defs
            .iter()
            .filter(|d| d.page == 3 || d.skill_id.starts_with(&prefix))
            .map(|d| SkillEntry {
                skill_id: d.skill_id.clone(),
                name: d.name.clone(),
                level: 1,
                cooldown: 0,
                exp: 0,
            })
            .collect();
    }
    world
}

fn open_skill_model(tab: u8) -> UiModel {
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::OpenWindow(WindowId::Skill));
    reduce(&mut model, UiEvent::SkillPage(tab));
    model
}

fn render_skill_window(
    renderer: &mut EguiSoftwareRenderer,
    assets: &ScreenAssets,
    model: &UiModel,
    world: &WorldSnapshot,
    input: Vec<egui::Event>,
) -> (Vec<u8>, UiRenderTree, Vec<UiEvent>) {
    let view = build_view(model, world);
    let data = view.skill.expect("skill panel view while window is open");
    renderer.render_frame(input, None, |ctx, plane, events, trace| {
        let mut interactive = Vec::new();
        super::draw(ctx, plane, assets, &data, 0.0, &mut interactive, events, trace);
    })
}

/// Renders until no skill icon is still `"Loading"`. The `egui_extras` image
/// loader decodes PNGs on a background thread, so under a busy test run one
/// warm-up frame does not guarantee the textures are ready. Bounded, so a load
/// that never finishes still fails the caller's `"Loaded"` assertion.
fn render_settled_skill_window(
    renderer: &mut EguiSoftwareRenderer,
    assets: &ScreenAssets,
    model: &UiModel,
    world: &WorldSnapshot,
) -> (Vec<u8>, UiRenderTree, Vec<UiEvent>) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let frame = render_skill_window(renderer, assets, model, world, Vec::new());
        let decoding = skill_icon_nodes(&frame.1)
            .iter()
            .any(|(node, _, _)| node.components.image_asset_state.as_deref() == Some("Loading"));
        if !decoding || Instant::now() >= deadline {
            return frame;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn rect_of(node: &xlqy_testkit::UiRenderNode) -> (f32, f32, f32, f32) {
    let r = node
        .rect
        .as_ref()
        .unwrap_or_else(|| panic!("{} has no rect", node.id));
    (
        r.x as f32 / 100.0,
        r.y as f32 / 100.0,
        r.width as f32 / 100.0,
        r.height as f32 / 100.0,
    )
}

fn inside(inner: (f32, f32, f32, f32), outer: (f32, f32, f32, f32)) -> bool {
    inner.0 >= outer.0 - 0.01
        && inner.1 >= outer.1 - 0.01
        && inner.0 + inner.2 <= outer.0 + outer.2 + 0.01
        && inner.1 + inner.3 <= outer.1 + outer.3 + 0.01
}

fn overlap(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> bool {
    a.0 < b.0 + b.2 - 0.01
        && b.0 < a.0 + a.2 - 0.01
        && a.1 < b.1 + b.3 - 0.01
        && b.1 < a.1 + a.3 - 0.01
}

fn skill_icon_nodes(trace: &UiRenderTree) -> Vec<(&xlqy_testkit::UiRenderNode, &str, (f32, f32, f32, f32))> {
    trace
        .nodes
        .iter()
        .filter_map(|node| {
            let sid = node.id.strip_prefix("skills.icon.")?;
            Some((node, sid, rect_of(node)))
        })
        .collect()
}

/// Check that the 30x30 icon region in the 800x600 RGBA framebuffer actually
/// painted non-uniform, opaque icon pixels (catches broken/empty icons).
fn icon_has_visible_pixels(fb: &[u8], rect: (f32, f32, f32, f32)) -> bool {
    let x0 = (rect.0.round() as usize).min(799);
    let y0 = (rect.1.round() as usize).min(599);
    let x1 = ((rect.0 + rect.2).round() as usize).min(800);
    let y1 = ((rect.1 + rect.3).round() as usize).min(600);
    let mut non_zero = 0usize;
    for y in y0..y1 {
        for x in x0..x1 {
            let idx = (y * 800 + x) * 4;
            if fb[idx + 3] > 0 && (fb[idx] > 0 || fb[idx + 1] > 0 || fb[idx + 2] > 0) {
                non_zero += 1;
            }
        }
    }
    non_zero >= 100
}

#[test]
fn every_profession_page_draws_all_skills_inside_window_without_overlap() {
    let defs = load_player_skill_defs();
    assert_eq!(
        defs.len(),
        166,
        "expected 153 combat + 13 life player skills in data/skills/"
    );
    let assets = ScreenAssets::default();
    let mut renderer = make_renderer();
    let mut seen_ids = BTreeSet::new();

    for (prof, _, tab_names) in PROFESSIONS {
        let world = world_for(prof, &defs, true);
        for tab in 0u8..4 {
            let model = open_skill_model(tab);
            // Warm texture decode then capture the settled frame.
            let _ = render_skill_window(&mut renderer, &assets, &model, &world, Vec::new());
            let (fb, trace, _) =
                render_settled_skill_window(&mut renderer, &assets, &model, &world);

            let sheet = rect_of(
                trace
                    .nodes
                    .iter()
                    .find(|n| n.id == "window.Skill")
                    .expect("window.Skill node"),
            );
            assert_eq!(sheet, WINDOW);

            let icons = skill_icon_nodes(&trace);
            let expected_count = if tab == 3 { 13 } else { 17 };
            assert_eq!(
                icons.len(),
                expected_count,
                "{prof}/{} (tab {tab}): expected {expected_count} skills, got {}",
                tab_names[tab as usize],
                icons.len()
            );

            // Every button in the skill window must sit inside the panel.
            let buttons: Vec<_> = trace
                .nodes
                .iter()
                .filter(|n| {
                    n.parent_id.as_deref() == Some("window.Skill") && n.kind == UiNodeKind::Button
                })
                .map(|n| (n.id.as_str(), rect_of(n)))
                .collect();
            for (id, r) in &buttons {
                assert!(
                    inside(*r, sheet),
                    "{prof}/{}: {id} {r:?} leaves window {sheet:?}",
                    tab_names[tab as usize]
                );
            }
            // No two skill icons may overlap (catches coordinate collisions such as
            // the historical 道家/剑术/015 vs 016 overlap at (90, 318)).
            for (i, (_, a, ra)) in icons.iter().enumerate() {
                for (_, b, rb) in &icons[i + 1..] {
                    assert!(
                        !overlap(*ra, *rb),
                        "{prof}/{}: skill icon {a} {ra:?} overlaps {b} {rb:?}",
                        tab_names[tab as usize]
                    );
                }
            }
            // Window chrome buttons (tabs and close button) must never overlap each other.
            let chrome: Vec<_> = buttons
                .iter()
                .filter(|(id, _)| !id.starts_with("skills.icon."))
                .collect();
            for (i, (a, ra)) in chrome.iter().enumerate() {
                for (b, rb) in &chrome[i + 1..] {
                    assert!(
                        !overlap(*ra, *rb),
                        "{prof}/{}: chrome {a} {ra:?} overlaps {b} {rb:?}",
                        tab_names[tab as usize]
                    );
                }
            }

            // Every skill icon texture must be loaded and visibly rasterized.
            for (node, sid, r) in &icons {
                assert!(
                    node.components.image_present,
                    "{prof}/{}: {sid} missing icon image",
                    tab_names[tab as usize]
                );
                assert_eq!(
                    node.components.image_asset_state.as_deref(),
                    Some("Loaded"),
                    "{prof}/{}: {sid} icon not Loaded (uri={:?})",
                    tab_names[tab as usize],
                    node.components.image_path
                );
                assert!(
                    icon_has_visible_pixels(&fb, *r),
                    "{prof}/{}: {sid} rendered blank at {r:?}",
                    tab_names[tab as usize]
                );
                seen_ids.insert((*sid).to_owned());
            }
        }
    }

    let all_catalogue_ids: BTreeSet<String> = defs.iter().map(|d| d.skill_id.clone()).collect();
    assert_eq!(
        seen_ids, all_catalogue_ids,
        "every player skill in data/skills/ must appear on at least one skill panel tab"
    );
}

fn build_layout_snapshot(defs: &[SkillDef]) -> String {
    let assets = ScreenAssets::default();
    let mut renderer = make_renderer();
    let name_by_id: BTreeMap<&str, &str> = defs
        .iter()
        .map(|d| (d.skill_id.as_str(), d.name.as_str()))
        .collect();
    let mut out = String::new();
    out.push_str("# Skill panel golden layout snapshot (5x7 grid, window-local x/y)\n");
    out.push_str("# Regenerate with: XLQY_UPDATE_SKILL_SNAPSHOTS=1 cargo test --manifest-path client/Cargo.toml golden_layout_snapshot_matches_every_profession_and_tab\n\n");

    let cols = [40i32, 90, 140, 190, 240];
    let rows = [90i32, 128, 166, 204, 242, 280, 318];

    // Emit each profession's 3 combat tabs, then 生活 once (shared across professions).
    let mut tabs_to_emit: Vec<(&str, u8, &str)> = Vec::new();
    for (prof, _, tab_names) in PROFESSIONS {
        for tab in 0u8..3 {
            tabs_to_emit.push((prof, tab, tab_names[tab as usize]));
        }
    }
    tabs_to_emit.push(("道家", 3, "生活"));

    for (prof, tab, tab_name) in tabs_to_emit {
        let world = world_for(prof, defs, true);
        let model = open_skill_model(tab);
        let (_, trace, _) = render_skill_window(&mut renderer, &assets, &model, &world, Vec::new());

        let header = if tab == 3 {
            "生活 (page 3, 13 skills)".to_owned()
        } else {
            format!("{prof} / {tab_name} (page {tab}, {} skills)", skill_icon_nodes(&trace).len())
        };
        out.push_str(&format!("== {header} ==\n"));

        let mut grid: BTreeMap<(i32, i32), Vec<String>> = BTreeMap::new();
        let mut entries = Vec::new();
        for (_, sid, r) in skill_icon_nodes(&trace) {
            let local_x = (r.0 - WINDOW.0).round() as i32;
            let local_y = (r.1 - WINDOW.1).round() as i32;
            let name = name_by_id.get(sid).copied().unwrap_or("?");
            let short = sid.rsplit('/').next().unwrap_or(sid);
            grid.entry((local_x, local_y))
                .or_default()
                .push(format!("{short}:{name}"));
            entries.push((local_y, local_x, sid.to_owned(), name.to_owned()));
        }

        for y in rows {
            out.push_str(&format!("  y={y:>3}:"));
            for x in cols {
                let cell = grid
                    .get(&(x, y))
                    .map(|items| items.join("+"))
                    .unwrap_or_else(|| ".".to_owned());
                out.push_str(&format!(" [{x:>3}] {cell}"));
            }
            out.push('\n');
        }
        entries.sort();
        for (y, x, sid, name) in entries {
            out.push_str(&format!("  ({x:>3},{y:>3}) {sid} {name}\n"));
        }
        out.push('\n');
    }
    out
}

#[test]
fn golden_layout_snapshot_matches_every_profession_and_tab() {
    let defs = load_player_skill_defs();
    let actual = build_layout_snapshot(&defs);
    let snap_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/screen_ui/skills/snapshots/skill_panel_layout.snap");

    if std::env::var_os("XLQY_UPDATE_SKILL_SNAPSHOTS").is_some() {
        if let Some(parent) = snap_path.parent() {
            std::fs::create_dir_all(parent).expect("create snapshots dir");
        }
        std::fs::write(&snap_path, &actual).expect("write golden skill layout snapshot");
        return;
    }

    let expected = std::fs::read_to_string(&snap_path).unwrap_or_else(|err| {
        panic!(
            "missing golden snapshot {} ({err}); run with XLQY_UPDATE_SKILL_SNAPSHOTS=1",
            snap_path.display()
        )
    });
    if actual != expected {
        // Print first differing line for quick diagnostics.
        let diff_line = actual
            .lines()
            .zip(expected.lines())
            .enumerate()
            .find(|(_, (a, b))| a != b);
        panic!(
            "skill panel layout snapshot mismatch (first diff: {diff_line:?}). \
             If intentional, regenerate with XLQY_UPDATE_SKILL_SNAPSHOTS=1."
        );
    }
}

#[test]
fn every_skill_on_every_tab_is_individually_clickable_and_hoverable() {
    let defs = load_player_skill_defs();
    let assets = ScreenAssets::default();
    let mut renderer = make_renderer();

    for (prof, _, tab_names) in PROFESSIONS {
        let world = world_for(prof, &defs, true);
        for tab in 0u8..4 {
            let model = open_skill_model(tab);
            let (_, trace, _) =
                render_skill_window(&mut renderer, &assets, &model, &world, Vec::new());
            let icons: Vec<(String, (f32, f32, f32, f32))> = skill_icon_nodes(&trace)
                .into_iter()
                .map(|(_, sid, r)| (sid.to_owned(), r))
                .collect();

            for (sid, r) in icons {
                let center = Pos2::new(r.0 + r.2 * 0.5, r.1 + r.3 * 0.5);
                let _ = render_skill_window(
                    &mut renderer,
                    &assets,
                    &model,
                    &world,
                    vec![egui::Event::PointerMoved(center)],
                );
                let mut emitted = Vec::new();
                for pressed in [true, false] {
                    let button = egui::Event::PointerButton {
                        pos: center,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    };
                    emitted.extend(
                        render_skill_window(&mut renderer, &assets, &model, &world, vec![button]).2,
                    );
                }

                // Every active skill emits PickSkill(sid); passive/life skills emit
                // their own refusal notice. Either way, clicking this icon must
                // NEVER pick a different skill (the symptom of an overlapping slot).
                let picked: Vec<&str> = emitted
                    .iter()
                    .filter_map(|ev| match ev {
                        UiEvent::PickSkill(id) => Some(id.as_str()),
                        _ => None,
                    })
                    .collect();
                let def = defs.iter().find(|d| d.skill_id == sid).unwrap();
                let is_pickable = !def.func.eq_ignore_ascii_case("BASIC")
                    && !def.func.eq_ignore_ascii_case("LIVE");
                if is_pickable {
                    assert_eq!(
                        picked,
                        vec![sid.as_str()],
                        "{prof}/{}: clicking {sid} at {center:?} picked {picked:?} instead",
                        tab_names[tab as usize]
                    );
                } else {
                    assert!(
                        picked.is_empty(),
                        "{prof}/{}: non-pickable {sid} at {center:?} wrongly picked {picked:?}",
                        tab_names[tab as usize]
                    );
                    assert!(
                        emitted.iter().any(|ev| matches!(ev, UiEvent::ShowNotice(_))),
                        "{prof}/{}: clicking non-pickable {sid} emitted no notice",
                        tab_names[tab as usize]
                    );
                }
            }
        }
    }
}

#[test]
fn english_locale_renders_the_exact_same_skills_as_chinese() {
    let defs = load_player_skill_defs();
    let assets = ScreenAssets::default();
    let mut renderer = make_renderer();

    for (prof, _, tab_names) in PROFESSIONS {
        let world = world_for(prof, &defs, true);
        for tab in 0u8..4 {
            let model = open_skill_model(tab);
            let capture = |locale: Locale, renderer: &mut EguiSoftwareRenderer| {
                with_ui_locale(locale, || {
                    let (_, trace, _) =
                        render_skill_window(renderer, &assets, &model, &world, Vec::new());
                    skill_icon_nodes(&trace)
                        .into_iter()
                        .map(|(_, sid, r)| (sid.to_owned(), r))
                        .collect::<Vec<_>>()
                })
            };
            let zh = capture(Locale::ZhCn, &mut renderer);
            let en = capture(Locale::En, &mut renderer);
            assert_eq!(
                en, zh,
                "{prof}/{} (tab {tab}): English locale skill list diverged from Chinese",
                tab_names[tab as usize]
            );
        }
    }
}

/// Optional pixel-rendered PNG exporter for human visual inspection of every
/// skill tab (`XLQY_SKILLS_SNAPSHOT_DIR=/tmp/skill-snaps cargo test ...`).
#[test]
fn export_skill_panel_review_snapshots() {
    let Ok(out_dir) = std::env::var("XLQY_SKILLS_SNAPSHOT_DIR") else {
        return;
    };
    let out = PathBuf::from(out_dir);
    std::fs::create_dir_all(&out).expect("create skill snapshot dir");

    let defs = load_player_skill_defs();
    let assets = ScreenAssets::default();
    let mut renderer = make_renderer();

    for (prof, slug, tab_names) in PROFESSIONS {
        let world = world_for(prof, &defs, true);
        let max_tab = if slug == "taoist" { 4 } else { 3 };
        for tab in 0u8..max_tab {
            let model = open_skill_model(tab);
            let mut fb = Vec::new();
            for _ in 0..3 {
                fb = render_skill_window(&mut renderer, &assets, &model, &world, Vec::new()).0;
            }
            let filename = format!("skills_{slug}_tab{tab}_{}.png", tab_names[tab as usize]);
            save_png(&out.join(filename), &fb);
        }
    }
}
