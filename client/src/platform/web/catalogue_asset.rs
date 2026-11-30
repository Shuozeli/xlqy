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
//! - no asset in this build (not in the content index, or 404): log in
//!   with hash 0, the server sends the in-band catalogue as for old clients;
//! - an asset that fails verification or decoding: fail closed, refuse to
//!   log in with a clear message.

use xlqy_core::i18n::Locale;

use super::package_source::stream;
use super::{clog, dispatch_s2c, SESSION_INBOX};

/// Load, verify and install `locale`'s asset; its hash, 0 when the build has
/// none, or the refusal message.
async fn prepare(locale: Locale) -> Result<u64, String> {
    let path = xlqy_wire::catalogue_asset::asset_path(locale);
    let bytes = match stream::file_after_store(path).await {
        Ok(bytes) => bytes,
        Err(error) => {
            clog(&format!("[catalogue] {path}: no asset ({error:?}); in-band catalogue"));
            return Ok(0);
        }
    };
    match xlqy_wire::catalogue_asset::decode_asset(&bytes, locale) {
        Ok((hash, frame)) => {
            dispatch_s2c(frame);
            clog(&format!("[catalogue] {path}: installed {hash:016x} ({} bytes)", frame.len()));
            Ok(hash)
        }
        Err(rejection) => {
            clog(&format!("[catalogue] {path}: refused {rejection:?}"));
            Err(xlqy_core::i18n::tr_ui("游戏数据文件校验失败，请刷新页面或重新安装游戏").to_owned())
        }
    }
}

thread_local! {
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
