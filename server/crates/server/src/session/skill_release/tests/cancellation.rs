use super::{fixture, release};
use crate::session::skill_release::SkillCastWatch;
use xlqy3_shared::models::{S2cMsg, SkillPresentationKind};

/// The cast a `Cancelled` presentation names.
fn cancelled_cast(message: Option<S2cMsg>) -> Option<String> {
    match message? {
        S2cMsg::SkillPresentation { kind: SkillPresentationKind::Cancelled, cast_id, .. } => {
            Some(cast_id)
        }
        other => panic!("not a cancellation: {other:?}"),
    }
}

#[tokio::test]
async fn walking_off_during_a_preparation_names_the_cancelled_cast_once() {
    // Arrange
    let mut f = fixture();
    let mut watch = SkillCastWatch::default();
    f.player.pending_skill_cast = Some(f.cast.clone());
    assert!(watch.observe(&f.player).is_none());

    // Act
    crate::player_targets::cancel_pending_skill_cast(&mut f.player);
    let first = cancelled_cast(watch.observe(&f.player));
    let second = cancelled_cast(watch.observe(&f.player));

    // Assert: the id the client got with `Preparing`.
    assert_eq!(first, Some(f.cast.geometry_seed.to_string()));
    assert_eq!(second, None);
}

#[tokio::test]
async fn a_finished_cast_is_not_cancelled() {
    // Arrange
    let mut f = fixture();
    let mut watch = SkillCastWatch::default();
    f.player.pending_skill_cast = Some(f.cast.clone());
    watch.observe(&f.player);

    // Act
    f.player.pending_skill_cast = None;
    release(&mut f).await;
    let after_release = watch.observe(&f.player);

    // Assert
    assert!(after_release.is_none(), "{after_release:?}");
}

#[tokio::test]
async fn a_cast_replaced_by_another_is_cancelled_and_the_new_one_is_watched() {
    // Arrange
    let mut f = fixture();
    let mut watch = SkillCastWatch::default();
    f.player.pending_skill_cast = Some(f.cast.clone());
    watch.observe(&f.player);
    let mut next = f.cast.clone();
    next.geometry_seed = 56;

    // Act
    f.player.pending_skill_cast = Some(next);
    let replaced = cancelled_cast(watch.observe(&f.player));
    f.player.pending_skill_cast = None;
    let ended = cancelled_cast(watch.observe(&f.player));

    // Assert
    assert_eq!(replaced.as_deref(), Some("55"));
    assert_eq!(ended.as_deref(), Some("56"));
}
