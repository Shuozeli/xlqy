//! Window pictures that go to the graphics card as BC7 blocks.
//!
//! egui wants every picture as RGBA: the client's thread unpacks it, makes its
//! smaller levels and copies it three times. One enlarged frame of a hero in the
//! character creation has 12 MB, so each of a hero's 31 to 40 frames stopped the
//! game for 0.1 to 0.2 seconds, and all took 500 MB on the card. Their blocks
//! (`tools/block_pictures.py`, premultiplied as egui draws) need no work here and
//! a quarter of the memory.
//!
//! [`BlockTextures`] is an egui texture loader that is asked first. It leaves
//! all other pictures, original art and cards without BC7 to the usual loaders,
//! also a picture whose blocks cannot be loaded.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};

use bevy::prelude::*;
use bevy_egui::{egui, EguiContext, EguiTextureHandle, EguiUserTextures};
use egui::load::{LoadError, SizeHint, SizedTexture, TextureLoadResult, TextureLoader, TexturePoll};

use crate::runtime_config::art_set;

pub(super) struct BlockTexturesPlugin;

impl Plugin for BlockTexturesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BlockTextures>().add_systems(
            First,
            (install, serve).run_if(resource_exists::<EguiUserTextures>),
        );
    }
}

enum Picture {
    Asked,
    Loading(Handle<Image>),
    /// On its way to the card: drawn from the next frame on.
    Loaded(Handle<Image>),
    Ready(Handle<Image>, SizedTexture),
    Failed,
}

/// Maximum number of generated sprite preview frames retained in egui textures.
const MAX_GENERATED_PICTURES: usize = 64;

#[derive(Default)]
struct State {
    /// By the address of the blocks or generated frame URI.
    pictures: BTreeMap<String, Picture>,
    /// FIFO eviction order for `xlqy://generated/` preview frames.
    generated_order: VecDeque<String>,
    forgotten: Vec<Handle<Image>>,
}

impl State {
    fn forget(&mut self, picture: Option<Picture>) {
        // A picture that is still loading stops with its handle.
        if let Some(Picture::Ready(handle, _)) = picture {
            self.forgotten.push(handle);
        }
    }
}

#[derive(Resource, Clone, Default)]
struct BlockTextures(Arc<Mutex<State>>);

impl BlockTextures {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The picture whose blocks are at `address`; asked for if it is new.
    fn picture(&self, context: &egui::Context, address: String) -> TextureLoadResult {
        let mut state = self.state();
        let is_generated = address.starts_with("xlqy://generated/");
        if is_generated && !state.pictures.contains_key(&address) {
            state.generated_order.push_back(address.clone());
            while state.generated_order.len() > MAX_GENERATED_PICTURES {
                if let Some(oldest) = state.generated_order.pop_front() {
                    if oldest != address {
                        let evicted = state.pictures.remove(&oldest);
                        state.forget(evicted);
                    }
                }
            }
        }
        match state.pictures.entry(address).or_insert(Picture::Asked) {
            Picture::Ready(_, texture) => Ok(TexturePoll::Ready { texture: *texture }),
            Picture::Failed => Err(LoadError::NotSupported),
            _ => {
                context.request_repaint();
                Ok(TexturePoll::Pending { size: None })
            }
        }
    }

    fn forget_at(&self, address: &str) {
        let mut state = self.state();
        let picture = state.pictures.remove(address);
        state.forget(picture);
    }
}

impl TextureLoader for BlockTextures {
    fn id(&self) -> &str {
        egui::generate_loader_id!(BlockTextures)
    }

    fn load(
        &self,
        context: &egui::Context,
        uri: &str,
        _options: egui::TextureOptions,
        _size_hint: SizeHint,
    ) -> TextureLoadResult {
        if uri.starts_with("xlqy://generated/") {
            return self.picture(context, uri.to_owned());
        }
        let blocks = art_set::look().blocks.then(|| art_set::window_blocks(uri)).flatten();
        match blocks {
            Some(address) => self.picture(context, address),
            None => Err(LoadError::NotSupported),
        }
    }

    fn forget(&self, uri: &str) {
        if uri.starts_with("xlqy://generated/") {
            self.forget_at(uri);
        } else if let Some(address) = art_set::window_blocks(uri) {
            self.forget_at(&address);
        }
    }

    fn forget_all(&self) {
        let mut state = self.state();
        state.generated_order.clear();
        for picture in std::mem::take(&mut state.pictures).into_values() {
            state.forget(Some(picture));
        }
    }

    fn byte_size(&self) -> usize {
        0
    }
}

/// egui asks the loader that was added last first; `image_locale` adds its own
/// when a window is first drawn.
fn install(textures: Res<BlockTextures>, mut contexts: Query<&mut EguiContext>) {
    for mut context in &mut contexts {
        let context = context.get_mut();
        if !context.is_loader_installed(textures.id())
            && context.is_loader_installed(super::image_locale::LocalizedUiTextureLoader::ID)
        {
            context.add_texture_loader(Arc::new(textures.clone()));
        }
    }
}

/// Moves every picture one step on.
fn serve(
    textures: Res<BlockTextures>,
    server: Res<AssetServer>,
    images: Res<Assets<Image>>,
    mut users: ResMut<EguiUserTextures>,
) {
    let mut state = textures.state();
    for handle in state.forgotten.drain(..) {
        users.remove_image(&handle);
    }
    for (address, picture) in &mut state.pictures {
        let next = match picture {
            Picture::Asked => {
                Picture::Loading(crate::runtime_config::asset_urls::load_window_image(&server, address.as_str()))
            }
            Picture::Loading(handle) if images.contains(&*handle) => Picture::Loaded(handle.clone()),
            Picture::Loading(handle) if server.load_state(&*handle).is_failed() => Picture::Failed,
            Picture::Loaded(handle) => match images.get(&*handle) {
                Some(image) => {
                    let id = users.add_image(EguiTextureHandle::Strong(handle.clone()));
                    let size = egui::vec2(image.width() as f32, image.height() as f32);
                    Picture::Ready(handle.clone(), SizedTexture { id, size })
                }
                None => Picture::Failed,
            },
            _ => continue,
        };
        *picture = next;
    }
}

#[cfg(test)]
mod tests;
