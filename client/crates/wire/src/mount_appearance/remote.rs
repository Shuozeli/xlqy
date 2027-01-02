//! Nearby-player mounted composite carried by incremental `NpcView`s.
//!
//! Source `KmGame::RecvSpcChange` (GameClient GameMain.cpp, NM_SPC_CHANGE)
//! sets a nearby Mpc's `m_Mount`, then `UpdateEquip` + `DoStand`, so an
//! observer sees the rider switch to (or off) the mount live. The server
//! attaches the same composite a full snapshot carries, rider label offsets
//! included; the walking paper doll is only used while not mounted.
use super::decode::sprite;
use crate::{appearance_extra, proto::wrapper::xlqy3::proto as p};
use xlqy_core::Sprite;

/// The sprite for a player `NpcView`: the mounted composite while riding,
/// otherwise the supplied walking paper doll. A mounted view whose
/// composite is missing or malformed fails closed to no sprite rather than
/// drawing a walking body on a mounted state.
pub(crate) fn player_sprite(view: p::NpcView<'_>, walking: Option<Sprite>) -> Option<Sprite> {
    if walking.is_none() || !view.mounted() {
        return walking;
    }
    let mut mounted = sprite(view.mount_appearance()?).ok()?;
    let (cloth, weapon) = (view.cloth_appearance(), view.weapon_appearance());
    let (cloth_class, weapon_class) =
        appearance_extra::visible_classes(cloth, weapon, view.cloth_class(), view.weapon_class());
    mounted.extra = appearance_extra::sprite_extra_tinted(
        cloth,
        weapon,
        cloth_class,
        weapon_class,
        view.aura_tint(),
    );
    Some(mounted)
}
