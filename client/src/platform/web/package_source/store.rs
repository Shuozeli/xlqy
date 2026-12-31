//! Persistent asset store: IndexedDB database `xlqy-assets` with two object
//! stores keyed by content-index cache keys (`<dir digest>/<relative>`):
//! `files` holds the bytes, `meta` holds `[bytes, last used ms]` so the
//! ledger can be rebuilt at startup without reading any file.
//!
//! IndexedDB (unlike Cache Storage) is available on plain-http origins such
//! as the Tailscale test origin and Electron's `http://xlqy.local`. Every
//! failure here only disables persistence; it never fails an asset load.

use std::cell::RefCell;

use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{IdbDatabase, IdbObjectStore, IdbRequest, IdbTransactionMode};

const DATABASE: &str = "xlqy-assets";
const FILES: &str = "files";
const META: &str = "meta";

thread_local! {
    static KEPT: RefCell<Option<IdbDatabase>> = const { RefCell::new(None) };
}

/// Use `database` for the asset stream from now on.
pub(super) fn keep(database: IdbDatabase) {
    KEPT.with(|kept| kept.borrow_mut().replace(database));
}

pub(super) fn kept() -> Option<IdbDatabase> {
    KEPT.with(|kept| kept.borrow().clone())
}

/// Stop using a store that no longer answers.
pub(super) fn give_up() {
    KEPT.with(|kept| kept.borrow_mut().take());
}

async fn settle(request: &IdbRequest) -> Result<JsValue, JsValue> {
    let promise = js_sys::Promise::new(&mut |resolve, reject| {
        request.set_onsuccess(Some(&resolve));
        request.set_onerror(Some(&reject));
    });
    wasm_bindgen_futures::JsFuture::from(promise).await?;
    request.result()
}

pub(super) async fn open() -> Result<IdbDatabase, JsValue> {
    let factory = web_sys::window()
        .ok_or_else(|| JsValue::from_str("no window"))?
        .indexed_db()?
        .ok_or_else(|| JsValue::from_str("no IndexedDB"))?;
    let request = factory.open_with_u32(DATABASE, 1)?;
    let upgrade = Closure::once(move |event: web_sys::Event| {
        let Some(request) = event
            .target()
            .and_then(|target| target.dyn_into::<web_sys::IdbOpenDbRequest>().ok())
        else {
            return;
        };
        if let Ok(database) = request.result().and_then(|db| db.dyn_into::<IdbDatabase>()) {
            let _ = database.create_object_store(FILES);
            let _ = database.create_object_store(META);
        }
    });
    request.set_onupgradeneeded(Some(upgrade.as_ref().unchecked_ref()));
    let database = settle(&request).await;
    request.set_onupgradeneeded(None);
    drop(upgrade);
    database?.dyn_into::<IdbDatabase>()
}

fn store(
    database: &IdbDatabase,
    name: &str,
    mode: IdbTransactionMode,
) -> Result<IdbObjectStore, JsValue> {
    database
        .transaction_with_str_and_mode(name, mode)?
        .object_store(name)
}

/// Every `(key, bytes, last used)` recorded in `meta`.
pub(super) async fn entries(database: &IdbDatabase) -> Result<Vec<(String, u64, u64)>, JsValue> {
    let meta = store(database, META, IdbTransactionMode::Readonly)?;
    let keys = js_sys::Array::from(&settle(&meta.get_all_keys()?).await?);
    let values = js_sys::Array::from(&settle(&meta.get_all()?).await?);
    Ok(keys
        .iter()
        .zip(values.iter())
        .filter_map(|(key, value)| {
            let pair = js_sys::Array::from(&value);
            Some((
                key.as_string()?,
                pair.get(0).as_f64()? as u64,
                pair.get(1).as_f64()? as u64,
            ))
        })
        .collect())
}

pub(super) async fn get(database: &IdbDatabase, key: &str) -> Option<Vec<u8>> {
    let files = store(database, FILES, IdbTransactionMode::Readonly).ok()?;
    let value = settle(&files.get(&JsValue::from_str(key)).ok()?)
        .await
        .ok()?;
    value
        .dyn_into::<js_sys::Uint8Array>()
        .ok()
        .map(|array| array.to_vec())
}

fn meta_value(bytes: u64, used: u64) -> js_sys::Array {
    js_sys::Array::of2(
        &JsValue::from_f64(bytes as f64),
        &JsValue::from_f64(used as f64),
    )
}

/// Write a file and its meta record in one transaction (not awaited: the
/// transaction commits on its own; a failure only loses persistence).
pub(super) fn put(
    database: &IdbDatabase,
    key: &str,
    bytes: &[u8],
    used: u64,
) -> Result<(), JsValue> {
    let names = js_sys::Array::of2(&FILES.into(), &META.into());
    let transaction =
        database.transaction_with_str_sequence_and_mode(&names, IdbTransactionMode::Readwrite)?;
    let array = js_sys::Uint8Array::from(bytes);
    transaction
        .object_store(FILES)?
        .put_with_key(&array, &JsValue::from_str(key))?;
    transaction.object_store(META)?.put_with_key(
        &meta_value(bytes.len() as u64, used),
        &JsValue::from_str(key),
    )?;
    Ok(())
}

/// Write a batch of files and their meta records in ONE IndexedDB transaction,
/// avoiding per-file transaction storms when unpacking a `.xpk` bundle.
pub(super) fn put_batch(
    database: &IdbDatabase,
    entries: &[(String, std::sync::Arc<Vec<u8>>)],
    used: u64,
) -> Result<(), JsValue> {
    if entries.is_empty() {
        return Ok(());
    }
    let names = js_sys::Array::of2(&FILES.into(), &META.into());
    let transaction =
        database.transaction_with_str_sequence_and_mode(&names, IdbTransactionMode::Readwrite)?;
    let files_store = transaction.object_store(FILES)?;
    let meta_store = transaction.object_store(META)?;
    for (key, bytes) in entries {
        let js_key = JsValue::from_str(key);
        let array = js_sys::Uint8Array::from(bytes.as_slice());
        files_store.put_with_key(&array, &js_key)?;
        meta_store.put_with_key(&meta_value(bytes.len() as u64, used), &js_key)?;
    }
    Ok(())
}

pub(super) fn touch(
    database: &IdbDatabase,
    key: &str,
    bytes: u64,
    used: u64,
) -> Result<(), JsValue> {
    store(database, META, IdbTransactionMode::Readwrite)?
        .put_with_key(&meta_value(bytes, used), &JsValue::from_str(key))?;
    Ok(())
}

pub(super) fn delete(database: &IdbDatabase, keys: &[String]) -> Result<(), JsValue> {
    if keys.is_empty() {
        return Ok(());
    }
    let names = js_sys::Array::of2(&FILES.into(), &META.into());
    let transaction =
        database.transaction_with_str_sequence_and_mode(&names, IdbTransactionMode::Readwrite)?;
    let files = transaction.object_store(FILES)?;
    let meta = transaction.object_store(META)?;
    for key in keys {
        files.delete(&JsValue::from_str(key))?;
        meta.delete(&JsValue::from_str(key))?;
    }
    Ok(())
}
