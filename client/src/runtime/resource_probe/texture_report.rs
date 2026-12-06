//! Native GPU texture report for the VRAM experiment (test-only
//! observability): with `XLQY_NATIVE_TEXTURE_REPORT=<file>` the client appends
//! one JSON line every two seconds with every image asset's texture size,
//! grouped by asset directory, and egui's texture total.

use bevy::prelude::*;
use std::collections::BTreeMap;
use std::io::Write;

#[derive(Resource)]
struct TextureReport {
    path: std::path::PathBuf,
    next: f64,
}

pub(super) fn install(app: &mut App) {
    if let Some(path) = std::env::var_os("XLQY_NATIVE_TEXTURE_REPORT") {
        app.insert_resource(TextureReport {
            path: path.into(),
            next: 0.0,
        });
        app.add_systems(Last, write_report);
    }
}

/// Bytes the texture occupies on the GPU: every mip level of every layer.
pub(crate) fn gpu_bytes(image: &Image) -> u64 {
    let descriptor = &image.texture_descriptor;
    let (block_width, block_height) = descriptor.format.block_dimensions();
    let block = u64::from(descriptor.format.block_copy_size(None).unwrap_or(4));
    let mut total = 0u64;
    for level in 0..descriptor.mip_level_count.max(1) {
        let width = (descriptor.size.width >> level).max(1);
        let height = (descriptor.size.height >> level).max(1);
        total += u64::from(width.div_ceil(block_width))
            * u64::from(height.div_ceil(block_height))
            * block;
    }
    total * u64::from(descriptor.size.depth_or_array_layers.max(1))
}

fn category(path: &str) -> String {
    let path = path.split("://").last().unwrap_or(path);
    let path = path
        .split('?')
        .next()
        .unwrap_or(path)
        .trim_start_matches('/');
    let mut parts = path.split('/');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(a), Some(b), Some(_)) => format!("{a}/{b}"),
        (Some(a), _, _) if !a.is_empty() => a.to_string(),
        _ => "<generated>".to_string(),
    }
}

fn write_report(
    time: Res<Time>,
    mut report: ResMut<TextureReport>,
    images: Res<Assets<Image>>,
    server: Res<AssetServer>,
    mut contexts: bevy_egui::EguiContexts,
) {
    let now = time.elapsed_secs_f64();
    if now < report.next {
        return;
    }
    report.next = now + 2.0;
    let mut rows = Vec::new();
    let mut groups: BTreeMap<String, (usize, u64)> = BTreeMap::new();
    let (mut gpu, mut cpu) = (0u64, 0u64);
    for (id, image) in images.iter() {
        let path = server
            .get_path(id)
            .map(|path| path.to_string())
            .unwrap_or_else(|| "<generated>".to_string());
        let bytes = gpu_bytes(image);
        gpu += bytes;
        cpu += image.data.as_ref().map_or(0, |data| data.len() as u64);
        let group = groups.entry(category(&path)).or_default();
        group.0 += 1;
        group.1 += bytes;
        let descriptor = &image.texture_descriptor;
        rows.push(serde_json::json!({
            "path": path,
            "w": descriptor.size.width,
            "h": descriptor.size.height,
            "format": format!("{:?}", descriptor.format),
            "mips": descriptor.mip_level_count,
            "gpu": bytes,
            "cpu_copy": image.data.is_some(),
        }));
    }
    rows.sort_by_key(|row| std::cmp::Reverse(row["gpu"].as_u64().unwrap_or(0)));
    let egui = contexts.ctx_mut().ok().map(|context| {
        let manager = context.tex_manager();
        let manager = manager.read();
        let bytes: usize = manager.allocated().map(|(_, meta)| meta.bytes_used()).sum();
        serde_json::json!({"textures": manager.num_allocated(), "bytes": bytes})
    });
    let line = serde_json::json!({
        "t": (now * 10.0).round() / 10.0,
        "images": images.len(),
        "gpu_bytes": gpu,
        "cpu_bytes": cpu,
        "groups": groups
            .into_iter()
            .map(|(name, (count, bytes))| serde_json::json!({"group": name, "count": count, "gpu": bytes}))
            .collect::<Vec<_>>(),
        "egui": egui,
        "actor_trim_estimate": crate::game_render::vfx::trim::ESTIMATES.lock().unwrap().clone(),
        "largest": rows,
    });
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&report.path)
    {
        let _ = writeln!(file, "{line}");
    }
}
