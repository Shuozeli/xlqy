//! egui texture and loader sizes for the resource probe (test-only
//! observability, `window.xlqy_resource_probe()`; serialized only by
//! `runtime::resource_probe`).

use bevy_egui::egui;

#[derive(serde::Serialize)]
pub struct LoaderSize {
    id: String,
    bytes: usize,
}

#[derive(serde::Serialize)]
pub struct TextureCensus {
    textures: usize,
    texture_bytes: usize,
    bytes_loaders: Vec<LoaderSize>,
    image_loaders: Vec<LoaderSize>,
    texture_loaders: Vec<LoaderSize>,
}

pub fn texture_census(context: &egui::Context) -> TextureCensus {
    let (textures, texture_bytes) = {
        let manager = context.tex_manager();
        let manager = manager.read();
        let bytes: usize = manager.allocated().map(|(_, meta)| meta.bytes_used()).sum();
        (manager.num_allocated(), bytes)
    };
    let loaders = context.loaders();
    let size = |id: &str, bytes: usize| LoaderSize {
        id: id.to_owned(),
        bytes,
    };
    let bytes_loaders = loaders
        .bytes
        .lock()
        .iter()
        .map(|l| size(l.id(), l.byte_size()))
        .collect();
    let image_loaders = loaders
        .image
        .lock()
        .iter()
        .map(|l| size(l.id(), l.byte_size()))
        .collect();
    let texture_loaders = loaders
        .texture
        .lock()
        .iter()
        .map(|l| size(l.id(), l.byte_size()))
        .collect();
    TextureCensus {
        textures,
        texture_bytes,
        bytes_loaders,
        image_loaders,
        texture_loaders,
    }
}
