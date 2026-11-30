//! The audio port. On the web build one HTML audio element plays the
//! current MP3 (the original streams MP3 through KmMpgMusic); the native
//! build has no music output.
//!
//! The track's bytes come through the on-demand asset stream (so a returning
//! player reads them from the persistent store, not the network) and play
//! from an object URL. A track that cannot be loaded stays silent.

#[cfg(target_arch = "wasm32")]
mod web {
    use std::cell::{Cell, RefCell};

    struct Playing {
        audio: web_sys::HtmlAudioElement,
        object_url: String,
    }

    thread_local! {
        static CURRENT: RefCell<Option<Playing>> = const { RefCell::new(None) };
        /// Bumped by every play/stop; a load that finishes late is dropped.
        static GENERATION: Cell<u64> = const { Cell::new(0) };
    }

    /// A paused media element still owns its resource and may keep fetching
    /// ranges of it (buffering, metadata), so revoking the object URL while
    /// it is the element's `src` makes that fetch fail with
    /// `net::ERR_FILE_NOT_FOUND`. Drop the element's resource first (the HTML
    /// spec's way: remove `src`, then `load()`), then revoke.
    fn detach(audio: &web_sys::HtmlAudioElement) {
        let _ = audio.pause();
        let _ = audio.remove_attribute("src");
        audio.load();
    }

    fn release() -> u64 {
        CURRENT.with(|current| {
            if let Some(old) = current.borrow_mut().take() {
                detach(&old.audio);
                let _ = web_sys::Url::revoke_object_url(&old.object_url);
            }
        });
        GENERATION.with(|generation| {
            generation.set(generation.get() + 1);
            generation.get()
        })
    }

    pub fn play(url: &str) {
        let generation = release();
        let reference = url.to_owned();
        wasm_bindgen_futures::spawn_local(async move {
            let Some(object_url) = crate::net::object_url(&reference).await else {
                crate::net::clog(&format!("[music] {reference}: unavailable"));
                return;
            };
            if GENERATION.with(Cell::get) != generation {
                let _ = web_sys::Url::revoke_object_url(&object_url);
                return;
            }
            let Ok(audio) = web_sys::HtmlAudioElement::new_with_src(&object_url) else {
                let _ = web_sys::Url::revoke_object_url(&object_url);
                return;
            };
            audio.set_volume(0.6);
            // Awaiting the play promise handles its rejection: a pause before
            // playback starts (AbortError) or the autoplay policy
            // (NotAllowedError) is expected, not an uncaught page error.
            if let Ok(started) = audio.play() {
                wasm_bindgen_futures::spawn_local(async move {
                    let _ = wasm_bindgen_futures::JsFuture::from(started).await;
                });
            }
            CURRENT.with(|current| *current.borrow_mut() = Some(Playing { audio, object_url }));
        });
    }

    pub fn stop() {
        release();
    }

    pub fn ended() -> bool {
        CURRENT.with(|current| {
            current
                .borrow()
                .as_ref()
                .is_some_and(|playing| playing.audio.ended())
        })
    }
}

#[cfg(target_arch = "wasm32")]
pub use web::{ended, play, stop};

#[cfg(not(target_arch = "wasm32"))]
pub fn play(_url: &str) {}

#[cfg(not(target_arch = "wasm32"))]
pub fn stop() {}

#[cfg(not(target_arch = "wasm32"))]
pub fn ended() -> bool {
    false
}
