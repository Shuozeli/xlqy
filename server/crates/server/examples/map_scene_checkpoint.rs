//! Offline Arrange only. No server, cleanup, or existing-namespace overwrite.
use anyhow::{Context, Result};
use std::{collections::BTreeMap, path::PathBuf};
use xlqy3_server::test_world_harness::{scene_checkpoint, seed_world_source, SeedTestWorldOptions};

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let data = PathBuf::from(args.next().context("data directory")?);
    let assets = PathBuf::from(args.next().context("assets directory")?);
    let out = PathBuf::from(args.next().context("new output directory")?);
    let storage = args
        .next()
        .context("isolated SQLite storage URL (sqlite:/absolute/path)")?;
    anyhow::ensure!(args.next().is_none(), "unexpected argument");
    anyhow::ensure!(
        storage
            .split_once('#')
            .is_some_and(|(_, name)| name.starts_with("xlqy3_map_scene_e2e_")),
        "this fixture only writes its own map-scene namespace"
    );
    anyhow::ensure!(!out.exists(), "preserve existing evidence");
    let mut checkpoints = Vec::new();
    let mut accounts = Vec::new();
    for (index, (map, reference)) in [
        ("七星洞", "png/source/tile/七星洞/0085_f000.png"),
        ("武陵源", "png/source/tile/武陵源/1096_f000.png"),
    ]
    .into_iter()
    .enumerate()
    {
        let point = scene_checkpoint::locate(&data, &assets, map, reference)?;
        accounts.push(serde_json::json!({"id":format!("map-scene-{index}"),
            "password":{"kind":"test-default"},"characters":[{
                "id":format!("map-scene-{index}"),"name":format!("MapScene{index}"),
                "archetype":"fresh-character","profession":"taoist","gender":"female",
                "level":80,"ascension":3,"location":{"map":map,"x":point.position[0],"y":point.position[1]}
            }]}));
        checkpoints.push(point);
    }
    let source = serde_json::to_string_pretty(&serde_json::json!({
        "format":"xlqy-test-world","id":"map/scene-tile-url","random_seed":260910,
        "clock":{"kind":"system"},"accounts":accounts}))?;
    std::fs::create_dir(&out)?;
    std::fs::write(out.join("world.json"), &source)?;
    std::fs::write(
        out.join("checkpoints.json"),
        serde_json::to_vec_pretty(&checkpoints)?,
    )?;
    let seeded = seed_world_source(
        &storage,
        &data,
        &source,
        &SeedTestWorldOptions {
            test_default_password: "play".into(),
            environment: BTreeMap::new(),
            build_identity: "map-scene-checkpoint-20260910".into(),
        },
    )?;
    std::fs::write(
        out.join("provenance.json"),
        serde_json::to_vec_pretty(&seeded.provenance)?,
    )?;
    println!(
        "Seeded {} checkpoints; existing namespaces untouched",
        checkpoints.len()
    );
    Ok(())
}
