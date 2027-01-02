//! i18n Phase 0 in the web client: the chosen locale goes out with the login
//! and the login catalogue's display names replace item and NPC names in the
//! view only (commands still address slots and rows).

use super::*;
use crate::testing::{world_snapshot, SnapItemSpec};
use xlqy_core::i18n::Locale;

const OLD_CHEN: Placed = Placed {
    id: "npc-chen",
    name: "陈老汉",
    x: 1_100,
    y: 1_000,
};

fn catalogue(pairs: &[(&str, &str)]) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::new();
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
    let body = p::S2cCatalogue::create(
        &mut b,
        &p::S2cCatalogueArgs {
            display_names: names,
            ..Default::default()
        },
    );
    crate::testing::finish(b, p::AnyS2c::S2cCatalogue, body.as_union_value())
}

fn login_frame(locale: Option<Locale>) -> Vec<u8> {
    let mut client = WebClient::new(None);
    if let Some(locale) = locale {
        client.set_locale(locale);
    }
    client.dispatch(WebUiEvent::EditAccount("webplayer".into()));
    client.dispatch(WebUiEvent::SubmitLogin);
    client.on_open();
    client.next_outgoing().expect("login frame")
}

fn bag_view(pairs: &[(&str, &str)]) -> Vec<String> {
    let mut client = WebClient::new(None);
    client.dispatch(WebUiEvent::EditAccount("webplayer".into()));
    client.dispatch(WebUiEvent::EditPassword("secret".into()));
    client.dispatch(WebUiEvent::SubmitLogin);
    client.on_open();
    client.on_message(&login_ok(&["网页角色"]));
    client.dispatch(WebUiEvent::EnterGame);
    client.on_message(&catalogue(pairs));
    let bag = [SnapItemSpec {
        slot: 0,
        name: "金创药",
        icon: "",
        qty: 3,
    }];
    client.on_message(&world_snapshot("网页角色", p::ClientKind::Web, &[], &bag));
    let sheet = crate::projection::project_app(&client).sheet.expect("in world");
    sheet.bag.into_iter().map(|row| row.name).collect()
}

#[test]
fn english_choice_goes_out_with_the_login() {
    // Arrange
    let locale = Some(Locale::En);

    // Act
    let frame = login_frame(locale);

    // Assert
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frame).unwrap();
    assert_eq!(wrapper.msg_as_c2s_login().unwrap().locale(), p::Locale::En);
}

#[test]
fn default_login_is_chinese() {
    // Arrange
    let locale = None;

    // Act
    let frame = login_frame(locale);

    // Assert
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frame).unwrap();
    assert_eq!(wrapper.msg_as_c2s_login().unwrap().locale(), p::Locale::ZhCn);
}

#[test]
fn english_catalogue_names_replace_bag_item_names() {
    // Arrange
    let pairs = [("金创药", "Wound Salve")];

    // Act
    let names = bag_view(&pairs);

    // Assert
    assert_eq!(names, vec!["Wound Salve"]);
}

#[test]
fn chinese_catalogue_keeps_identity_item_names() {
    // Arrange
    let pairs = [];

    // Act
    let names = bag_view(&pairs);

    // Assert
    assert_eq!(names, vec!["金创药"]);
}

#[test]
fn switching_back_to_chinese_clears_the_english_name_table() {
    // Arrange: an English session (the bag shows the English name).
    let mut client = WebClient::new(None);
    client.dispatch(WebUiEvent::EditAccount("webplayer".into()));
    client.dispatch(WebUiEvent::EditPassword("secret".into()));
    client.dispatch(WebUiEvent::SubmitLogin);
    client.on_open();
    client.on_message(&login_ok(&["网页角色"]));
    client.dispatch(WebUiEvent::EnterGame);
    client.on_message(&catalogue(&[("金创药", "Wound Salve")]));
    let bag = [SnapItemSpec {
        slot: 0,
        name: "金创药",
        icon: "",
        qty: 3,
    }];
    client.on_message(&world_snapshot("网页角色", p::ClientKind::Web, &[], &bag));
    let bag_names = |client: &WebClient| -> Vec<String> {
        let sheet = crate::projection::project_app(client).sheet.expect("in world");
        sheet.bag.into_iter().map(|row| row.name).collect()
    };
    let english = bag_names(&client);

    // Act: `C2sSetLocale` back to Chinese re-sends a catalogue without names.
    client.on_message(&catalogue(&[]));

    // Assert
    assert_eq!(english, ["Wound Salve"]);
    assert_eq!(bag_names(&client), ["金创药"]);
    assert!(client.display_names().is_empty());
}

#[test]
fn english_catalogue_names_replace_nearby_npc_names_only_in_the_view() {
    // Arrange
    let mut client = in_world(&[OLD_CHEN], &[]);

    // Act
    client.on_message(&catalogue(&[("陈老汉", "Old Chen")]));

    // Assert
    let view = crate::projection::project_app(&client).play.unwrap();
    assert_eq!(view.navigation.nearby[0].name, "Old Chen");
    assert_eq!(client.nearby_npc_targets()[0].name, "陈老汉");
}

fn in_game_client() -> WebClient {
    let mut client = WebClient::new(None);
    client.dispatch(WebUiEvent::EditAccount("webplayer".into()));
    client.dispatch(WebUiEvent::EditPassword("secret".into()));
    client.dispatch(WebUiEvent::SubmitLogin);
    client.on_open();
    client.on_message(&login_ok(&["网页角色"]));
    client.dispatch(WebUiEvent::EnterGame);
    client.on_message(&world_snapshot("网页角色", p::ClientKind::Web, &[], &[]));
    while client.next_outgoing().is_some() {}
    client
}

fn set_locale_frames(client: &mut WebClient) -> Vec<p::Locale> {
    std::iter::from_fn(|| client.next_outgoing())
        .filter_map(|frame| {
            let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frame).ok()?;
            wrapper.msg_as_c2s_set_locale().map(|m| m.locale())
        })
        .collect()
}

#[test]
fn switching_language_in_game_tells_the_server_at_once() {
    // Arrange
    let mut client = in_game_client();

    // Act
    client.set_locale(Locale::En);

    // Assert
    assert_eq!(set_locale_frames(&mut client), [p::Locale::En]);
    assert_eq!(client.locale(), Locale::En);
    client.set_locale(Locale::ZhCn);
}

#[test]
fn choosing_the_current_language_in_game_sends_nothing() {
    // Arrange
    let mut client = in_game_client();

    // Act
    client.set_locale(Locale::ZhCn);

    // Assert
    assert!(set_locale_frames(&mut client).is_empty());
}

#[test]
fn choosing_a_language_before_login_waits_for_the_login() {
    // Arrange
    let mut client = WebClient::new(None);

    // Act
    client.set_locale(Locale::En);

    // Assert
    assert!(set_locale_frames(&mut client).is_empty());
    client.set_locale(Locale::ZhCn);
}

#[test]
fn english_task_page_shows_the_quest_title_from_the_name_table() {
    // Arrange
    let mut client = in_game_client();
    client.on_message(&catalogue(&[("陈老汉", "Old Chen")]));
    let world = client.world().expect("in world").clone();
    let mut world = world;
    world.quests.push(xlqy_core::world::Quest {
        title: "除妖".into(),
        npc: "陈老汉".into(),
        status: "进行中".into(),
        ..Default::default()
    });

    // Act
    let view = crate::projection::project_tasks(&world, client.display_names());

    // Assert
    assert_eq!(view.npcs, ["Old Chen"]);
    assert_eq!(view.titles, ["除妖"]);
}

#[test]
fn top_ten_panel_opens_english_ranking_title_in_an_english_session() {
    // Arrange
    let mut client = in_world(&[], &[]);
    let frame = crate::testing::task_panel(p::TaskPanelKind::TopTen, "", "npc-1");

    // Act
    xlqy_core::i18n::with_ui_locale(Locale::En, || client.on_message(&frame));

    // Assert
    let extras = xlqy_core::i18n::with_ui_locale(Locale::En, || {
        crate::projection::project_extras(&client).unwrap()
    });
    assert!(extras.ranking.open);
    assert_ne!(extras.ranking.title, "等级排行榜");
}

#[test]
fn the_stored_gold_notice_reads_english_in_an_english_session() {
    // Arrange
    let mut client = in_world(&[], &[]);
    let frame = crate::testing::currency_result("store-gold", 5, 120);

    // Act
    xlqy_core::i18n::with_ui_locale(Locale::En, || client.on_message(&frame));

    // Assert
    assert_eq!(notices(&client), ["Storage Money updated: 120"]);
}
