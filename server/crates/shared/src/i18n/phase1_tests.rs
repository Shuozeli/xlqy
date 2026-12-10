//! Phase 1: reason frames at the send boundary, template specificity and
//! catalog-wide checks of the compiled English tables.

use super::outbound::{localize_frame, reason_of, REASON_FRAMES};
use super::*;
use crate::encode::{decode_s2c, encode_s2c};
use crate::models::*;

/// One sample of every `REASON_FRAMES` model, with `reason` set.
fn reason_samples(reason: &str) -> Vec<S2cMsg> {
    let reason = reason.to_owned();
    vec![
        S2cMsg::ActionResult {
            kind: ActionKind::BasicAttack,
            result: ActionResultKind::Accepted,
            actor_id: "p1".into(),
            target_id: "m1".into(),
            ability: "攻击".into(),
            actor_x: 10,
            actor_y: 20,
            target_x: 11,
            target_y: 21,
            direction: 3,
            damage: 42,
            target_life: 7,
            target_life_max: 99,
            critical: true,
            item_name: "金创药".into(),
            quantity: 2,
            map_id: "杭州城".into(),
            reason: reason.clone(),
            skill_id: "s1".into(),
            client_action_id: 9,
        },
        S2cMsg::AssistantControlResult {
            client_request_id: 1,
            run_id: 2,
            runtime_revision: 3,
            config_revision: 4,
            kind: AssistantControlResultKind::Accepted,
            reason: reason.clone(),
        },
        S2cMsg::ShopResult {
            ok: false,
            reason: reason.clone(),
            shop_id: "shop".into(),
            item_name: "金创药".into(),
            quantity: 3,
            currency: ShopCurrency::Gold,
            unit_price: 5,
            total_price: 15,
            gold: 100,
            store_gold: 7,
            item_gold: 8,
        },
        S2cMsg::VendingResult {
            command: VendingCommand::SetAdvertisement,
            ok: false,
            reason: reason.clone(),
            seller_id: "p2".into(),
            slot: 4,
            item_name: "金创药".into(),
            quantity: 1,
            unit_price: 2,
            total_price: 2,
            gold: 3,
            on_sale: true,
            advertisement: "便宜卖".into(),
            buyer_name: String::new(),
        },
        S2cMsg::TradeState {
            active: true,
            completed: false,
            session_id: "t1".into(),
            partner_name: "李四".into(),
            self_items: Vec::new(),
            partner_items: Vec::new(),
            self_gold: 1,
            partner_gold: 2,
            self_locked: true,
            partner_locked: false,
            self_confirmed: false,
            partner_confirmed: true,
            reason: reason.clone(),
        },
        S2cMsg::CraftResult {
            phase: CraftPhase::Pending,
            ok: false,
            action: 1,
            operation: "炼药".into(),
            recipe: "金创药".into(),
            output: "金创药".into(),
            quantity: 1,
            consumed: vec!["草药".into()],
            reason: reason.clone(),
            delay_seconds: 2,
            gold: 3,
            numen: 4,
            skill_name: "炼药术".into(),
            skill_level: 5,
            skill_exp: 6,
            remaining: 7,
        },
        S2cMsg::Kick {
            reason: reason.clone(),
        },
        S2cMsg::GuildCommandResult {
            client_request_id: 5,
            operation: GuildOperation::Create,
            ok: false,
            reason: reason.clone(),
            guild_revision: 6,
        },
        S2cMsg::MarryResult {
            ok: false,
            partner: "李四".into(),
            reason: reason.clone(),
        },
        S2cMsg::AscendResult {
            ok: false,
            new_class: AscClass::First,
            reason: reason.clone(),
        },
        S2cMsg::CreateCharResult {
            ok: false,
            reason: reason.clone(),
            character: None,
        },
        S2cMsg::SelectCharFail { reason },
    ]
}

/// The reviewed `体力不足` entry: tests must not depend on the wording of
/// machine translations.
fn reviewed_entry() -> &'static CompiledEntry {
    lookup(Locale::En, "server.messages", "体力不足").expect("reviewed 体力不足 entry")
}

#[test]
fn reason_frames_round_trip_byte_for_byte() {
    // Arrange
    let frames: Vec<Vec<u8>> = reason_samples("insufficient-gold")
        .iter()
        .map(encode_s2c)
        .collect();

    // Act
    let again: Vec<Vec<u8>> = frames
        .iter()
        .map(|frame| encode_s2c(&decode_s2c(frame).expect("decode")))
        .collect();

    // Assert
    assert_eq!(frames.len(), REASON_FRAMES.len());
    assert_eq!(again, frames);
}

#[test]
fn english_session_gets_chinese_reasons_translated() {
    // Arrange
    let entry = reviewed_entry();
    let frames: Vec<Vec<u8>> = reason_samples(entry.source)
        .iter()
        .map(encode_s2c)
        .collect();

    // Act
    let sent: Vec<S2cMsg> = frames
        .into_iter()
        .map(|frame| decode_s2c(&localize_frame(Locale::En, frame)).expect("decode"))
        .collect();

    // Assert
    for mut msg in sent {
        let reason = reason_of(&mut msg).expect("reason").clone();
        assert_eq!(reason, entry.target, "{msg:?}");
    }
}

#[test]
fn reason_codes_and_chinese_sessions_are_untouched() {
    // Arrange
    let code_frames: Vec<Vec<u8>> = reason_samples("insufficient-gold")
        .iter()
        .map(encode_s2c)
        .collect();
    let chinese_frames: Vec<Vec<u8>> = reason_samples("体力不足").iter().map(encode_s2c).collect();

    // Act
    let english_codes: Vec<Vec<u8>> = code_frames
        .iter()
        .map(|frame| localize_frame(Locale::En, frame.clone()))
        .collect();
    let chinese: Vec<Vec<u8>> = chinese_frames
        .iter()
        .map(|frame| localize_frame(Locale::ZhCn, frame.clone()))
        .collect();

    // Assert
    assert_eq!(english_codes, code_frames);
    assert_eq!(chinese, chinese_frames);
}

#[test]
fn templates_with_less_than_two_literal_hanzi_are_never_tried() {
    // Arrange
    let generic = "{}级";
    let specific = "你被『{}』杀死了";

    // Act
    let generic_weight = literal_hanzi(generic);
    let specific_weight = literal_hanzi(specific);

    // Assert
    assert_eq!(generic_weight, 1);
    assert_eq!(specific_weight, 5);
    assert!(ordered_templates()
        .iter()
        .all(|&index| literal_hanzi(ENTRIES[index].source) >= 2));
}

#[test]
fn every_english_template_renders_with_sample_values() {
    // Arrange
    let templates: Vec<&CompiledEntry> = ENTRIES
        .iter()
        .filter(|e| e.locale == "en")
        .filter(|e| text::tokens(e.source).iter().any(|t| t.captures))
        .collect();

    // Act
    let failures: Vec<&str> = templates
        .iter()
        .filter(|entry| {
            let values: Vec<String> = text::tokens(entry.source)
                .iter()
                .filter(|t| t.captures)
                .enumerate()
                .map(|(i, _)| format!("v{i}"))
                .collect();
            let refs: Vec<&str> = values.iter().map(String::as_str).collect();
            text::render_template(entry.source, entry.target, &refs).is_none()
        })
        .map(|entry| entry.key)
        .collect();

    // Assert
    assert!(
        failures.is_empty(),
        "templates that cannot render: {failures:?}"
    );
}

#[test]
fn compiled_english_targets_have_no_chinese_left() {
    // Arrange
    let english = ENTRIES.iter().filter(|e| e.locale == "en");

    // Act
    let leftovers: Vec<&str> = english
        .filter(|e| text::contains_cjk(e.target))
        .map(|e| e.key)
        .collect();

    // Assert
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn display_names_fall_back_to_misc_names() {
    // Arrange: a `misc` name that the glossary does not cover, if any.
    let misc = ENTRIES.iter().find(|e| {
        e.locale == "en"
            && e.domain == "misc"
            && lookup(Locale::En, "glossary", e.key).is_none()
            && !text::tokens(e.source).iter().any(|t| t.captures)
    });

    // Act
    let shown = misc.map(|e| display_name(Locale::En, e.key));
    let chinese = misc.map(|e| display_name(Locale::ZhCn, e.key));

    // Assert
    if let Some(entry) = misc {
        assert_eq!(shown, Some(Some(entry.target)));
        assert_eq!(chinese, Some(None));
    }
}

#[test]
fn closing_tag_followed_by_hanzi_is_a_token() {
    // Arrange
    let source = "<color=255,128,0>30声望</color>和<color=255,128,0>10000金钱</color>即可";

    // Act
    let tags = text::token_multiset(source);

    // Assert
    assert_eq!(
        tags,
        vec![
            "</color>",
            "</color>",
            "<color=255,128,0>",
            "<color=255,128,0>"
        ]
    );
}

#[test]
fn english_system_text_uses_the_most_specific_template() {
    // Arrange: the reviewed death notice must win over any shorter template
    // that could also match the finished text.
    let formatted = "你被『王五』杀死了";

    // Act
    let english = localize_system_text(Locale::En, formatted);

    // Assert
    assert_eq!(english.as_deref(), Some("You were killed by \"王五\"."));
}
