//! Client half of the monster-magic E2E: given the server's NPC
//! `SkillPresentation` stream (`Released`, then exploding `Retired`), the
//! embedded skill manifest must declare the monster 法术文件 and the VFX
//! machine must spawn its source images. The caster's `NPC_MAGIC` pose (state
//! 13 → 攻击, `DoMagic(..., NPC_ATTACK)`) is covered by
//! `game_render/actors/remote_action/tests.rs`.

use std::collections::BTreeSet;
use xlqy_core::{SkillPresentation, SkillPresentationKind, SkillVfxMachine, SkillVisualStage};

const MAGIC_SKILL: &str = "怪物/电疾之悟";
const NPC_ID: &str = "npc-spawn/怪物法术测试地图/千年古藤/0";

fn skills() -> crate::Skills {
    crate::Skills {
        m: crate::presentation::embedded_manifests("assets").skills,
        have: true,
    }
}

fn server_event(kind: SkillPresentationKind) -> SkillPresentation {
    let retired = kind == SkillPresentationKind::Retired;
    SkillPresentation {
        kind,
        cast_id: format!("npc-magic:{NPC_ID}:entity/player/受法术者:1056:1008"),
        geometry_seed: "1".into(),
        actor_id: NPC_ID.into(),
        target_id: "entity/player/受法术者".into(),
        skill_id: MAGIC_SKILL.into(),
        level: 1,
        actor_x: 1_000,
        actor_y: 1_008,
        target_x: 1_056,
        target_y: 1_008,
        direction: 2,
        geometry_phase: 0,
        retire_x: if retired { 1_056 } else { 0 },
        retire_y: if retired { 1_008 } else { 0 },
        explode: retired,
        map_id: "怪物法术测试地图".into(),
        timer_carry: 0,
        duration_ms: 0,
    }
}

/// `\Skill\怪物\X.txt` → `怪物/X`, matching the server's case-insensitive
/// Windows path normalization.
fn source_skill_id(file: &str) -> String {
    let normalized = file.trim().replace('\\', "/");
    let value = normalized.trim_start_matches('/');
    let value = match value.get(..6) {
        Some(prefix) if prefix.eq_ignore_ascii_case("skill/") => &value[6..],
        _ => value,
    };
    value
        .strip_suffix(".txt")
        .or_else(|| value.strip_suffix(".TXT"))
        .unwrap_or(value)
        .to_string()
}

#[test]
fn monster_magic_file_has_a_drawable_presentation() {
    // Arrange
    let skills = skills();

    // Act
    let declaration = crate::skill_visual_declaration(&skills, MAGIC_SKILL);

    // Assert: 电疾之悟.txt 爆炸 = \Magic\儒家\电系\电疾之悟.img, 8 frames.
    let declaration = declaration.expect("monster 法术文件 is missing from ui_skills.json");
    assert!(declaration.offensive);
    assert_eq!(declaration.explode.map(|clip| clip.frame_count), Some(8));
    let frames = skills.m["presentations"][MAGIC_SKILL]["stages"]["explode"]["frames"]
        .as_array()
        .expect("explode frames");
    assert!(frames
        .iter()
        .all(|frame| frame.as_str().is_some_and(|url| url.ends_with(".png") && url.contains("/skills/"))));
}

#[test]
fn every_resolvable_monster_magic_file_is_declared() {
    // Arrange: every 法术文件 the selected monster templates can cast.
    let templates: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../data/monsters/templates.json"),
        )
        .expect("selected monster templates"),
    )
    .unwrap();
    let referenced: BTreeSet<String> = templates
        .as_array()
        .unwrap()
        .iter()
        .filter(|template| template["magic_count"].as_u64().unwrap_or(0) > 0)
        .flat_map(|template| template["magic_files"].as_array().cloned().unwrap_or_default())
        .filter_map(|file| file.as_str().filter(|file| !file.is_empty()).map(source_skill_id))
        .collect();
    let skills = skills();

    // Act
    let undeclared: Vec<&str> = referenced
        .iter()
        .filter(|id| crate::skill_visual_declaration(&skills, id).is_none())
        .map(String::as_str)
        .collect();

    // Assert: only the three TXT files absent from the original package.
    assert_eq!(
        undeclared,
        vec!["怪物/天相宝轮", "怪物/央掘魔罗斩", "怪物/闪雷之劫"],
        "{} referenced monster magic files",
        referenced.len()
    );
}

#[test]
fn npc_cast_and_impact_spawn_the_monster_explosion() {
    // Arrange
    let skills = skills();
    let declaration = crate::skill_visual_declaration(&skills, MAGIC_SKILL)
        .expect("monster 法术文件 is missing from ui_skills.json");
    let mut machine = SkillVfxMachine::default();
    machine.apply(&server_event(SkillPresentationKind::Released), &declaration, 0);

    // Act: the server's delay-1 impact boundary.
    machine.apply(&server_event(SkillPresentationKind::Retired), &declaration, 1_000);

    // Assert
    let explosion = machine
        .active()
        .iter()
        .find(|visual| visual.stage == SkillVisualStage::Explode)
        .expect("monster magic impact spawns no explosion");
    assert_eq!(explosion.skill_id, MAGIC_SKILL);
    assert_eq!((explosion.origin.x, explosion.origin.y), (1_056, 1_008));
    assert_eq!(explosion.map_id, "怪物法术测试地图");
}
