//! The last in-band login catalogue, kept in IndexedDB (database
//! `xlqy-catalogue`, one record per locale; `xlqy_wire::catalogue_asset`
//! in-band records).
//!
//! Separate from the asset store (`package_source::store`): Electron turns
//! that store off because its assets are local files, but the in-band
//! catalogue only ever arrives over the network. Every failure here only
//! loses the cache; the login then names the asset hash as before.

use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{IdbDatabase, IdbRequest, IdbTransactionMode};
use xlqy_core::i18n::Locale;

const DATABASE: &str = "xlqy-catalogue";
const STORE: &str = "in-band";

async fn settle(request: &IdbRequest) -> Result<JsValue, JsValue> {
    let promise = js_sys::Promise::new(&mut |resolve, reject| {
        request.set_onsuccess(Some(&resolve));
        request.set_onerror(Some(&reject));
    });
    wasm_bindgen_futures::JsFuture::from(promise).await?;
    request.result()
}

async fn open() -> Result<IdbDatabase, JsValue> {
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
            let _ = database.create_object_store(STORE);
        }
    });
    request.set_onupgradeneeded(Some(upgrade.as_ref().unchecked_ref()));
    let database = settle(&request).await;
    request.set_onupgradeneeded(None);
    drop(upgrade);
    database?.dyn_into::<IdbDatabase>()
}

fn key(locale: Locale) -> &'static str {
    xlqy_wire::catalogue_asset::asset_path(locale)
}

/// The remembered record for `locale`, if any.
pub(super) async fn load(locale: Locale) -> Option<Vec<u8>> {
    let database = open().await.ok()?;
    let store = database
        .transaction_with_str_and_mode(STORE, IdbTransactionMode::Readonly)
        .and_then(|transaction| transaction.object_store(STORE))
        .ok()?;
    let value = settle(&store.get(&JsValue::from_str(key(locale))).ok()?)
        .await
        .ok()?;
    value
        .dyn_into::<js_sys::Uint8Array>()
        .ok()
        .map(|array| array.to_vec())
}

/// Replace `locale`'s record (not awaited by the caller; the transaction
/// commits on its own).
pub(super) async fn save(locale: Locale, record: Vec<u8>) -> Result<(), JsValue> {
    let database = open().await?;
    let store = database
        .transaction_with_str_and_mode(STORE, IdbTransactionMode::Readwrite)?
        .object_store(STORE)?;
    let array = js_sys::Uint8Array::from(record.as_slice());
    settle(&store.put_with_key(&array, &JsValue::from_str(key(locale)))?).await?;
    Ok(())
}
