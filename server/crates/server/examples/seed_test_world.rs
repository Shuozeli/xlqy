//! Seed one declared test world into a new isolated namespace.
//!
//! This is Arrange-only tooling: it refuses a non-empty namespace and writes
//! only a secret-free provenance receipt.

use anyhow::{Context, Result};
use std::{collections::BTreeMap, path::PathBuf};
use xlqy3_server::test_world_harness::{seed_world_source, SeedTestWorldOptions};

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let data = PathBuf::from(args.next().context("data directory")?);
    let declaration = PathBuf::from(args.next().context("world declaration")?);
    let output = PathBuf::from(args.next().context("new provenance output")?);
    let storage = args
        .next()
        .context("isolated SQLite storage URL (sqlite:/absolute/path)")?;
    let password = args.next().context("test-default password")?;
    let build_identity = args.next().context("build identity")?;
    anyhow::ensure!(args.next().is_none(), "unexpected argument");
    anyhow::ensure!(!output.exists(), "preserve existing provenance output");

    let source = std::fs::read_to_string(&declaration)
        .with_context(|| format!("read {}", declaration.display()))?;
    let seeded = seed_world_source(
        &storage,
        &data,
        &source,
        &SeedTestWorldOptions {
            test_default_password: password,
            environment: BTreeMap::new(),
            build_identity,
        },
    )?;
    std::fs::write(&output, serde_json::to_vec_pretty(&seeded.provenance)?)
        .with_context(|| format!("write {}", output.display()))?;
    println!("{}", output.display());
    Ok(())
}
