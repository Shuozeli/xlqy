//! What two characters earn in an hour who kill side by side: as a team, as a
//! couple, and as a married couple.

use super::kill_settlement_lifecycle_tests::{arena, fighter, melee, monster, KILLER};
use crate::party::PartyExpMode;

const OTHER: &str = "结算同伴";
/// Kills of each of the two in an hour, one in six seconds.
const KILLS: i64 = 600;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Bond {
    Team,
    Couple,
    Married,
}

/// Experience and 元神 of each of the two in an hour, from monsters that give
/// 100 experience. Both kill the same, so each earns what the killer has of
/// one kill and what the other one has of it.
async fn an_hour(bond: Bond, mode: PartyExpMode, second_numen: bool) -> (i64, i64) {
    let mut killer = fighter(KILLER);
    let mut other = fighter(OTHER);
    if bond != Bond::Team {
        killer.partner = OTHER.into();
        other.partner = KILLER.into();
    }
    killer.married = bond == Bond::Married;
    other.married = bond == Bond::Married;
    let world = arena(Default::default(), vec![monster("npc/prey", 1_032, "")]);
    {
        let mut world = world.lease().await;
        world.couples.second_numen_per_kill = second_numen;
        world.parties.create(&killer);
        world.parties.accept_invite(KILLER, &other).expect("a team");
        world
            .parties
            .set_exp_mode(KILLER, mode)
            .expect("the leader");
        world.online.insert(OTHER.into(), other);
        // Gear that is melted down gives 元神 too, at random.
        let record = world.v3.ensure_player_record(&killer);
        record.filter_rule.auto_recycle_enabled = false;
    }

    let result = melee(&mut killer, &world, "npc/prey").await;
    let publication = result.publication.expect("a kill is published");
    let theirs = publication.remote_rewards.iter();
    let (exp, numen) = theirs.filter(|reward| reward.target_player == OTHER).fold(
        (killer.exp, i64::from(killer.numen)),
        |(exp, numen), reward| (exp + reward.exp, numen + i64::from(reward.numen)),
    );
    (exp * KILLS, numen * KILLS)
}

#[tokio::test]
async fn a_couple_earns_more_than_a_team_of_two() {
    use PartyExpMode::{Exclusive, Shared};
    for (mode, second_numen) in [
        (Exclusive, false),
        (Shared, false),
        (Exclusive, true),
        (Shared, true),
    ] {
        // Act
        let team = an_hour(Bond::Team, mode, second_numen).await;
        let couple = an_hour(Bond::Couple, mode, second_numen).await;
        let married = an_hour(Bond::Married, mode, second_numen).await;

        // Assert
        for (bond, hour) in [("team", team), ("couple", couple), ("married", married)] {
            let more = (hour.0 - team.0) * 100 / team.0;
            println!(
                "{mode:?} {bond}: {} exp (+{more}%), {} 元神",
                hour.0, hour.1
            );
        }
        let more = |of: (i64, i64)| (of.0 - team.0) * 100 / team.0;
        assert!((22..=26).contains(&more(couple)), "{mode:?} {couple:?}");
        assert!((46..=50).contains(&more(married)), "{mode:?} {married:?}");
        assert_eq!(team.1, KILLS);
        // The rule of the original is there, and off until it is wanted.
        let numen = KILLS * if second_numen { 2 } else { 1 };
        assert_eq!((couple.1, married.1), (numen, numen));
    }
}
