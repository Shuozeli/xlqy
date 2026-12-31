//! `xlqy3-scriptc`: Offline compiler for XLQY 3.0 Script IR v2 (`scripts.fbs`).
//!
//! Usage:
//!   xlqy3-scriptc [--data-dir <path>] [--out <path>] [--check] [--audit]

mod compile;
mod emit;
mod encode_atoms;
mod input;
mod presentation;

#[allow(dead_code, unused_imports, clippy::all)]
mod schema {
    include!(concat!(env!("OUT_DIR"), "/script_catalogue_generated.rs"));
}

use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};
use std::path::PathBuf;

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn main() -> Result<()> {
    let mut data_dir = PathBuf::from("data");
    let mut out_path: Option<PathBuf> = None;
    let mut check_only = false;
    let mut audit_only = false;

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
            "--audit" => audit_only = true,
            "-h" | "--help" => {
                println!(
                    "xlqy3-scriptc [--data-dir <dir>] [--out <file>] [--check] [--audit]"
                );
                return Ok(());
            }
            other => bail!("unknown argument: {other}"),
        }
    }

    let ir_path = data_dir.join("tasks/task_ir.json");
    let pres_path = data_dir.join("tasks/task_presentation.json");
    let target_path = out_path.unwrap_or_else(|| data_dir.join("tasks/scripts.fbs"));

    let (ir, ir_bytes) = input::load_task_ir(&ir_path)?;
    let (pres, pres_bytes) = presentation::load_and_validate_presentation(&pres_path, &ir)?;
    let ir_sha256 = sha256_hex(&ir_bytes);
    let pres_sha256 = sha256_hex(&pres_bytes);

    let (compiled_bytes, stats) =
        compile::compile_to_flatbuffers(&ir, &pres, &ir_sha256, &pres_sha256)?;

    let input_total = ir_bytes.len() + pres_bytes.len();
    let ratio = (compiled_bytes.len() as f64) * 100.0 / (input_total as f64);
    println!("xlqy3-scriptc Phase 1 compilation summary:");
    println!(
        "  scripts: {} client + {} server = {} total",
        stats.source_client_script_count,
        stats.source_server_script_count,
        stats.source_client_script_count + stats.source_server_script_count
    );
    println!(
        "  instructions: {} compiled (stripped {} comments, {} unreachable)",
        stats.compiled_instruction_count,
        stats.stripped_comment_count,
        stats.stripped_unreachable_count
    );
    println!(
        "  raw lines: {} stripped, {} retained (legacy raw-replay / Phase 1 patch hooks)",
        stats.stripped_raw_count, stats.retained_raw_count
    );
    println!(
        "  optimizations: {} deduplicated strings, {} precomputed If->EndIf jumps",
        stats.string_pool_count, stats.precomputed_if_jump_count
    );
    println!(
        "  static audit: {} dangling handoffs, {} truncated legacy scripts",
        stats.dangling_handoff_count, stats.truncated_script_count
    );
    println!(
        "  size: {:.2} MiB JSON -> {:.2} MiB FlatBuffers ({:.1}% of original)",
        input_total as f64 / (1024.0 * 1024.0),
        compiled_bytes.len() as f64 / (1024.0 * 1024.0),
        ratio
    );

    if audit_only {
        return Ok(());
    }
    if check_only {
        let existing = std::fs::read(&target_path)
            .with_context(|| format!("read existing {}", target_path.display()))?;
        if existing != compiled_bytes {
            bail!(
                "{} is out of date with task_ir.json / task_presentation.json; re-run xlqy3-scriptc",
                target_path.display()
            );
        }
        println!("  check: OK ({})", target_path.display());
        return Ok(());
    }

    std::fs::write(&target_path, &compiled_bytes)
        .with_context(|| format!("write {}", target_path.display()))?;
    println!("  wrote: {}", target_path.display());
    Ok(())
}
