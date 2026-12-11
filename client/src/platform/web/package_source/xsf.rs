//! The desktop launcher's XSF sprite packs (`package_assets::xsf`). With
//! `asset-xsf=on` the list of converted sheets is fetched once in the
//! background; until it has arrived (or when it is missing or of another
//! format) every request takes the PNG path.
//!
//! A sheet is one fetch: its `.xsp` pack (plus, for a recoloured copy, the
//! one pack it shares frames with) lands in the stream's memory cache, and
//! every later frame of it is a memory hit. A generated frame (sprite,
//! mount, player layers) whose sheets are all converted is rendered from
//! decoded cells: a dry run of the renderer over the pack headers names the
//! cells the crops read, and one budget slice decodes them and composes the
//! frame. A whole converted sheet requested as an image (the enemy/pet
//! atlases drawn directly on the GPU, the clothes-aura strips) is assembled
//! cell by cell. Which requests take this path is [`use_xsf`]. Any miss
//! returns `None` for the PNG path.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::package_assets::frames::{raw, MAX_CACHED_SHEET_BYTES};
use crate::package_assets::xsf::{sheet_pack_relative, CellPackage, CellProbe, SheetIndex, XsfList, LIST_RELATIVE};
use crate::package_assets::{relative_path, PackageRequest, MAX_ASSET_BYTES};

use super::{budget, stream};

static LIST: Mutex<Option<Arc<XsfList>>> = Mutex::new(None);
/// Parsed pack headers (`None`: missing or invalid, use the PNG path). The
/// pack bytes themselves stay in the stream's byte-bounded memory cache.
static SHEETS: Mutex<Option<HashMap<String, Option<Arc<SheetIndex>>>>> = Mutex::new(None);

/// Largest whole sheet assembled from cells (the PNG path's own decode
/// limit, `SheetDecoder`).
const MAX_ASSEMBLED_BYTES: usize = MAX_ASSET_BYTES * 4;
/// The browser's worker decoder edge limit (`native_decode.rs`).
const MAX_WORKER_EDGE: u32 = 4096;
/// Every converted sheet takes the XSF path, not only those the PNG path
/// decodes on the main thread (see `use_xsf` and docs/desktop-smoothness.md).
const XSF_FOR_EVERY_SHEET: bool = true;

/// Start loading `xsf/index.txt` when the page asks for XSF frames.
pub(super) fn start() {
    if !crate::runtime_config::page_flags::asset_xsf_enabled() {
        return;
    }
    wasm_bindgen_futures::spawn_local(async {
        let parsed = match stream::file(LIST_RELATIVE).await {
            Ok(bytes) => budget::run(|| std::str::from_utf8(&bytes).ok().and_then(XsfList::parse)).await,
            Err(_) => None,
        };
        match parsed {
            Some(list) => {
                super::super::clog(&format!("[assets] XSF frames for {} sheets", list.len()));
                *LIST.lock().unwrap_or_else(|p| p.into_inner()) = Some(Arc::new(list));
            }
            None => super::super::clog("[assets] no usable XSF list: frames from PNG sheets"),
        }
    });
}

fn list() -> Option<Arc<XsfList>> {
    LIST.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

/// Whether the PNG path handles this sheet without main-thread decoding:
/// the browser's worker decodes it once and the decoded-sheet cache keeps
/// it. With `XSF_FOR_EVERY_SHEET` off, only the other sheets use XSF.
fn png_path_is_cheap(index: &SheetIndex) -> bool {
    let (width, height) = index.size();
    width.max(height) <= MAX_WORKER_EDGE && width as usize * height as usize * 4 <= MAX_CACHED_SHEET_BYTES
}

/// Whether a request over these sheets takes the XSF path.
fn use_xsf(sheets: &[(String, Arc<SheetIndex>)]) -> bool {
    XSF_FOR_EVERY_SHEET || sheets.iter().any(|(_, index)| !png_path_is_cheap(index))
}

/// The pack bytes and parsed header of a converted sheet.
async fn sheet(relative: &str) -> Option<(Arc<Vec<u8>>, Arc<SheetIndex>)> {
    let path = sheet_pack_relative(relative)?;
    let known = SHEETS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get_or_insert_with(HashMap::new)
        .get(relative)
        .cloned();
    if let Some(known) = known {
        let index = known?;
        let bytes = stream::file(&path).await.ok()?;
        return Some((bytes, index));
    }
    let bytes = stream::file(&path).await.ok();
    let parsed = match &bytes {
        Some(bytes) => budget::run(|| SheetIndex::parse(bytes).ok().map(Arc::new)).await,
        None => None,
    };
    SHEETS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get_or_insert_with(HashMap::new)
        .insert(relative.to_owned(), parsed.clone());
    Some((bytes?, parsed?))
}

/// The frame bytes of cell (`column`, `row`) of `index` (whose pack is
/// `bytes`), from its own pack or the pack it shares frames with.
async fn frame_bytes(index: &SheetIndex, bytes: &Arc<Vec<u8>>, column: u32, row: u32) -> Option<Vec<u8>> {
    let (owner, frame) = index.frame(column, row)?;
    match owner {
        None => index.blob(bytes, frame).map(<[u8]>::to_vec),
        Some(other) => {
            let (other_bytes, other_index) = sheet(other).await?;
            other_index.blob(&other_bytes, frame).map(<[u8]>::to_vec)
        }
    }
}

/// The request rendered from XSF cells, or `None` for the PNG path.
pub(super) async fn load(request: &PackageRequest<'_>) -> Option<Vec<u8>> {
    let list = list()?;
    let mut sheets = Vec::new();
    let mut packs = HashMap::new();
    for reference in request.required().ok()? {
        let relative = relative_path(reference).ok()?;
        if !list.contains(&relative) {
            return None;
        }
        let (bytes, index) = sheet(&relative).await?;
        packs.insert(relative.clone(), bytes);
        sheets.push((relative, index));
    }
    if !request.is_generated() {
        let [(relative, index)] = sheets.as_slice() else {
            return None;
        };
        return assemble(index, &packs[relative]).await;
    }
    if !use_xsf(&sheets) {
        return None;
    }
    let mut probe = CellProbe::default();
    for (relative, index) in &sheets {
        probe.insert_sheet(relative.clone(), Arc::clone(index));
    }
    // A dry run over the headers only: microseconds, no budget wait.
    let _ = request.render_image(&probe);
    let wanted = probe.into_cells()?;
    let by_path: HashMap<&str, &Arc<SheetIndex>> = sheets.iter().map(|(p, i)| (p.as_str(), i)).collect();
    let mut frames = Vec::with_capacity(wanted.len());
    for (relative, column, row) in wanted {
        let index = Arc::clone(by_path.get(relative.as_str())?);
        let bytes = frame_bytes(&index, packs.get(&relative)?, column, row).await?;
        frames.push((relative, index, column, row, bytes));
    }
    // Decoding a frame's few cells and composing it is one short slice (one
    // budget wait, like a frame cropped from a cached sheet).
    budget::run(|| {
        let mut package = CellPackage::default();
        for (relative, index, column, row, bytes) in frames {
            let rgba = index.decode_cell(&bytes).ok()?;
            package.insert_cell(relative, column, row, Arc::new(rgba));
        }
        for (relative, index) in sheets {
            package.insert_sheet(relative, index);
        }
        request.render_image(&package).ok()
    })
    .await
}

/// A whole converted sheet as an in-process raw frame, one cell per budget
/// slice. Within the worker's edge limit only with `XSF_FOR_EVERY_SHEET`.
async fn assemble(index: &Arc<SheetIndex>, bytes: &Arc<Vec<u8>>) -> Option<Vec<u8>> {
    let (width, height) = index.size();
    let too_big = width as usize * height as usize * 4 > MAX_ASSEMBLED_BYTES;
    if too_big || (!XSF_FOR_EVERY_SHEET && width.max(height) <= MAX_WORKER_EDGE) {
        return None;
    }
    let mut out = budget::run(|| raw::blank(width, height)).await?;
    for row in 0..index.rows() {
        for column in 0..index.columns() {
            let frame = frame_bytes(index, bytes, column, row).await?;
            budget::run(|| {
                let rgba = index.decode_cell(&frame).ok()?;
                index.blit_cell(raw::pixels_mut(&mut out), column, row, &rgba)
            })
            .await?;
        }
    }
    Some(out)
}
