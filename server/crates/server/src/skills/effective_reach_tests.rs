use super::*;

fn catalogue() -> crate::skills::SkillCatalogue {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    crate::skills::SkillCatalogue::load_required(&data).expect("required catalogue")
}

/// Whether a cast from `actor` aimed at `target` covers `target`.
fn covers(
    template: &SkillTemplate,
    level: &SkillLevel,
    actor: (u16, u16),
    target: (u16, u16),
) -> bool {
    let direction = crate::movement::source_direction_from_vector(
        i32::from(target.0) - i32::from(actor.0),
        i32::from(target.1) - i32::from(actor.1),
    );
    crate::skills::source_movement_contains(
        template.move_code,
        actor.0,
        actor.1,
        target.0,
        target.1,
        direction,
        7,
        level.timing.aoe_range,
        level.timing.max_distance,
        target.0,
        target.1,
    )
}

/// Player attack skills drawn from the caster (moves 0, 17, 22-25, 29).
fn caster_drawn(catalogue: &crate::skills::SkillCatalogue) -> Vec<&SkillTemplate> {
    let mut skills: Vec<_> = catalogue
        .by_id
        .values()
        .filter(|template| {
            template.func == "3"
                && ["释家", "道家", "儒家", "新增"]
                    .iter()
                    .any(|school| template.id.starts_with(school))
                && matches!(template.move_code, 0 | 17 | 22..=25 | 29)
        })
        .collect();
    skills.sort_by(|a, b| a.id.cmp(&b.id));
    skills
}

#[test]
fn an_owner_region_reaches_only_its_area_around_the_caster() {
    // Arrange: 须弥显圣刃 (释家 default F3), move 17, 范围 200.
    let catalogue = catalogue();
    let template = catalogue.get_by_id("释家/武道/005").expect("须弥显圣刃");

    // Act
    let reach = source_skill_effective_reach(template, &template.levels[0]);

    // Assert
    assert_eq!(reach, (200, 100));
}

#[test]
fn a_landing_or_tracking_skill_keeps_the_magic_rectangle() {
    // Arrange: 烽火无尽 lands around its aim, 乾坤符 tracks its target.
    let catalogue = catalogue();
    let skills = ["儒家/火系/011", "道家/符术/001"].map(|id| catalogue.get_by_id(id).unwrap());

    // Act
    let reaches =
        skills.map(|template| source_skill_effective_reach(template, &template.levels[0]));

    // Assert
    assert_eq!(reaches, [(400, 300); 2]);
}

#[test]
fn every_caster_drawn_attack_covers_a_target_at_the_edge_of_its_reach() {
    // Arrange
    let catalogue = catalogue();
    let skills = caster_drawn(&catalogue);
    assert!(
        skills.len() >= 10,
        "found {} caster-drawn attacks",
        skills.len()
    );
    let actor = (4_000, 4_000);

    // Act
    let misses: Vec<_> = skills
        .iter()
        .flat_map(|template| {
            template
                .levels
                .iter()
                .enumerate()
                .flat_map(move |(index, level)| {
                    let (x, y) = source_skill_effective_reach(template, level);
                    let (x, y) = (i32::from(x), i32::from(y));
                    // A walk (22-25) steps 32 px at a time: straight up or down
                    // its `aoe/2` boxes leave gaps the source has as well.
                    let vertical = !matches!(template.move_code, 22..=25);
                    [(x, 0), (-x, 0), (x, y), (-x, -y), (x, -y), (0, y)]
                        .into_iter()
                        .filter(move |offset| vertical || offset.0 != 0)
                        .filter_map(move |offset| {
                            let target = (
                                (i32::from(actor.0) + offset.0) as u16,
                                (i32::from(actor.1) + offset.1) as u16,
                            );
                            (!covers(template, level, actor, target)).then(|| {
                                format!("{} level {} at {offset:?}", template.id, index + 1)
                            })
                        })
                })
        })
        .collect();

    // Assert
    assert!(
        misses.is_empty(),
        "casts that miss inside their reach: {misses:?}"
    );
}

#[test]
fn an_owner_region_cast_from_the_magic_rectangle_edge_misses() {
    // Arrange: the Assistant used to cast 须弥显圣刃 from up to 400 px.
    let catalogue = catalogue();
    let template = catalogue.get_by_id("释家/武道/005").unwrap();
    let actor = (4_000, 4_000);

    // Act
    let hit = covers(template, &template.levels[0], actor, (4_300, 4_000));

    // Assert
    assert!(!hit);
}
