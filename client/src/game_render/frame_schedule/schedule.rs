use bevy::prelude::*;

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum WorldFrameSet {
    Movement,
    ActorAction,
    Projection,
}

pub(crate) fn configure(app: &mut App) {
    app.configure_sets(
        Update,
        (
            WorldFrameSet::Movement,
            WorldFrameSet::ActorAction,
            WorldFrameSet::Projection,
        )
            .chain(),
    );
}
