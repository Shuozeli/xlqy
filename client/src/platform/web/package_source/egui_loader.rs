//! Non-blocking egui `ImageLoader` for `xlqy://asset/...` and `xlqy://static/...`
//! in the browser.
//!
//! Previously `WebPackageBytesLoader` handed raw PNG/JPEG bytes to `egui_extras`,
//! which decoded every UI image synchronously inside `egui::Context::run()` with
//! no frame budget. Implementing `ImageLoader` directly decodes PNGs row-by-row
//! and JPEGs under `budget::run` in a background task, handing `egui` a ready
//! `Arc<ColorImage>` so UI rendering never freezes while textures stream in.

use std::sync::{Arc, Mutex};

use bevy_egui::egui;
use egui::load::{ImageLoadResult, ImageLoader, ImagePoll, LoadError, SizeHint};

use crate::package_assets::build_budget::DECODE_STEP_PIXELS;
use crate::package_assets::egui_image_cache::{ImageCacheState, ImageLookup};
use crate::package_assets::frames::SheetDecoder;
use crate::package_assets::{relative_path, AssetReference};

const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";
const JPEG_MAGIC: &[u8] = b"\xff\xd8\xff";

#[derive(Default)]
pub struct WebPackageImageLoader {
    cache: Arc<Mutex<ImageCacheState>>,
}

impl WebPackageImageLoader {
    pub const ID: &'static str = egui::generate_loader_id!(WebPackageImageLoader);

    fn cache(&self) -> std::sync::MutexGuard<'_, ImageCacheState> {
        self.cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

async fn decode_to_color_image(bytes: Arc<Vec<u8>>) -> Result<Arc<egui::ColorImage>, String> {
    let mime = if bytes.starts_with(PNG_MAGIC) {
        Some("image/png")
    } else if bytes.starts_with(JPEG_MAGIC) {
        Some("image/jpeg")
    } else {
        None
    };
    if let Some(mime) = mime {
        if let Some((width, height, rgba)) = super::native_decode::decode_rgba(&bytes, mime).await {
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [width as usize, height as usize],
                &rgba,
            );
            return Ok(Arc::new(image));
        }
    }
    if bytes.starts_with(PNG_MAGIC) {
        if let Ok(mut decoder) = super::budget::run(|| SheetDecoder::new(&bytes)).await {
            let mut failed = false;
            loop {
                match super::budget::run(|| decoder.step(DECODE_STEP_PIXELS)).await {
                    Ok(true) => break,
                    Ok(false) => {}
                    Err(_) => {
                        failed = true;
                        break;
                    }
                }
            }
            if !failed {
                if let Ok(sheet) = decoder.finish() {
                    let (width, height, rgba) = sheet.into_rgba();
                    let image = egui::ColorImage::from_rgba_unmultiplied(
                        [width as usize, height as usize],
                        &rgba,
                    );
                    return Ok(Arc::new(image));
                }
            }
        }
    }
    super::budget::run(move || {
        let decoded = image::load_from_memory(&bytes)
            .map_err(|error| error.to_string())?
            .to_rgba8();
        let (width, height) = decoded.dimensions();
        Ok(Arc::new(egui::ColorImage::from_rgba_unmultiplied(
            [width as usize, height as usize],
            decoded.as_raw(),
        )))
    })
    .await
}

impl ImageLoader for WebPackageImageLoader {
    fn id(&self) -> &str {
        Self::ID
    }

    fn load(&self, ctx: &egui::Context, uri: &str, _size_hint: SizeHint) -> ImageLoadResult {
        if !uri.starts_with("xlqy://asset/") && !uri.starts_with("xlqy://static/") {
            return Err(LoadError::NotSupported);
        }
        let reference = AssetReference::from_package_uri(uri)
            .map_err(|error| LoadError::Loading(error.to_string()))?;
        let relative =
            relative_path(reference).map_err(|error| LoadError::Loading(error.to_string()))?;
        let ticket = {
            let mut cache = self.cache();
            match cache.lookup(uri) {
                Some(ImageLookup::Pending) => return Ok(ImagePoll::Pending { size: None }),
                Some(ImageLookup::Ready(image)) => return Ok(ImagePoll::Ready { image }),
                Some(ImageLookup::Failed(message)) => return Err(LoadError::Loading(message)),
                None => match cache.begin(uri) {
                    Some(ticket) => ticket,
                    // Too many concurrent decodes: ask again on a later frame.
                    None => {
                        ctx.request_repaint_after(std::time::Duration::from_millis(50));
                        return Ok(ImagePoll::Pending { size: None });
                    }
                },
            }
        };
        let cache = Arc::clone(&self.cache);
        let context = ctx.clone();
        let uri = uri.to_owned();
        wasm_bindgen_futures::spawn_local(async move {
            let result = match super::stream::file(&relative).await {
                Ok(bytes) => decode_to_color_image(bytes).await,
                Err(error) => Err(error.to_string()),
            };
            let repaint = cache
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .finish(&uri, ticket, result);
            if repaint {
                context.request_repaint();
            }
        });
        Ok(ImagePoll::Pending { size: None })
    }

    fn forget(&self, uri: &str) {
        self.cache().forget(uri);
    }

    fn forget_all(&self) {
        self.cache().forget_all();
    }

    fn byte_size(&self) -> usize {
        self.cache().byte_size()
    }

    fn has_pending(&self) -> bool {
        self.cache().has_pending()
    }
}

/// Call once per egui context, after `egui_extras::install_image_loaders`.
/// Because `egui` tries image loaders in reverse registration order, this
/// loader intercepts `xlqy://` URIs before `egui_extras`'s synchronous decoder.
pub fn install(context: &egui::Context) {
    if !context.is_loader_installed(WebPackageImageLoader::ID) {
        context.add_image_loader(Arc::new(WebPackageImageLoader::default()));
    }
}
