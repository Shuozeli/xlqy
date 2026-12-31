//! Static image (PNG/JPEG/WebP) and sprite-sheet decoding for [`WebPackageReader`].

use std::sync::Arc;

use super::budget::{self, Lane};
use super::{decoding, native_decode, stream, WebPackageReader};
use crate::package_assets::build_budget::DECODE_STEP_PIXELS;
use crate::package_assets::frames::{declared_rgba_bytes, raw, DecodedSheet, SheetDecoder};
use crate::package_assets::RequestError;

impl WebPackageReader {
    /// Decode a static package PNG (map tile, scene object, UI image) using
    /// the browser's multi-threaded native decoder first, falling back to
    /// budgeted pure-Rust row stepping when unsupported or oversized.
    pub(super) async fn decode_static_png(bytes: Vec<u8>) -> Vec<u8> {
        match Self::decode_png_raw(&bytes).await {
            Some(decoded) => decoded,
            None => bytes,
        }
    }

    /// A PNG as an in-process raw frame (`frames::raw`): native worker
    /// first, budgeted pure-Rust rows otherwise; `None` when neither can.
    pub(super) async fn decode_png_raw(bytes: &[u8]) -> Option<Vec<u8>> {
        if let Some((width, height, rgba)) =
            native_decode::decode_rgba(bytes, "image/png", Lane::Images).await
        {
            return Some(raw::encode_rgba(width, height, rgba));
        }
        let mut decoder = budget::run_in(Lane::Images, || SheetDecoder::new(bytes)).await.ok()?;
        while !budget::run_in(Lane::Images, || decoder.step(DECODE_STEP_PIXELS)).await.ok()? {}
        let sheet = decoder.finish().ok()?;
        Some(sheet.into_raw_frame())
    }

    /// Decode a static package JPEG (map overview, minimap, background) using
    /// the browser's multi-threaded native decoder first, falling back to
    /// budgeted pure-Rust decoding if needed.
    pub(super) async fn decode_static_jpeg(bytes: Vec<u8>) -> Vec<u8> {
        if let Some((width, height, rgba)) =
            native_decode::decode_rgba(&bytes, "image/jpeg", Lane::Images).await
        {
            return raw::encode_rgba(width, height, rgba);
        }
        budget::run_in(Lane::Images, || {
            let Ok(decoded) = image::load_from_memory(&bytes) else {
                return bytes;
            };
            raw::encode(decoded.into_rgba8())
        })
        .await
    }

    /// Decode an enlarged picture (`runtime_config::art_set`). Only the
    /// browser decodes WebP; every one with WebGL2 can.
    pub(super) async fn decode_static_webp(bytes: Vec<u8>, webp: &str) -> Result<Vec<u8>, RequestError> {
        let (width, height, rgba) = native_decode::decode_rgba(&bytes, webp, Lane::Images)
            .await
            .ok_or_else(|| RequestError::Invalid("the browser cannot decode this WebP".into()))?;
        Ok(raw::encode_rgba(width, height, rgba))
    }

    /// A sheet that is not converted, decoded and from the cache when it is
    /// there; `None` when it cannot be read or is too large to keep.
    pub(super) async fn whole_sheet(&self, relative: &str) -> Option<Arc<DecodedSheet>> {
        let cached = self.sheets.lock().unwrap().get(relative);
        if cached.is_some() {
            return cached;
        }
        let bytes = stream::file(relative).await.ok()?;
        self.decode_sheet(relative, &bytes).await.ok()?
    }

    /// Decode a sheet into the shared cache in budgeted row steps. Oversized
    /// sheets return `None` and are streamed by the renderer.
    pub(super) async fn decode_sheet(
        &self,
        relative: &str,
        bytes: &[u8],
    ) -> Result<Option<Arc<DecodedSheet>>, RequestError> {
        let admitted =
            declared_rgba_bytes(bytes).is_some_and(|size| self.sheets.lock().unwrap().admits(size));
        if !admitted {
            return Ok(None);
        }
        let _lead = loop {
            if let Some(sheet) = self.sheets.lock().unwrap().get(relative) {
                return Ok(Some(sheet));
            }
            if let Some(lead) = decoding::lead_or_wait(&self.decoding, relative).await {
                break lead;
            }
        };
        self.decode_owned(relative, bytes).await.map(Some)
    }

    async fn decode_owned(
        &self,
        relative: &str,
        bytes: &[u8],
    ) -> Result<Arc<DecodedSheet>, RequestError> {
        let mime = native_decode::media_type(bytes).unwrap_or("image/png");
        let sheet = if let Some((w, h, rgba)) =
            native_decode::decode_rgba(bytes, mime, Lane::Frames).await
        {
            if let Some(sheet) = DecodedSheet::from_rgba(w, h, rgba) {
                Arc::new(sheet)
            } else {
                return Err(RequestError::Invalid("decoded sheet size mismatch".into()));
            }
        } else {
            let mut decoder = budget::run(|| SheetDecoder::new(bytes))
                .await
                .map_err(RequestError::Invalid)?;
            while !budget::run(|| decoder.step(DECODE_STEP_PIXELS))
                .await
                .map_err(RequestError::Invalid)?
            {}
            Arc::new(decoder.finish().map_err(RequestError::Invalid)?)
        };
        self.sheets
            .lock()
            .unwrap()
            .insert(relative.to_owned(), Arc::clone(&sheet));
        Ok(sheet)
    }
}
