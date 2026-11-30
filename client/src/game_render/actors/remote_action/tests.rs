use super::select;
use crate::ui::Entity;

#[test]
fn source_npc_and_summon_magic_use_attack_not_idle_or_player_spell_clip() {
    for kind in ["enemy", "summon"] {
        // Arrange: GameMain RecvNpcMagic/RecvSummonMagic pass NPC_ATTACK.
        let entity = Entity {
            kind: kind.into(),
            state: 13,
            ..Default::default()
        };
        // Act
        let action = select(&entity);
        // Assert
        assert_eq!(action, Some("攻击"), "{kind}");
    }
}

#[test]
fn every_remote_running_actor_selects_the_source_run_clip() {
    for kind in ["pet", "summon", "enemy", "npc", "player"] {
        // Arrange
        let entity = Entity {
            kind: kind.into(),
            state: 2,
            ..Default::default()
        };
        // Act
        let action = select(&entity);
        // Assert
        assert_eq!(action, Some("跑步"), "{kind}");
    }
}

#[test]
fn source_death_and_vending_precede_run_without_guessing_unknown_states() {
    for (kind, state, on_sale, expected) in [
        ("corpse", 2, false, Some("死亡")),
        ("pet", 8, false, Some("死亡")),
        ("player", 2, true, Some("打坐")),
        ("player", 4, false, Some("骑站")),
        ("player", 5, false, Some("骑行")),
        ("pet", 7, false, Some("攻击")),
        ("summon", 7, false, Some("攻击")),
        ("enemy", 7, false, Some("攻击")),
        ("player", 7, false, None),
        ("pet", 1, false, None),
        ("pet", 99, false, None),
    ] {
        // Arrange
        let entity = Entity {
            kind: kind.into(),
            state,
            on_sale,
            ..Default::default()
        };
        // Act
        let action = select(&entity);
        // Assert
        assert_eq!(action, expected);
    }
}

#[test]
fn remote_players_animate_sit_dig_gather_and_magic_states() {
    for (state, expected) in [
        (3, Some("打坐")),
        (9, Some("采矿")),
        (10, Some("采集")),
        (13, Some("法术")),
    ] {
        let entity = Entity {
            kind: "player".into(),
            state,
            ..Default::default()
        };
        assert_eq!(select(&entity), expected, "state={state}");
    }
}

#[test]
fn player_expression_precedes_locomotion_until_transport_clears_it() {
    // Arrange
    let entity = Entity {
        kind: "player".into(),
        state: 2,
        appearance_action: 25,
        ..Default::default()
    };

    // Act
    let action = select(&entity);

    // Assert
    assert_eq!(action, Some("弹琴"));
}
