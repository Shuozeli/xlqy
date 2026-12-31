//! The player's display language (i18n, design §3.1).
//!
//! - Desktop (launcher -> Electron -> this WASM): an explicit launcher
//!   界面语言 setting reaches the page as `?locale=zh|en`; it is remembered
//!   in `localStorage` (`xlqy.locale`) for later starts without the argument.
//! - Graphical browser build: `?locale=` once, then the remembered choice.
//! - Native desktop: the launcher's `--locale=zh|en`, else the choice stored
//!   by the desktop shell; scripted runs read `XLQY_LOCALE`.
//! - In game: the 系统设置 language buttons ([`choose`]) switch at once and
//!   are remembered the same way.
//!
//! Nothing chosen means the system / browser language: Chinese for `zh-*`,
//! English otherwise (`navigator.language`, which Electron takes from the
//! OS; `LANG` on native builds). The language is sent with each login and
//! selects the UI tables.

use xlqy_core::i18n::Locale;
#[cfg(not(target_arch = "wasm32"))]
use xlqy_desktop_shell::StoredValue;

/// The login frame for the chosen language with an explicit per-attempt resume
/// token so an async socket open never reads credentials from a newer attempt.
/// `catalogue_hash` names the verified catalogue asset installed for that
/// language (0 = none: the server sends the in-band catalogue).
pub(crate) fn encode_login_with_resume(
    account: &str,
    password: &str,
    resume_token: Option<&xlqy_app::ResumeToken>,
    version: u32,
    client: xlqy_core::OnlineClient,
    catalogue_hash: u64,
) -> Vec<u8> {
    let locale = login_locale();
    // An automatic reconnect logs in with its resume token, never a password.
    if let Some(token) = resume_token {
        return xlqy_wire::resume_link::encode_resume_with_catalogue(
            &token.0,
            version,
            client,
            locale,
            catalogue_hash,
        );
    }
    xlqy_wire::i18n_link::encode_login_with_catalogue(
        account,
        password,
        version,
        client,
        locale,
        catalogue_hash,
    )
}

/// The language the next login uses; also selects the UI language.
pub(crate) fn login_locale() -> Locale {
    let locale = chosen();
    xlqy_core::i18n::set_ui_locale(locale);
    locale
}

/// Applies the chosen language at startup, before the first frame: the
/// login and character screens are drawn before any login frame is
/// encoded, so without this they stayed Chinese (and loaded the Chinese
/// panels) for an English `?locale=en` / browser-language session.
pub(crate) fn apply_at_startup() {
    xlqy_core::i18n::set_ui_locale(chosen());
}

/// In-game switch: the UI language changes now and the choice is
/// remembered. The server (`C2sSetLocale`) re-sends the task log and open
/// dialogue, and the localized catalogue unless the client installed its asset.
pub(crate) fn choose(locale: Locale) {
    xlqy_core::i18n::set_ui_locale(locale);
    remember(locale);
    crate::net::send_set_locale(locale);
}

/// An explicit argument wins over the remembered choice, which wins over
/// the system language; anything that is not a known language is ignored.
pub(crate) fn resolve(
    argument: Option<&str>,
    remembered: Option<&str>,
    system: Option<&str>,
) -> Locale {
    argument
        .and_then(Locale::from_code)
        .or_else(|| remembered.and_then(Locale::from_code))
        .or_else(|| system.map(system_locale))
        .unwrap_or_default()
}

/// The default for a system language tag: Chinese for `zh*`, else English.
pub(crate) fn system_locale(tag: &str) -> Locale {
    if tag.to_ascii_lowercase().starts_with("zh") {
        Locale::ZhCn
    } else {
        Locale::En
    }
}

#[cfg(target_arch = "wasm32")]
const STORAGE_KEY: &str = "xlqy.locale";

#[cfg(target_arch = "wasm32")]
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

#[cfg(target_arch = "wasm32")]
fn remember(locale: Locale) {
    if let Some(storage) = storage() {
        // Private mode or blocked storage only loses the convenience.
        let _ = storage.set_item(STORAGE_KEY, locale.code());
    }
}

#[cfg(target_arch = "wasm32")]
fn chosen() -> Locale {
    let Some(window) = web_sys::window() else {
        return Locale::default();
    };
    let argument = window.location().search().ok().and_then(|search| {
        search
            .trim_start_matches('?')
            .split('&')
            .find_map(|pair| pair.strip_prefix("locale=").map(str::to_owned))
    });
    let remembered = storage().and_then(|storage| storage.get_item(STORAGE_KEY).ok().flatten());
    let system = window.navigator().language();
    let locale = resolve(
        argument.as_deref(),
        remembered.as_deref(),
        system.as_deref(),
    );
    if argument.as_deref().and_then(Locale::from_code).is_some() {
        remember(locale);
    }
    locale
}

#[cfg(not(target_arch = "wasm32"))]
fn remember(locale: Locale) {
    crate::net::desktop_shell::store(StoredValue::Locale, Some(locale.code()));
}

#[cfg(not(target_arch = "wasm32"))]
fn chosen() -> Locale {
    use crate::net::desktop_shell;
    if desktop_shell::is_running() {
        let argument = desktop_shell::locale_argument();
        let remembered = desktop_shell::load(StoredValue::Locale);
        let system = desktop_shell::system_language();
        let locale = resolve(argument.as_deref(), remembered.as_deref(), system.as_deref());
        if argument.is_some() {
            remember(locale);
        }
        return locale;
    }
    let system = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|key| std::env::var(key).ok().filter(|value| !value.is_empty()));
    resolve(
        std::env::var("XLQY_LOCALE").ok().as_deref(),
        None,
        system.as_deref(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_known_is_chinese() {
        // Arrange
        let (argument, remembered, system) = (None, None, None);

        // Act
        let locale = resolve(argument, remembered, system);

        // Assert
        assert_eq!(locale, Locale::ZhCn);
    }

    #[test]
    fn launcher_argument_wins_over_the_remembered_choice() {
        // Arrange
        let (argument, remembered) = (Some("en"), Some("zh"));

        // Act
        let locale = resolve(argument, remembered, Some("zh-CN"));

        // Assert
        assert_eq!(locale, Locale::En);
    }

    #[test]
    fn unknown_argument_keeps_the_remembered_choice() {
        // Arrange
        let (argument, remembered) = (Some("klingon"), Some("en"));

        // Act
        let locale = resolve(argument, remembered, Some("zh-CN"));

        // Assert
        assert_eq!(locale, Locale::En);
    }

    #[test]
    fn first_run_follows_the_system_language() {
        // Arrange
        let systems = ["zh-CN", "zh-TW", "en-US", "fr-FR"];

        // Act
        let locales: Vec<Locale> = systems
            .iter()
            .map(|system| resolve(None, None, Some(system)))
            .collect();

        // Assert
        assert_eq!(
            locales,
            [Locale::ZhCn, Locale::ZhCn, Locale::En, Locale::En]
        );
    }

    #[test]
    fn remembered_choice_wins_over_the_system_language() {
        // Arrange
        let (remembered, system) = (Some("zh"), Some("en-US"));

        // Act
        let locale = resolve(None, remembered, system);

        // Assert
        assert_eq!(locale, Locale::ZhCn);
    }
}
