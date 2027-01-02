//! Player/mount sprite `extra`: the source `m_Cloth`/`m_Weapon` low bytes
//! and, only when nonzero, the equipment-effect classes `m_ClothClass` /
//! `m_WeaponClass` (1 法 .. 4 神) that select 衣服特效 / 武器特效. Omitting the
//! zero keys keeps the plain projection byte-identical for older readers.

pub(super) fn appearance_extra(
    cloth: u16,
    weapon: u16,
    (cloth_class, weapon_class, aura_tint): (u8, u8, u8),
) -> String {
    let mut extra = format!("cloth={}&weapon={}", (cloth & 0xff).max(1), weapon & 0xff);
    if cloth_class != 0 {
        extra.push_str(&format!("&cloth_class={cloth_class}"));
    }
    if weapon_class != 0 {
        extra.push_str(&format!("&weapon_class={weapon_class}"));
    }
    if aura_tint != 0 {
        extra.push_str(&format!("&aura_tint={aura_tint}"));
    }
    extra
}

#[cfg(test)]
mod tests {
    use super::appearance_extra;

    #[test]
    fn ordinary_equipment_keeps_the_plain_projection() {
        // Arrange
        let classes = (0, 0, 0);

        // Act
        let extra = appearance_extra(0, 0x0107, classes);

        // Assert
        assert_eq!(extra, "cloth=1&weapon=7");
    }

    #[test]
    fn divine_weapon_appends_its_class() {
        // Arrange
        let classes = (2, 4, 0);

        // Act
        let extra = appearance_extra(3, 9, classes);

        // Assert
        assert_eq!(extra, "cloth=3&weapon=9&cloth_class=2&weapon_class=4");
        assert_eq!(
            appearance_extra(3, 9, (2, 4, 5)),
            "cloth=3&weapon=9&cloth_class=2&weapon_class=4&aura_tint=5"
        );
    }

    #[test]
    fn remote_and_local_player_sprites_carry_the_effect_classes() {
        // Arrange
        use crate::snapshot::encode_world_snapshot;
        use xlqy3_shared::models::{EntityKind, NpcView, PlayerState};
        use xlqy3_shared::proto::wrapper::xlqy3::proto::{AnyS2c, S2cWrapper};
        let mut player = PlayerState {
            name: "持剑者".into(),
            cloth_appearance: 2,
            weapon_appearance: 7,
            cloth_class: 1,
            weapon_class: 4,
            ..PlayerState::default()
        };
        player.mount_id = 0;
        let remote = NpcView {
            id: "entity/player/旁观者".into(),
            name: "旁观者".into(),
            entity_kind: EntityKind::Player,
            cloth_appearance: 3,
            weapon_appearance: 5,
            weapon_class: 4,
            ..NpcView::default()
        };
        let items = crate::items::ItemCatalogue::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data"),
        )
        .expect("production item catalogue");

        // Act
        let buf = encode_world_snapshot(
            &player,
            &[remote],
            None,
            &crate::world::test_data_with_items(items),
            &[],
        );

        // Assert
        let wrap = flatbuffers::size_prefixed_root::<S2cWrapper>(&buf).expect("wrapper");
        assert_eq!(wrap.msg_type(), AnyS2c::S2cWorldSnapshot);
        let snapshot = wrap.msg_as_s2c_world_snapshot().expect("snapshot");
        let local = snapshot
            .char()
            .and_then(|c| c.sprite())
            .expect("local sprite");
        assert_eq!(
            local.extra(),
            Some("cloth=2&weapon=7&cloth_class=1&weapon_class=4")
        );
        let entity = snapshot.entities().expect("entities").get(0);
        let remote = entity.sprite().expect("remote sprite");
        assert_eq!(remote.extra(), Some("cloth=3&weapon=5&weapon_class=4"));
    }
}
