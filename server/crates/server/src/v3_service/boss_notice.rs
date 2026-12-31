//! What a player reads about the bosses on entering the game.
//!
//! The spawn announcement is sent once, at the moment a boss appears. After a
//! server start they appear, or stand where they stood, before anybody has
//! logged in, so without these lines nobody would know where they are.

use super::{BossKind, LiveBossInstance, V3RuntimeService};

impl V3RuntimeService {
    /// One line per boss kind that has living bosses, with minimap places.
    pub(crate) fn living_boss_lines(&self) -> Vec<String> {
        let places = |kind: BossKind| {
            let living = self.bosses.values().filter(|boss| boss.alive && boss.kind == kind);
            living.map(place).collect::<Vec<_>>().join("、")
        };
        let mut lines = Vec::new();
        let fixed = places(BossKind::Fixed);
        if !fixed.is_empty() {
            lines.push(xlqy3_shared::tr!("【世界首领】现在还在（小地图坐标）：{}", fixed));
        }
        let rare = places(BossKind::Rare);
        if !rare.is_empty() {
            lines.push(xlqy3_shared::tr!("【稀有首领】现在还在（小地图坐标）：{}", rare));
        }
        let mount = places(BossKind::Mount);
        if !mount.is_empty() {
            lines.push(xlqy3_shared::tr!("【坐骑首领】现在还在（小地图坐标）：{}", mount));
        }
        lines
    }
}

/// `武当山 77,203「武当魔尊」`, in the steps the minimap shows under the
/// cursor (see `format_boss_spawn_announcement`).
fn place(boss: &LiveBossInstance) -> String {
    let [x, y] = boss.coord;
    format!("{} {},{}「{}」", boss.map_name, x / 128, y / 64, boss.name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;

    fn service_with_bosses() -> V3RuntimeService {
        let mut service = V3RuntimeService::without_storage();
        let mut rng = rand::rngs::StdRng::seed_from_u64(7);
        service.tick(1_760_000_000_000, &mut rng);
        service
    }

    #[test]
    fn every_living_boss_is_named_with_the_place_the_minimap_shows() {
        // Arrange
        let mut service = service_with_bosses();
        let boss = service.bosses.values_mut().find(|boss| boss.kind == BossKind::Rare).unwrap();
        boss.coord = [12_576, 5_072];
        let expected = format!("{} 98,79「{}」", boss.map_name, boss.name);

        // Act
        let lines = service.living_boss_lines();

        // Assert
        assert_eq!(lines.len(), 2);
        assert!(lines[1].contains(&expected), "{}", lines[1]);
        for boss in service.bosses.values().filter(|boss| boss.alive) {
            let line = &lines[usize::from(boss.kind == BossKind::Rare)];
            assert!(line.contains(&boss.name), "{} missing in {line}", boss.name);
        }
    }

    #[test]
    fn a_dead_boss_is_not_named() {
        // Arrange
        let mut service = service_with_bosses();
        let boss = service.bosses.values_mut().find(|boss| boss.kind == BossKind::Fixed).unwrap();
        boss.alive = false;
        let name = boss.name.clone();

        // Act
        let lines = service.living_boss_lines();

        // Assert
        assert!(!lines[0].contains(&name), "{}", lines[0]);
    }

    #[test]
    fn nothing_is_said_while_no_boss_lives() {
        // Arrange
        let mut service = service_with_bosses();
        service.bosses.values_mut().for_each(|boss| boss.alive = false);

        // Act
        let lines = service.living_boss_lines();

        // Assert
        assert!(lines.is_empty());
    }
}
