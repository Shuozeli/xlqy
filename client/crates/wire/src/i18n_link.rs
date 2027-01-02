//! i18n Phase 0 on the wire: the session locale sent with `C2sLogin` /
//! `C2sRegister`, and the `S2cCatalogue.display_names` name table (kept out
//! of the size-pinned `decode.rs`).

use flatbuffers::FlatBufferBuilder;
use xlqy_core::i18n::{DisplayNames, Locale};

use crate::decode::finish_c2s;
use crate::proto::wrapper::xlqy3::proto as p;

fn wire_locale(locale: Locale) -> p::Locale {
    p::Locale(locale.wire_value())
}

/// C2s `Login` carrying the player's display language.
pub fn encode_login_localized(
    account: &str,
    password: &str,
    version: u32,
    client: xlqy_core::OnlineClient,
    locale: Locale,
) -> Vec<u8> {
    encode_login_with_catalogue(account, password, version, client, locale, 0)
}

/// [`encode_login_localized`] with the hash of the verified catalogue asset
/// the client installed (`crate::catalogue_asset`; 0 = none: the server then
/// sends the in-band catalogue).
pub fn encode_login_with_catalogue(
    account: &str,
    password: &str,
    version: u32,
    client: xlqy_core::OnlineClient,
    locale: Locale,
    catalogue_hash: u64,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let acc = b.create_string(account);
    let pw = b.create_string(password);
    let m = p::C2sLogin::create(
        &mut b,
        &p::C2sLoginArgs {
            inventory_deltas: true,
            account: Some(acc),
            password: Some(pw),
            version,
            client_kind: p::ClientKind(client.wire_value()),
            locale: wire_locale(locale),
            catalogue_hash,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sLogin, m.as_union_value())
}

/// C2s `Register` carrying the player's display language.
pub fn encode_register_localized(
    account: &str,
    password: &str,
    version: u32,
    client: xlqy_core::OnlineClient,
    locale: Locale,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let acc = b.create_string(account);
    let pw = b.create_string(password);
    let m = p::C2sRegister::create(
        &mut b,
        &p::C2sRegisterArgs {
            inventory_deltas: true,
            account: Some(acc),
            password: Some(pw),
            version,
            client_kind: p::ClientKind(client.wire_value()),
            locale: wire_locale(locale),
            ..Default::default()
        },
    );
    finish_c2s(b, p::AnyC2s::C2sRegister, m.as_union_value())
}

/// C2s `SetLocale`: switch the display language in game. The server
/// re-sends the catalogue (name table), the task log and an open dialogue.
pub fn encode_set_locale(locale: Locale) -> Vec<u8> {
    encode_set_locale_with_catalogue(locale, 0)
}

/// [`encode_set_locale`] naming the verified catalogue asset of `locale`
/// the caller installed just before (0 = none: the server re-sends the
/// in-band catalogue).
pub fn encode_set_locale_with_catalogue(locale: Locale, catalogue_hash: u64) -> Vec<u8> {
    let mut b = FlatBufferBuilder::with_capacity(48);
    let m = p::C2sSetLocale::create(
        &mut b,
        &p::C2sSetLocaleArgs {
            locale: wire_locale(locale),
            catalogue_hash,
        },
    );
    finish_c2s(b, p::AnyC2s::C2sSetLocale, m.as_union_value())
}

/// The name table of a decoded catalogue (empty for Chinese sessions).
pub fn catalogue_display_names(catalogue: &p::S2cCatalogue<'_>) -> DisplayNames {
    DisplayNames::from_pairs(
        catalogue
            .display_names()
            .into_iter()
            .flatten()
            .map(|pair| {
                (
                    pair.source().unwrap_or("").to_owned(),
                    pair.display().unwrap_or("").to_owned(),
                )
            }),
    )
}

/// The name table of a raw `S2cCatalogue` frame; `None` for other frames.
pub fn display_names_of_frame(frame: &[u8]) -> Option<DisplayNames> {
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(frame).ok()?;
    wrapper
        .msg_as_s2c_catalogue()
        .map(|catalogue| catalogue_display_names(&catalogue))
}

/// Decode hook: every login catalogue replaces the process name table used
/// by the Bevy client's presentation (`xlqy_core::i18n::display_name`).
pub(crate) fn install_catalogue_names<T>(catalogue: &p::S2cCatalogue<'_>, decoded: T) -> T {
    xlqy_core::i18n::install_display_names(catalogue_display_names(catalogue));
    decoded
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalogue_frame(pairs: &[(&str, &str)]) -> Vec<u8> {
        let mut b = FlatBufferBuilder::new();
        let offsets: Vec<_> = pairs
            .iter()
            .map(|(source, display)| {
                let source = b.create_string(source);
                let display = b.create_string(display);
                p::TextPair::create(
                    &mut b,
                    &p::TextPairArgs {
                        source: Some(source),
                        display: Some(display),
                    },
                )
            })
            .collect();
        let names = (!pairs.is_empty()).then(|| b.create_vector(&offsets));
        let catalogue = p::S2cCatalogue::create(
            &mut b,
            &p::S2cCatalogueArgs {
                display_names: names,
                ..Default::default()
            },
        );
        let wrapper = p::S2cWrapper::create(
            &mut b,
            &p::S2cWrapperArgs {
                msg_type: p::AnyS2c::S2cCatalogue,
                msg: Some(catalogue.as_union_value()),
            },
        );
        b.finish_size_prefixed(wrapper, None);
        b.finished_data().to_vec()
    }

    #[test]
    fn login_round_trips_the_english_locale() {
        // Arrange
        let frame = encode_login_localized("a", "b", 1, xlqy_core::OnlineClient::Web, Locale::En);

        // Act
        let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frame).unwrap();

        // Assert
        let login = wrapper.msg_as_c2s_login().unwrap();
        assert_eq!(login.locale(), p::Locale::En);
        assert_eq!(login.client_kind(), p::ClientKind::Web);
    }

    #[test]
    fn registration_carries_the_chinese_locale() {
        // Arrange
        let frame =
            encode_register_localized("a", "b", 1, xlqy_core::OnlineClient::Web, Locale::ZhCn);

        // Act
        let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frame).unwrap();

        // Assert
        assert_eq!(wrapper.msg_as_c2s_register().unwrap().locale(), p::Locale::ZhCn);
    }

    #[test]
    fn english_catalogue_frame_yields_its_name_table() {
        // Arrange
        let frame = catalogue_frame(&[("金创药", "Wound Salve"), ("陈老汉", "Old Chen")]);

        // Act
        let names = display_names_of_frame(&frame).expect("catalogue frame");

        // Assert
        assert_eq!(names.display("金创药"), "Wound Salve");
        assert_eq!(names.display("陈老汉"), "Old Chen");
    }

    #[test]
    fn chinese_catalogue_frame_has_no_names() {
        // Arrange
        let frame = catalogue_frame(&[]);

        // Act
        let names = display_names_of_frame(&frame).expect("catalogue frame");

        // Assert
        assert!(names.is_empty());
    }
}
