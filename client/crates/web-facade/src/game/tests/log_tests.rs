//! 日志: page requests, pages, filters and live entries through the facade.

use xlqy_core::player_log::LogCategory;
use xlqy_core::world::ItemDef;
use xlqy_wire::S2cKind;

use super::*;
use crate::game::LogAction;
use crate::GameEvent;

struct Row {
    seq: u64,
    category: LogCategory,
    kind: u8,
    subject: &'static str,
}

fn entry(seq: u64, category: LogCategory, kind: u8, subject: &'static str) -> Row {
    Row {
        seq,
        category,
        kind,
        subject,
    }
}

fn rows<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    entries: &[Row],
) -> flatbuffers::WIPOffset<
    flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<p::PlayerLogEntry<'a>>>,
> {
    let rows: Vec<_> = entries
        .iter()
        .map(|row| {
            let text = b.create_string(&format!("第{}条", row.seq));
            let subject = b.create_string(row.subject);
            p::PlayerLogEntry::create(
                b,
                &p::PlayerLogEntryArgs {
                    seq: row.seq,
                    at_unix_ms: 1_790_000_000_000 + row.seq,
                    category: p::PlayerLogCategory(row.category.wire_value()),
                    kind: p::PlayerLogKind(row.kind),
                    text: Some(text),
                    subject: Some(subject),
                    quantity: 1,
                    ..Default::default()
                },
            )
        })
        .collect();
    b.create_vector(&rows)
}

/// A size-prefixed `S2cPlayerLogPage`.
fn page(request_before_seq: u64, category: LogCategory, entries: Vec<Row>, next: u64) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let entries = rows(&mut b, &entries);
    let page = p::S2cPlayerLogPage::create(
        &mut b,
        &p::S2cPlayerLogPageArgs {
            entries: Some(entries),
            request_before_seq,
            category: p::PlayerLogCategory(category.wire_value()),
            next_before_seq: next,
            ..Default::default()
        },
    );
    crate::testing::finish(b, p::AnyS2c::S2cPlayerLogPage, page.as_union_value())
}

/// A size-prefixed `S2cPlayerLogAppend`.
fn append(entries: Vec<Row>) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let entries = rows(&mut b, &entries);
    let body = p::S2cPlayerLogAppend::create(
        &mut b,
        &p::S2cPlayerLogAppendArgs {
            entries: Some(entries),
        },
    );
    crate::testing::finish(b, p::AnyS2c::S2cPlayerLogAppend, body.as_union_value())
}

fn log_view(client: &WebClient) -> crate::projection::LogView {
    crate::projection::project_app(client)
        .play
        .expect("in world")
        .log
}

fn requests(frames: &[Vec<u8>]) -> Vec<(u64, u16, u8)> {
    frames
        .iter()
        .filter_map(|frame| {
            let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(frame).ok()?;
            let request = wrapper.msg_as_c2s_player_log_request()?;
            Some((request.before_seq(), request.limit(), request.category().0))
        })
        .collect()
}

fn log(client: &mut WebClient, action: LogAction) -> Vec<Vec<u8>> {
    game(client, GameEvent::Log(action));
    drain(client)
}

/// In the world with a catalogue that knows 金创药's icon.
fn client_with_items() -> WebClient {
    let mut client = WebClient::new(None);
    client.dispatch(WebUiEvent::EditAccount("webplayer".into()));
    client.dispatch(WebUiEvent::EditPassword("secret".into()));
    client.dispatch(WebUiEvent::SubmitLogin);
    client.on_open();
    client.on_message(&login_ok(&["网页角色"]));
    client.dispatch(WebUiEvent::EnterGame);
    let potion = ItemDef {
        name: "金创药".into(),
        visual_asset_id: "item-visual/00112233445566aa".into(),
        ..ItemDef::default()
    };
    client.receive_frame(S2cKind::Catalogue(
        vec![potion],
        Vec::new(),
        Default::default(),
        Vec::new(),
        Vec::new(),
    ));
    client.on_message(&placed_world(MAP, (1_000, 1_000), &[], &[]));
    drain(&mut client);
    client
}

#[test]
fn opening_the_log_requests_the_newest_page_once() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    let first = log(&mut client, LogAction::Open);
    let again = log(&mut client, LogAction::Open);

    // Assert
    assert_eq!(requests(&first), [(0, 30, 0)]);
    assert!(again.is_empty());
    assert!(log_view(&client).loading);
}

#[test]
fn a_page_projects_text_category_time_and_item_icon() {
    // Arrange
    let mut client = client_with_items();
    log(&mut client, LogAction::Open);
    let entries = vec![
        entry(9, LogCategory::Drop, 2, "金创药"),
        entry(8, LogCategory::Combat, 1, "金创药"),
    ];

    // Act
    client.on_message(&page(0, LogCategory::All, entries, 8));

    // Assert
    let view = log_view(&client);
    assert_eq!(view.entries.len(), 2);
    assert_eq!(view.entries[0].text, "第9条");
    assert_eq!(view.entries[0].category, "掉落");
    assert_eq!(view.entries[0].at_secs, 1_790_000_000);
    assert_eq!(view.entries[0].icon_id, "00112233445566aa");
    assert_eq!(view.entries[1].icon_id, "", "a kill subject is not an item");
    assert!(view.has_more && !view.loading);
    assert_eq!(view.filters[4], "强化");
}

#[test]
fn load_more_follows_the_cursor_and_stops_at_the_end() {
    // Arrange
    let mut client = in_world(&[], &[]);
    log(&mut client, LogAction::Open);
    client.on_message(&page(
        0,
        LogCategory::All,
        vec![entry(5, LogCategory::Gold, 16, "")],
        5,
    ));

    // Act
    let more = log(&mut client, LogAction::LoadMore);
    client.on_message(&page(
        5,
        LogCategory::All,
        vec![entry(2, LogCategory::Gold, 16, "")],
        0,
    ));
    let after_end = log(&mut client, LogAction::LoadMore);

    // Assert
    assert_eq!(requests(&more), [(5, 30, 0)]);
    assert!(after_end.is_empty());
    let view = log_view(&client);
    assert_eq!(
        view.entries.iter().map(|e| e.seq).collect::<Vec<_>>(),
        [5, 2]
    );
    assert!(!view.has_more);
}

#[test]
fn a_filter_chip_restarts_paging_for_that_category() {
    // Arrange
    let mut client = in_world(&[], &[]);
    log(&mut client, LogAction::Open);
    client.on_message(&page(
        0,
        LogCategory::All,
        vec![entry(3, LogCategory::Combat, 1, "野猪")],
        0,
    ));

    // Act
    let sent = log(&mut client, LogAction::Filter(4));
    client.on_message(&page(
        0,
        LogCategory::All,
        vec![entry(3, LogCategory::Combat, 1, "野猪")],
        0,
    ));

    // Assert
    assert_eq!(requests(&sent), [(0, 30, 4)]);
    let view = log_view(&client);
    assert_eq!(view.filter, 4);
    assert!(view.entries.is_empty(), "the stale 全部 page is ignored");
}

#[test]
fn live_entries_appear_first() {
    // Arrange
    let mut client = in_world(&[], &[]);
    log(&mut client, LogAction::Open);
    client.on_message(&page(
        0,
        LogCategory::All,
        vec![entry(3, LogCategory::Combat, 1, "野猪")],
        0,
    ));

    // Act
    client.on_message(&append(vec![entry(4, LogCategory::Upgrade, 8, "青铜剑")]));

    // Assert
    let view = log_view(&client);
    assert_eq!(
        view.entries.iter().map(|e| e.seq).collect::<Vec<_>>(),
        [4, 3]
    );
}
