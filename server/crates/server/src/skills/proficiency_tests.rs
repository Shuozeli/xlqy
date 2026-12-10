use super::*;

#[test]
fn level_one_mining_upgrade_requires_four_hundred_proficiency_and_one_point() {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = SkillCatalogue::load_required(&data).unwrap();
    let mining = catalogue.get_by_id("生活/挖矿").unwrap();
    for (exp, points, expected) in [
        (399, 80, Err("Need 400 proficiency")),
        (400, 0, Err("Need a life skill point")),
        (400, 80, Ok(2)),
    ] {
        // Arrange
        let mut player = PlayerState {
            progress: xlqy3_shared::models::PlayerProgress {
                level: 80,
                live_pts: points,
                ..Default::default()
            },
            ..Default::default()
        };
        player.skills.push(SkillEntry {
            skill_id: mining.id.clone(),
            name: mining.name.clone(),
            level: 1,
            exp,
            cooldown_ticks: 0,
        });
        // Act
        let result = upgrade_skill(&mut player, &catalogue, mining);
        // Assert
        assert_eq!(result.as_ref().copied().map_err(String::as_str), expected);
        if result.is_ok() {
            assert_eq!(
                (
                    player.skills[0].level,
                    player.skills[0].exp,
                    player.progress.live_pts
                ),
                (2, 0, 79)
            );
        } else {
            assert_eq!(
                (
                    player.skills[0].level,
                    player.skills[0].exp,
                    player.progress.live_pts
                ),
                (1, exp, points)
            );
        }
    }
}
