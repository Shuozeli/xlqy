//! The static login catalogue from the asset origin (login payload,
//! 2026-11-22; `xlqy_wire::catalogue_asset`).
//!
//! Before the login frame the client loads `catalogue/<locale>.fbs` through
//! the package stream (memory, then the persistent IndexedDB store, then the
//! network; Electron reads its local content), verifies it, installs the
//! embedded `S2cCatalogue` exactly like an in-band one and names its hash in
//! the login. The server then skips the ~1.9 MB in-band catalogue; a stale
//! asset (another server version) gets the in-band frame, which replaces it.
//!
//! - an in-band catalogue (the server's differs from the asset) is kept in
//!   IndexedDB (`catalogue_cache`) against the asset's hash; while the asset
//!   is unchanged, the next login installs it and names its hash, so a
//!   server-only release costs one download per client, not one per login;
//! - no asset in this build (not in the content index, or 404): log in
//!   with hash 0 (or a remembered in-band hash), the server sends the
//!   in-band catalogue as for old clients;
//! - an asset that fails verification or decoding: fail closed, refuse to
//!   log in with a clear message.

use xlqy_core::i18n::Locale;

use super::catalogue_cache;
use super::deadline::within;
use super::package_source::stream;
use super::{clog, dispatch_s2c, SESSION_INBOX};

/// How long a login waits for the remembered catalogue: without it the server
/// only sends its own again.
const REMEMBERED_WAIT_MS: i32 = 2_000;

/// Load and verify `locale`'s asset, then install the catalogue the server
/// most likely has: the remembered in-band one when it was received against
/// this same asset, else the asset. Returns the hash to name in the login
/// (0 when the build has no asset and nothing is remembered), or the refusal
/// message.
async fn prepare(locale: Locale) -> Result<u64, String> {
    let path = xlqy_wire::catalogue_asset::asset_path(locale);
    let bytes = match stream::file_after_store(path).await {
        Ok(bytes) => Some(bytes),
        Err(error) => {
            clog(&format!(
                "[catalogue] {path}: no asset ({error:?}); in-band catalogue"
            ));
            None
        }
    };
    let verified = match bytes
        .as_deref()
        .map(|bytes| xlqy_wire::catalogue_asset::decode_asset(bytes, locale))
    {
        Some(Ok(verified)) => Some(verified),
        Some(Err(rejection)) => {
            clog(&format!("[catalogue] {path}: refused {rejection:?}"));
            return Err(
                xlqy_core::i18n::tr_ui("游戏数据文件校验失败，请刷新页面或重新安装游戏").to_owned(),
            );
        }
        None => None,
    };
    let asset_hash = verified.map_or(0, |(hash, _)| hash);
    PREPARED.with(|prepared| prepared.set(Some((locale, asset_hash))));
    let remembered = within(REMEMBERED_WAIT_MS, catalogue_cache::load(locale)).await;
    if remembered.is_none() {
        clog("[catalogue] IndexedDB does not answer: logging in without the remembered one");
    }
    if let Some(record) = remembered.flatten() {
        if let Some((hash, frame)) =
            xlqy_wire::catalogue_asset::decode_in_band_record(&record, locale, asset_hash)
        {
            dispatch_s2c(frame);
            clog(&format!(
                "[catalogue] {path}: installed remembered in-band {hash:016x} ({} bytes; asset {asset_hash:016x})",
                frame.len()
            ));
            return Ok(hash);
        }
    }
    if let Some((hash, frame)) = verified {
        dispatch_s2c(frame);
        clog(&format!(
            "[catalogue] {path}: installed {hash:016x} ({} bytes)",
            frame.len()
        ));
    }
    Ok(asset_hash)
}

/// Remember an in-band catalogue the server sent on the open socket (its
/// catalogue differs from the one this client named), so the next login can
/// name it instead of downloading it again. Other frames are ignored.
pub(super) fn remember_in_band(frame: &[u8]) {
    if !xlqy_wire::catalogue_asset::is_catalogue_frame(frame) {
        return;
    }
    let Some((locale, asset_hash)) = PREPARED.with(std::cell::Cell::get) else {
        return;
    };
    let record = xlqy_wire::catalogue_asset::encode_in_band_record(locale, asset_hash, frame);
    let hash = xlqy_wire::catalogue_asset::content_hash(frame);
    wasm_bindgen_futures::spawn_local(async move {
        match catalogue_cache::save(locale, record).await {
            Ok(()) => clog(&format!(
                "[catalogue] remembered in-band {hash:016x} for the next login"
            )),
            Err(error) => clog(&format!(
                "[catalogue] in-band {hash:016x} not remembered ({error:?})"
            )),
        }
    });
}

thread_local! {
    /// The locale and asset hash of the last preparation: an in-band
    /// catalogue that follows is remembered against them.
    static PREPARED: std::cell::Cell<Option<(Locale, u64)>> = const { std::cell::Cell::new(None) };
    /// The connection attempt whose catalogue is being prepared; a newer
    /// connect or a disconnect makes an older preparation stale.
    static ATTEMPT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn next_attempt() -> u64 {
    ATTEMPT.with(|attempt| {
        attempt.set(attempt.get().wrapping_add(1));
        attempt.get()
    })
}

/// Forget a preparation still in flight (the connection was dropped).
pub(super) fn cancel() {
    next_attempt();
}

/// Install `locale`'s catalogue asset first, then `open` the socket that
/// logs in naming its hash, or refuse to log in when the asset is bad.
///
/// The asset is loaded before the socket opens, never while it is open:
/// on a slow link the ~1.9 MB download left an open socket without a login
/// frame for longer than the reconnect attempt limit (10 s), so a
/// remembered login or reconnect closed it before logging in and retried
/// forever (2026-11-23).
pub(super) fn prepare_then(open: impl FnOnce(u64) + 'static) {
    let attempt = next_attempt();
    let locale = crate::runtime::locale_pref::login_locale();
    wasm_bindgen_futures::spawn_local(async move {
        let prepared = prepare(locale).await;
        if ATTEMPT.with(|current| current.get()) != attempt {
            return;
        }
        match prepared {
            Ok(hash) => open(hash),
            Err(reason) => {
                super::link::set_conn(crate::runtime::inbox::ConnStatus::Lost);
                let mut inbox = SESSION_INBOX.lock().unwrap();
                inbox.push(xlqy_app::SessionEvent::LoginFailed(reason));
            }
        }
    });
}

/// In-game language switch: install the new locale's asset first, so the
/// server can skip re-sending the catalogue (`C2sSetLocale.catalogue_hash`).
pub fn send_set_locale(locale: Locale) {
    wasm_bindgen_futures::spawn_local(async move {
        let hash = prepare(locale).await.unwrap_or(0);
        super::send_bytes(&xlqy_wire::i18n_link::encode_set_locale_with_catalogue(locale, hash));
    });
}
