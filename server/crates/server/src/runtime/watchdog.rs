//! Reports a game thread that does not answer. All players share it, so one
//! piece of work that does not end stops everyone: heartbeats stop and the
//! game looks frozen.

use std::time::Duration;

use crate::game_thread::GameHandle;

const ASK_EVERY: Duration = Duration::from_millis(250);
/// A game thread silent for this long is reported.
const SILENT_REPORT_AFTER: Duration = Duration::from_secs(2);
/// Asks the game thread until this task is aborted or that thread ends.
pub(super) async fn run(game: GameHandle) {
    let mut interval = tokio::time::interval(ASK_EVERY);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        interval.tick().await;
        if !answers(&game, SILENT_REPORT_AFTER).await {
            return;
        }
    }
}

/// Ask the game thread for an answer, and report when it takes longer than
/// `patience`. False once the game thread ended.
async fn answers(game: &GameHandle, patience: Duration) -> bool {
    let asked = tokio::time::Instant::now();
    let mut answer = game.spawn(async {});
    if let Ok(answer) = tokio::time::timeout(patience, &mut answer).await {
        return answer.is_ok();
    }
    tracing::warn!(
        silent_ms = asked.elapsed().as_millis() as u64,
        "the game thread does not answer; every player is stalled"
    );
    let answer = answer.await;
    tracing::warn!(
        silent_ms = asked.elapsed().as_millis() as u64,
        "the game thread answers again"
    );
    answer.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_busy_game_thread_is_waited_for_and_then_answers() {
        // Arrange: the game thread is stuck in one piece of work.
        let thread = crate::game_thread::GameThread::start().unwrap();
        thread
            .handle()
            .spawn(async { std::thread::sleep(Duration::from_millis(200)) });

        // Act
        let answered = answers(thread.handle(), Duration::from_millis(20)).await;

        // Assert
        assert!(answered);
    }
}
