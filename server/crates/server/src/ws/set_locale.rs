//! `C2sSetLocale`: the in-game language switch (i18n, design §3.1).
//!
//! The language belongs to the connection: the transport writer localizes
//! every outbound frame with the shared [`SessionLocale`]. Switching sets it
//! and re-sends the frames whose display text was localized when they were
//! first sent: the login catalogue (name table, item and skill
//! descriptions), the task log and an open dialogue. Everything after that
//! is localized for the new language at the send boundary. Game state, saves
//! and identities never change. An unknown language is refused and the
//! session keeps its language (fail closed).

use xlqy3_shared::{
    encode::encode_s2c,
    i18n::{Locale, SessionLocale},
    models::{C2sMsg, PlayerState},
};

use crate::world::SharedWorld;

/// Handle `msg` when it is a `C2sSetLocale`; `Ok(false)` for every other
/// message.
pub(super) async fn respond<S>(
    msg: &C2sMsg,
    catalogue_hash: u64,
    send: &mut S,
    session_locale: &SessionLocale,
    world: &SharedWorld,
    player: &PlayerState,
    clock: &dyn crate::simulation_clock::SimulationClock,
) -> anyhow::Result<bool>
where
    S: tokio::io::AsyncWriteExt + Unpin,
{
    let C2sMsg::SetLocale { locale } = msg else {
        return Ok(false);
    };
    let Some(locale) = locale.resolve() else {
        tracing::info!(value = locale.0, "set locale refused: unsupported locale");
        return Ok(true);
    };
    if session_locale.get() == locale {
        return Ok(true);
    }
    for frame in switch(session_locale, locale, catalogue_hash, world, player, clock).await {
        super::write_frame(send, &frame).await?;
    }
    Ok(true)
}

/// Set the session language and build the frames to re-send, in order:
/// catalogue (unless the client holds the new locale's catalogue asset,
/// `catalogue_hash`), task log, open dialogue node.
async fn switch(
    session_locale: &SessionLocale,
    locale: Locale,
    catalogue_hash: u64,
    world: &SharedWorld,
    player: &PlayerState,
    clock: &dyn crate::simulation_clock::SimulationClock,
) -> Vec<Vec<u8>> {
    session_locale.set(locale);
    let mut world = world.lock().await;
    if let Some(session) = world.character_sessions.get_mut(&player.name) {
        session.locale = locale;
    }
    let mut frames = Vec::new();
    if let Some(catalogue) =
        crate::login_catalogue::frame_for_session(&world, locale, catalogue_hash)
    {
        frames.push(catalogue.as_ref().clone());
    }
    frames.push(encode_s2c(&crate::session::loop_hooks::task_snapshot(
        player, clock,
    )));
    if let Some(node) = world
        .task_dialogues
        .get(&player.name)
        .and_then(|state| state.pending_message())
    {
        frames.push(encode_s2c(&node));
    }
    frames
}
