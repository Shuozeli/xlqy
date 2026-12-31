//! CLI for `xlqy3-tablec`: offline compiler for `data/world_tables.fbs`.
//!
//! Usage:
//!   xlqy3-tablec [--data-dir <path>] [--out <path>] [--check]

use anyhow::{bail, Context, Result};
use std::path::PathBuf;
use xlqy3_tablec::compile_data_dir;

fn main() -> Result<()> {
    let mut data_dir = PathBuf::from("data");
    let mut out_path: Option<PathBuf> = None;
    let mut check_only = false;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--data-dir" => {
                data_dir = PathBuf::from(args.next().context("--data-dir requires a path")?);
            }
            "--out" => {
                out_path = Some(PathBuf::from(args.next().context("--out requires a path")?));
            }
            "--check" => check_only = true,
            "-h" | "--help" => {
                println!("xlqy3-tablec [--data-dir <dir>] [--out <file>] [--check]");
                return Ok(());
            }
            other => bail!("unknown argument: {other}"),
        }
    }

    let target_path = out_path.unwrap_or_else(|| data_dir.join("world_tables.fbs"));
    let (bytes, report) = compile_data_dir(&data_dir)?;

    let ratio = (report.flatbuffers_bytes as f64) * 100.0 / (report.total_json_bytes as f64);
    println!("xlqy3-tablec compilation summary:");
    println!("  source JSON files:  {}", report.source_file_count);
    println!(
        "  NPC catalogue:      {} templates, {} fixed spawns, {} population spawns",
        report.npc_templates, report.fixed_spawns, report.population_spawns
    );
    println!("  string pool:        {} unique interned strings", report.string_pool_entries);
    println!(
        "  size:               {:.2} MiB ({} B) JSON -> {:.2} MiB ({} B) FlatBuffers ({:.1}%)",
        report.total_json_bytes as f64 / (1024.0 * 1024.0),
        report.total_json_bytes,
        report.flatbuffers_bytes as f64 / (1024.0 * 1024.0),
        report.flatbuffers_bytes,
        ratio
    );

    if check_only {
        let existing = std::fs::read(&target_path)
            .with_context(|| format!("read existing {}", target_path.display()))?;
        if existing != bytes {
            bail!(
                "{} is out of date with source JSON tables; re-run xlqy3-tablec",
                target_path.display()
            );
        }
        println!("  check:              OK ({})", target_path.display());
        return Ok(());
    }

    std::fs::write(&target_path, &bytes)
        .with_context(|| format!("write {}", target_path.display()))?;
    println!("  wrote:              {}", target_path.display());
    Ok(())
}
