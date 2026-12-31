//! The counters of a day start with the first second of the day, not with the
//! first full minute: what a player did in between was erased.

use super::fixture::Fixture;

#[tokio::test]
async fn a_loop_handed_in_right_after_login_still_counts_a_minute_later() {
    // Arrange: a character last seen yesterday, with three loops of that day.
    let loops = xlqy3_shared::tr!("循环活动");
    let mut f = Fixture::new().await;
    let today = crate::rewards::session::today(&*f.world.lease().await);
    f.player.task_state.source_day = today - 1;
    crate::task_state::set_source_value(&mut f.player, "Day", loops, 3).unwrap();
    f.world.lease().await.online.insert(f.player.name.clone(), f.player.clone());

    // Act: one second, one loop, and the rest of the first minute.
    f.effect_second().await;
    let after_a_second = crate::task_state::source_value(&f.player, "Day", loops);
    crate::task_state::set_source_value(&mut f.player, "Day", loops, 1).unwrap();
    f.world.lease().await.online.insert(f.player.name.clone(), f.player.clone());
    for _ in 0..60 {
        f.effect_second().await;
    }

    // Assert
    assert_eq!(after_a_second, 0);
    assert_eq!(crate::rewards::cycle_done_today(&f.player, today), 1);
}
