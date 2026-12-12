//! Which platform the page runs on, for the asset stream: the Electron
//! desktop shell (reading its local content directory, or a remote asset
//! origin through its disk cache) or a plain browser tab.
//!
//! The shell marks its page with `desktop-shell=electron` and says where
//! package files come from with `asset-source=local|remote`. This replaces
//! reading `asset-store=off` as "local disk": that flag only turns the
//! page's IndexedDB copy off (the shell also sets it for remote assets).

#[cfg(any(target_arch = "wasm32", test))]
mod parse;

#[cfg(any(target_arch = "wasm32", test))]
pub(crate) use parse::parse_platform;

/// Where this page's package files come from.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Platform {
    /// A browser tab: the static origin (CDN) through fetch, retries,
    /// mirrors, packs and the IndexedDB store.
    Web,
    /// The desktop shell with its installed content directory: local disk,
    /// read through the shell's preload bridge.
    DesktopLocal,
    /// The desktop shell streaming assets from a remote origin
    /// (`--asset-origin`): network semantics, cached by the shell.
    DesktopRemote,
}

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
impl Platform {
    /// Package files are local disk reads (no network, no content index).
    pub(crate) fn local_content(self) -> bool {
        self == Self::DesktopLocal
    }
}

/// This page's platform, parsed once.
#[cfg(target_arch = "wasm32")]
pub(crate) fn current() -> Platform {
    static PLATFORM: std::sync::LazyLock<Platform> = std::sync::LazyLock::new(|| {
        let search = web_sys::window()
            .and_then(|window| window.location().search().ok())
            .unwrap_or_default();
        parse_platform(
            super::query_param(&search, "desktop-shell").as_deref(),
            super::query_param(&search, "asset-source").as_deref(),
        )
    });
    *PLATFORM
}

#[cfg(test)]
mod tests;
