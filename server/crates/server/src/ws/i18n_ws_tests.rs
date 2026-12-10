//! i18n Phase 0 end to end over the shipped WebSocket transport: an English
//! session sees the test translations (item and NPC display names in the
//! login catalogue, a server system message), a Chinese session is unchanged
//! and the saved character never contains translated text.

use super::loop_hooks_ws_tests::{
    next_frame, player, receive_until, send, world, DesktopServer, Ws,
};
use anyhow::{Context, Result};
use std::sync::Arc;
use std::time::Duration;
use xlqy3_shared::encode::decode_s2c;
use xlqy3_shared::i18n::{Locale, RequestedLocale};
use xlqy3_shared::models::{C2sMsg, NpcTemplate, PlayerState, S2cMsg};
use xlqy3_shared::proto::wrapper::xlqy3::proto::{AnyS2c, S2cWrapper};

const TIMEOUT: Duration = Duration::from_secs(10);
const NPC: &str = "陈老汉";

async fn server() -> Result<DesktopServer> {
    let world = world();
    world.lease().await.data_mut().npc_templates.insert(
        NPC.into(),
        Arc::new(NpcTemplate {
            name: NPC.into(),
            ..Default::default()
        }),
    );
    DesktopServer::start(world).await
}

/// A character without stamina: any jump is refused with 体力不足.
fn tired(name: &str) -> PlayerState {
    PlayerState {
        pools: xlqy3_shared::models::PlayerPools {
            thew: 0,
            ..player(name).pools
        },
        ..player(name)
    }
}

/// Select the character and collect every binary login frame up to the
/// assistant snapshot (the last baseline frame).
async fn enter(ws: &mut Ws, name: &str) -> Result<Vec<Vec<u8>>> {
    send(ws, C2sMsg::SelectChar { name: name.into() }).await?;
    let mut frames = Vec::new();
    tokio::time::timeout(TIMEOUT, async {
        loop {
            let bytes = next_frame(ws).await?;
            let done = matches!(decode_s2c(&bytes), Ok(S2cMsg::AssistantSnapshot { .. }));
            frames.push(bytes);
            if done {
                return Ok::<_, anyhow::Error>(());
            }
        }
    })
    .await
    .context("login baseline timed out")??;
    Ok(frames)
}

fn display_names(frames: &[Vec<u8>]) -> Option<Vec<(String, String)>> {
    let catalogue = frames
        .iter()
        .filter_map(|bytes| flatbuffers::size_prefixed_root::<S2cWrapper>(bytes).ok())
        .find(|wrapper| wrapper.msg_type() == AnyS2c::S2cCatalogue)
        .and_then(|wrapper| wrapper.msg_as_s2c_catalogue())
        .expect("login sends the catalogue");
    catalogue.display_names().map(|pairs| {
        pairs
            .iter()
            .map(|p| {
                (
                    p.source().unwrap_or("").to_owned(),
                    p.display().unwrap_or("").to_owned(),
                )
            })
            .collect()
    })
}

async fn refused_jump_text(ws: &mut Ws) -> Result<String> {
    send(
        ws,
        C2sMsg::Jump {
            x: 320,
            y: 320,
            dest_x: 420,
            dest_y: 320,
        },
    )
    .await?;
    match receive_until(ws, |m| matches!(m, S2cMsg::Chat { .. })).await? {
        S2cMsg::Chat { text, .. } => Ok(text),
        _ => unreachable!(),
    }
}

/// Log in, enter, trigger the stamina refusal and log out; returns the
/// login frames, the system text and the saved character.
async fn play(
    server: &DesktopServer,
    account: &str,
    name: &str,
    locale: Locale,
) -> Result<(Vec<Vec<u8>>, String, PlayerState)> {
    let (mut ws, reply) = server
        .connect_as(account, &tired(name), RequestedLocale::of(locale))
        .await?;
    anyhow::ensure!(matches!(reply, S2cMsg::LoginOk { .. }), "{reply:?}");
    let frames = enter(&mut ws, name).await?;
    let text = refused_jump_text(&mut ws).await?;
    drop(ws);
    server.wait_offline(name).await?;
    let saved =
        crate::db::load_player(&server.storage_url, account, name)?.context("character saved")?;
    Ok((frames, text, saved))
}

#[tokio::test]
async fn english_session_sees_translated_names_and_system_message() {
    // Arrange
    let server = server().await.unwrap();

    // Act
    let (frames, text, _) = play(&server, "i18n-en", "英文测试", Locale::En)
        .await
        .unwrap();

    // Assert
    let names = display_names(&frames).expect("English catalogue has a name table");
    assert!(names.contains(&("金创药".into(), "Wound Salve".into())));
    assert!(names.contains(&(NPC.into(), "Old Chen".into())));
    assert_eq!(text, "Not enough stamina.");
    server.stop().await.unwrap();
}

#[tokio::test]
async fn chinese_session_is_unchanged_and_saves_match_english() {
    // Arrange
    let server = server().await.unwrap();

    // Act
    let (zh_frames, zh_text, zh_saved) = play(&server, "i18n-zh", "中文测试", Locale::ZhCn)
        .await
        .unwrap();
    let (_, _, en_saved) = play(&server, "i18n-en2", "英文测试二", Locale::En)
        .await
        .unwrap();

    // Assert
    assert_eq!(display_names(&zh_frames), None);
    assert_eq!(zh_text, "体力不足");
    let mut en_as_zh = en_saved.clone();
    en_as_zh.name = zh_saved.name.clone();
    let zh_state = format!("{zh_saved:?}");
    let en_state = format!("{en_as_zh:?}");
    assert_eq!(
        en_state, zh_state,
        "an English session must save the same state"
    );
    for translated in ["Wound Salve", "Old Chen", "Not enough stamina"] {
        assert!(!en_state.contains(translated));
    }
    server.stop().await.unwrap();
}

#[tokio::test]
async fn unknown_locale_is_refused_at_login() {
    // Arrange
    let server = server().await.unwrap();

    // Act
    let (ws, reply) = server
        .connect_as("i18n-bad", &tired("未知语言"), RequestedLocale(9))
        .await
        .unwrap();

    // Assert
    assert!(
        matches!(&reply, S2cMsg::LoginFail { reason } if reason == "unsupported_locale"),
        "{reply:?}"
    );
    drop(ws);
    server.stop().await.unwrap();
}

/// Frames up to and including the next `S2cChat` (the jump refusal).
async fn frames_until_chat(ws: &mut Ws) -> Result<(Vec<Vec<u8>>, String)> {
    send(
        ws,
        C2sMsg::Jump {
            x: 320,
            y: 320,
            dest_x: 420,
            dest_y: 320,
        },
    )
    .await?;
    let mut frames = Vec::new();
    let text = tokio::time::timeout(TIMEOUT, async {
        loop {
            let bytes = next_frame(ws).await?;
            let chat = match decode_s2c(&bytes) {
                Ok(S2cMsg::Chat { text, .. }) => Some(text),
                _ => None,
            };
            frames.push(bytes);
            if let Some(text) = chat {
                return Ok::<_, anyhow::Error>(text);
            }
        }
    })
    .await
    .context("jump refusal timed out")??;
    Ok((frames, text))
}

/// Log in with `login`, switch to `switch` in game; the frames after the
/// switch and the next system text.
async fn switch_in_game(
    server: &DesktopServer,
    account: &str,
    name: &str,
    login: Locale,
    switch: RequestedLocale,
) -> Result<(Vec<Vec<u8>>, String)> {
    let (mut ws, reply) = server
        .connect_as(account, &tired(name), RequestedLocale::of(login))
        .await?;
    anyhow::ensure!(matches!(reply, S2cMsg::LoginOk { .. }), "{reply:?}");
    enter(&mut ws, name).await?;
    send(&mut ws, C2sMsg::SetLocale { locale: switch }).await?;
    let result = frames_until_chat(&mut ws).await?;
    drop(ws);
    server.wait_offline(name).await?;
    Ok(result)
}

fn has_catalogue(frames: &[Vec<u8>]) -> bool {
    frames.iter().any(|bytes| {
        flatbuffers::size_prefixed_root::<S2cWrapper>(bytes)
            .is_ok_and(|wrapper| wrapper.msg_type() == AnyS2c::S2cCatalogue)
    })
}

#[tokio::test]
async fn set_locale_switches_a_chinese_session_to_english_in_game() {
    // Arrange
    let server = server().await.unwrap();

    // Act
    let (frames, text) = switch_in_game(
        &server,
        "i18n-switch-en",
        "切换英文",
        Locale::ZhCn,
        RequestedLocale::of(Locale::En),
    )
    .await
    .unwrap();

    // Assert
    let names = display_names(&frames).expect("the switch re-sends the catalogue");
    assert!(names.contains(&("金创药".into(), "Wound Salve".into())));
    assert!(frames
        .iter()
        .any(|bytes| matches!(decode_s2c(bytes), Ok(S2cMsg::TaskSnapshot { .. }))));
    assert_eq!(text, "Not enough stamina.");
    server.stop().await.unwrap();
}

#[tokio::test]
async fn set_locale_switches_an_english_session_back_to_chinese() {
    // Arrange
    let server = server().await.unwrap();

    // Act
    let (frames, text) = switch_in_game(
        &server,
        "i18n-switch-zh",
        "切换中文",
        Locale::En,
        RequestedLocale::of(Locale::ZhCn),
    )
    .await
    .unwrap();

    // Assert
    assert!(has_catalogue(&frames));
    assert_eq!(
        display_names(&frames),
        None,
        "a Chinese catalogue has no name table"
    );
    assert_eq!(text, "体力不足");
    server.stop().await.unwrap();
}

#[tokio::test]
async fn set_locale_with_an_unknown_value_keeps_the_session_language() {
    // Arrange
    let server = server().await.unwrap();

    // Act
    let (frames, text) = switch_in_game(
        &server,
        "i18n-switch-bad",
        "未知切换",
        Locale::ZhCn,
        RequestedLocale(9),
    )
    .await
    .unwrap();

    // Assert
    assert!(!has_catalogue(&frames));
    assert_eq!(text, "体力不足");
    server.stop().await.unwrap();
}
