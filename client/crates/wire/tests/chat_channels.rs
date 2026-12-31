//! The client's named chat channels must equal the generated FlatBuffers
//! `Channel` enum, and decoded server lines must land in the original window.
use flatbuffers::FlatBufferBuilder;
use xlqy_core::{chat_channel, chat_route, routes_to, ChatRoute, WorldSnapshot};
use xlqy_wire::{apply_s2c_to_world, decode_s2c, proto::wrapper::xlqy3::proto as p};

fn chat_frame(channel: p::Channel, from: &str, to: &str, text: &str) -> Vec<u8> {
    tagged_chat_frame(channel, from, to, text, false)
}

fn tagged_chat_frame(
    channel: p::Channel,
    from: &str,
    to: &str,
    text: &str,
    item_receipt: bool,
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let from = b.create_string(from);
    let to = b.create_string(to);
    let text = b.create_string(text);
    let chat = p::S2cChat::create(
        &mut b,
        &p::S2cChatArgs {
            channel,
            from: Some(from),
            to: Some(to),
            text: Some(text),
            item_receipt,
            ..Default::default()
        },
    );
    let root = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cChat,
            msg: Some(chat.as_union_value()),
        },
    );
    b.finish_size_prefixed(root, None);
    b.finished_data().to_vec()
}

fn received(frame: &[u8]) -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.name = "甲".into();
    apply_s2c_to_world(&mut world, &decode_s2c(frame));
    world
}

#[test]
fn core_channel_constants_equal_generated_schema_enum() {
    // Arrange
    let generated = [
        p::Channel::World.0,
        p::Channel::Map.0,
        p::Channel::Near.0,
        p::Channel::Team.0,
        p::Channel::Guild.0,
        p::Channel::Private.0,
        p::Channel::System.0,
        p::Channel::Gm.0,
    ];

    // Act
    let named = [
        chat_channel::WORLD,
        chat_channel::MAP,
        chat_channel::NEAR,
        chat_channel::TEAM,
        chat_channel::GUILD,
        chat_channel::PRIVATE,
        chat_channel::SYSTEM,
        chat_channel::GM,
    ];

    // Assert
    assert_eq!(named, generated);
}

#[test]
fn server_reward_text_decodes_into_system_log_only() {
    // Arrange: SendMsgToSpc shape (system channel, no sender, no recipient).
    let frame = chat_frame(p::Channel::System, "", "", "你得到了30经验");

    // Act
    let world = received(&frame);

    // Assert
    let line = world.chat_log.last().expect("system line recorded");
    assert!(routes_to(line, ChatRoute::SystemLog));
    assert!(!routes_to(line, ChatRoute::ChatWindow));
}

#[test]
fn player_private_chat_decodes_into_chat_window() {
    // Arrange
    let frame = chat_frame(p::Channel::Private, "乙", "甲", "在吗");

    // Act
    let world = received(&frame);

    // Assert
    let line = world.chat_log.last().expect("private line recorded");
    assert_eq!(chat_route(line.channel), Some(ChatRoute::ChatWindow));
    assert_eq!(line.channel, chat_channel::PRIVATE);
}

#[test]
fn gm_announcement_decodes_into_banner() {
    // Arrange
    let frame = chat_frame(p::Channel::Gm, "", "", "服务器将于十分钟后维护");

    // Act
    let world = received(&frame);

    // Assert
    let line = world.chat_log.last().expect("gm line recorded");
    assert!(routes_to(line, ChatRoute::GmBanner));
}

#[test]
fn item_receipt_line_keeps_its_tag_in_the_system_log() {
    // Arrange (WORLD-11: RecvSpcGetItem 你得到了%s，数量：%d)
    let frame = tagged_chat_frame(p::Channel::System, "", "", "你得到了金创药，数量：2", true);

    // Act
    let world = received(&frame);

    // Assert
    let line = world.chat_log.last().expect("item receipt line");
    assert!(line.item_receipt);
    assert!(routes_to(line, ChatRoute::SystemLog));
    assert_eq!(line.text, "你得到了金创药，数量：2");
}

#[test]
fn a_shown_item_arrives_with_the_line_and_is_found_in_its_text() {
    // Arrange
    let mut b = FlatBufferBuilder::new();
    let name = b.create_string("青锋剑");
    let item = p::ItemSlot::create(
        &mut b,
        &p::ItemSlotArgs { name: Some(name), quantity: 1, enchant: 7, ..Default::default() },
    );
    let from = b.create_string("乙");
    let text = b.create_string("看[青锋剑]吧");
    let chat = p::S2cChat::create(
        &mut b,
        &p::S2cChatArgs {
            channel: p::Channel::World,
            from: Some(from),
            text: Some(text),
            shown: Some(item),
            ..Default::default()
        },
    );
    let root = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs { msg_type: p::AnyS2c::S2cChat, msg: Some(chat.as_union_value()) },
    );
    b.finish_size_prefixed(root, None);

    // Act
    let world = received(b.finished_data());

    // Assert
    let line = world.chat_log.last().expect("a line");
    let item = line.shown.as_deref().expect("an item");
    assert_eq!((item.name.as_str(), item.enchant), ("青锋剑", 7));
    assert!(xlqy_core::chat_window::line_parts(line, "甲")
        .contains(&xlqy_core::chat_window::LinePart::Shown("[青锋剑]".into())));
}

#[test]
fn the_place_of_a_shown_item_is_sent_with_the_line() {
    // Arrange
    let frame = xlqy_wire::encode_client_command(&xlqy_app::ClientCommand::Chat {
        channel: 0,
        text: "[青锋剑]".into(),
        to: String::new(),
        show: "piece:77".into(),
    });

    // Act
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frame).expect("a frame");

    // Assert
    let chat = wrapper.msg_as_c2s_chat().expect("a chat line");
    assert_eq!((chat.text(), chat.show()), (Some("[青锋剑]"), Some("piece:77")));
}

fn system_frame(system_kind: p::SystemKind) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let text = b.create_string("话");
    let args = p::S2cChatArgs {
        channel: p::Channel::System,
        text: Some(text),
        system_kind,
        ..Default::default()
    };
    let chat = p::S2cChat::create(&mut b, &args);
    let root = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cChat,
            msg: Some(chat.as_union_value()),
        },
    );
    b.finish_size_prefixed(root, None);
    b.finished_data().to_vec()
}

#[test]
fn a_system_line_tells_what_it_is_about() {
    use xlqy_core::SystemLineKind as Kind;

    // Arrange: 99 is a kind this client does not know.
    let sent = [
        p::SystemKind::SystemKindUnspecified,
        p::SystemKind::Announcement,
        p::SystemKind::Refusal,
        p::SystemKind::Gain,
        p::SystemKind::Assistant,
        p::SystemKind::Social,
        p::SystemKind::Celebration,
        p::SystemKind(99),
    ];

    // Act
    let kinds = sent.map(|kind| received(&system_frame(kind)).chat_log[0].kind());

    // Assert
    let known = [
        Kind::Other,
        Kind::Announcement,
        Kind::Refusal,
        Kind::Gain,
        Kind::Assistant,
        Kind::Social,
        Kind::Celebration,
    ];
    assert_eq!(kinds[..7], known);
    assert_eq!(kinds[7], Kind::Other);
}
