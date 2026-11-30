//! Which compositing path the world camera takes on this device.
//!
//! Source gamma compositing (`game_render::sprite::compositing`) keeps the
//! world's intermediate texture in `Rgba16Float`, which must be renderable
//! and blendable. Every desktop GPU and WebGL2 with `EXT_color_buffer_float`
//! offers that; a device without it falls back to the previous single linear
//! camera (the old look) instead of drawing nothing. The choice is made once
//! at start-up, logged, and recorded as an error-report breadcrumb.

use bevy::prelude::*;
use bevy::render::render_resource::{
    TextureFormat, TextureFormatFeatureFlags, TextureFormatFeatures, TextureUsages,
};
use bevy::render::renderer::RenderAdapter;

/// The path the world camera took; carried by the world camera entity so the
/// screen-UI setup can follow it.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldCompositing {
    /// Gamma-space blending on an `Rgba16Float` world target plus a separate
    /// screen-UI camera.
    SourceGamma,
    /// One linear-blending camera for world and UI (the pre-fix setup).
    LinearFallback,
}

impl WorldCompositing {
    /// Stable name used in the console line and the breadcrumb.
    pub fn label(self) -> &'static str {
        match self {
            Self::SourceGamma => "source-gamma",
            Self::LinearFallback => "linear-fallback",
        }
    }
}

/// `PostStartup` set that finishes the camera setup (the screen-UI camera
/// or the fallback's egui context); later setup orders itself after it.
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct CamerasReady;

/// The world target format of the source gamma path.
pub const WORLD_TARGET_FORMAT: TextureFormat = TextureFormat::Rgba16Float;

/// Whether the adapter can render to and blend on the world target.
pub fn target_supported(features: TextureFormatFeatures) -> bool {
    features
        .allowed_usages
        .contains(TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING)
        && features
            .flags
            .contains(TextureFormatFeatureFlags::BLENDABLE)
}

/// Decide the path from the adapter's real format support and, in the
/// browser, a direct WebGL2 probe (the adapter's extension list can name an
/// extension the page cannot enable). Returns the path and why.
pub fn decide(adapter: Option<&RenderAdapter>) -> (WorldCompositing, String) {
    let Some(adapter) = adapter else {
        return (
            WorldCompositing::LinearFallback,
            "no render adapter".to_owned(),
        );
    };
    let features = adapter.get_texture_format_features(WORLD_TARGET_FORMAT);
    if !target_supported(features) {
        return (
            WorldCompositing::LinearFallback,
            format!("adapter Rgba16Float not renderable+blendable ({features:?})"),
        );
    }
    #[cfg(target_arch = "wasm32")]
    if let Err(reason) = webgl_probe::float_target() {
        return (WorldCompositing::LinearFallback, reason);
    }
    (
        WorldCompositing::SourceGamma,
        "Rgba16Float renderable+blendable".to_owned(),
    )
}

/// Console line plus error-report breadcrumb for the chosen path.
pub fn report(path: WorldCompositing, detail: &str) {
    match path {
        WorldCompositing::SourceGamma => info!("world compositing {}: {detail}", path.label()),
        WorldCompositing::LinearFallback => {
            warn!("world compositing {}: {detail}", path.label())
        }
    }
    crate::runtime::crash_report::render_path(path.label(), detail);
}

#[cfg(target_arch = "wasm32")]
mod webgl_probe {
    //! Renders nothing: creates a throwaway WebGL2 context, enables
    //! `EXT_color_buffer_float` and checks that an RGBA16F framebuffer is
    //! complete, then releases the context.
    use js_sys::{Array, Function, Reflect};
    use wasm_bindgen::{JsCast, JsValue};

    const RGBA16F: u32 = 0x881A;
    const TEXTURE_2D: u32 = 0x0DE1;
    const FRAMEBUFFER: u32 = 0x8D40;
    const COLOR_ATTACHMENT0: u32 = 0x8CE0;
    const FRAMEBUFFER_COMPLETE: u32 = 0x8CD5;

    fn call(target: &JsValue, method: &str, args: &[JsValue]) -> Result<JsValue, String> {
        let function = Reflect::get(target, &JsValue::from_str(method))
            .ok()
            .and_then(|value| value.dyn_into::<Function>().ok())
            .ok_or_else(|| format!("webgl2 probe: no {method}"))?;
        let list = Array::new();
        for arg in args {
            list.push(arg);
        }
        function
            .apply(target, &list)
            .map_err(|_| format!("webgl2 probe: {method} threw"))
    }

    pub(super) fn float_target() -> Result<(), String> {
        let document = web_sys::window()
            .and_then(|window| window.document())
            .ok_or("webgl2 probe: no document")?;
        let canvas = document
            .create_element("canvas")
            .map_err(|_| "webgl2 probe: no canvas".to_owned())?;
        let gl = call(&canvas, "getContext", &["webgl2".into()])?;
        if gl.is_null() || gl.is_undefined() {
            return Err("webgl2 probe: no webgl2 context".into());
        }
        let result = (|| {
            let extension = call(&gl, "getExtension", &["EXT_color_buffer_float".into()])?;
            if extension.is_null() || extension.is_undefined() {
                return Err("EXT_color_buffer_float unavailable".to_owned());
            }
            let texture = call(&gl, "createTexture", &[])?;
            call(&gl, "bindTexture", &[TEXTURE_2D.into(), texture.clone()])?;
            let dims = [
                TEXTURE_2D.into(),
                1.into(),
                RGBA16F.into(),
                4.into(),
                4.into(),
            ];
            call(&gl, "texStorage2D", &dims)?;
            let framebuffer = call(&gl, "createFramebuffer", &[])?;
            call(
                &gl,
                "bindFramebuffer",
                &[FRAMEBUFFER.into(), framebuffer.clone()],
            )?;
            let attach = [
                FRAMEBUFFER.into(),
                COLOR_ATTACHMENT0.into(),
                TEXTURE_2D.into(),
                texture.clone(),
                0.into(),
            ];
            call(&gl, "framebufferTexture2D", &attach)?;
            let status = call(&gl, "checkFramebufferStatus", &[FRAMEBUFFER.into()])?
                .as_f64()
                .unwrap_or_default() as u32;
            call(&gl, "deleteFramebuffer", &[framebuffer])?;
            call(&gl, "deleteTexture", &[texture])?;
            if status == FRAMEBUFFER_COMPLETE {
                Ok(())
            } else {
                Err(format!("RGBA16F framebuffer incomplete (0x{status:X})"))
            }
        })();
        if let Ok(lose) = call(&gl, "getExtension", &["WEBGL_lose_context".into()]) {
            if !lose.is_null() && !lose.is_undefined() {
                let _ = call(&lose, "loseContext", &[]);
            }
        }
        result
    }
}

#[cfg(test)]
#[path = "world_compositing_tests.rs"]
mod tests;
