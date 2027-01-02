//! `xlqy3-scriptc`: Offline hybrid compiler, static checker, and mechanical
//! decompiler for XLQY 3.0 Script IR v2 (`scripts.fbs` + `data/scripts/**/*.xlqy`).
//!
//! Usage:
//!   xlqy3-scriptc [--data-dir <path>] [--out <path>] [--check] [--audit]
//!   xlqy3-scriptc decompile [--data-dir <path>] [--out-dir <path>] [--filter <batch>]

mod compile;
mod dsl;
mod emit;
mod encode_atoms;
mod encode_meta;
mod input;
mod presentation;

#[allow(dead_code, unused_imports, clippy::all)]
mod schema {
    include!(concat!(env!("OUT_DIR"), "/script_catalogue_generated.rs"));
}

use anyhow::{bail, Context, Result};
use compile::CompileInputs;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn matches_filter(script_id: &str, filter: &str) -> bool {
    match filter {
        "all" => true,
        "items" => script_id.starts_with(r"task\物品\") || script_id.starts_with(r"task\特殊道具\"),
        "phase2" => {
            script_id.starts_with(r"task\物品\")
                || script_id.starts_with(r"task\特殊道具\")
                || script_id.starts_with(r"task\宝洞\")
                || script_id == r"talk\杭州城\藏仙.txt"
                || script_id == r"talk\江陵府\藏仙.txt"
                || script_id.contains("主线任务")
                || script_id.contains("八仙")
                || script_id.contains("启缘使者")
                || script_id.contains("元神")
                || script_id.contains("情侣")
                || script_id.contains("结婚")
                || script_id.contains("离婚")
                || script_id.contains("师徒")
                || script_id.contains("出师")
                || script_id.contains("活动")
        }
        prefix => script_id.contains(prefix),
    }
}

fn run_decompile(args: &[String]) -> Result<()> {
    let mut data_dir = PathBuf::from("data");
    let mut out_dir: Option<PathBuf> = None;
    let mut ir_override: Option<PathBuf> = None;
    let mut filter = "phase2".to_owned();

    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "--data-dir" => {
                idx += 1;
                data_dir = PathBuf::from(args.get(idx).context("--data-dir requires a path")?);
            }
            "--ir" => {
                idx += 1;
                ir_override = Some(PathBuf::from(
                    args.get(idx).context("--ir requires a path")?,
                ));
            }
            "--out-dir" => {
                idx += 1;
                out_dir = Some(PathBuf::from(
                    args.get(idx).context("--out-dir requires a path")?,
                ));
            }
            "--filter" => {
                idx += 1;
                filter = args
                    .get(idx)
                    .context("--filter requires a value")?
                    .clone();
            }
            other => bail!("unknown decompile argument: {other}"),
        }
        idx += 1;
    }

    let out_dir = out_dir.unwrap_or_else(|| data_dir.join("scripts"));
    let ir_path = ir_override.unwrap_or_else(|| data_dir.join("tasks/task_ir.json"));
    let (ir, _) = input::load_task_ir(&ir_path)?;

    let mut written = 0usize;
    let mut skipped = 0usize;
    for script in ir.client_scripts.iter().chain(&ir.server_scripts) {
        if !matches_filter(&script.id, &filter) {
            continue;
        }
        match dsl::decompile_and_verify(script) {
            Ok(source) => {
                let target = dsl::script_output_path(&out_dir, &script.id);
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)
                        .with_context(|| format!("create dir {}", parent.display()))?;
                }
                std::fs::write(&target, source)
                    .with_context(|| format!("write {}", target.display()))?;
                written += 1;
            }
            Err(err) => {
                eprintln!("  skip {}: {err:#}", script.id);
                skipped += 1;
            }
        }
    }
    println!(
        "xlqy3-scriptc decompile (filter={filter}): wrote {written} verified .xlqy scripts, skipped {skipped} -> {}",
        out_dir.display()
    );
    Ok(())
}

fn compile_all(data_dir: &Path) -> Result<(Vec<u8>, compile::AuditStats, usize, dsl::LoadedDslDirectory)> {
    let pres_path = data_dir.join("tasks/task_presentation.json");
    let obj_path = data_dir.join("tasks/task_objectives.json");
    let map_path = data_dir.join("monsters/by_map.json");
    let dialogue_path = data_dir.join("ui/dialogue_assets.json");
    let scripts_dir = data_dir.join("scripts");

    let dsl = dsl::load_dsl_directory(&scripts_dir)?;
    let server_scripts: Vec<&input::IrScript> = dsl
        .scripts
        .values()
        .filter(|c| c.script.runtime == "server")
        .map(|c| &c.script)
        .collect();
    let (pres, pres_bytes) = presentation::load_and_validate_presentation(&pres_path, &server_scripts)?;
    let (objectives, obj_bytes) = input::load_task_objectives(&obj_path)?;
    let (placements, map_bytes) = input::load_quest_people_placements(&map_path)?;
    let (head_paths, dialogue_bytes) = input::load_dialogue_head_paths(&dialogue_path)?;

    let pres_sha256 = sha256_hex(&pres_bytes);
    let obj_sha256 = sha256_hex(&obj_bytes);
    let dialogue_sha256 = sha256_hex(&dialogue_bytes);

    let (compiled_bytes, stats) = compile::compile_to_flatbuffers(&CompileInputs {
        pres: &pres,
        objectives: &objectives,
        quest_people_placements: &placements,
        dialogue_head_paths: &head_paths,
        dsl: &dsl,
        presentation_sha256: &pres_sha256,
        objectives_sha256: &obj_sha256,
        dialogue_assets_sha256: &dialogue_sha256,
    })?;

    let input_total =
        dsl.total_source_bytes + pres_bytes.len() + obj_bytes.len() + map_bytes.len() + dialogue_bytes.len();
    Ok((compiled_bytes, stats, input_total, dsl))
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("decompile") {
        return run_decompile(&args[1..]);
    }

    let mut data_dir = PathBuf::from("data");
    let mut out_path: Option<PathBuf> = None;
    let mut check_only = false;
    let mut audit_only = false;

    let mut idx = 0;
    while idx < args.len() {
        match args[idx].as_str() {
            "--data-dir" => {
                idx += 1;
                data_dir = PathBuf::from(args.get(idx).context("--data-dir requires a path")?);
            }
            "--out" => {
                idx += 1;
                out_path = Some(PathBuf::from(
                    args.get(idx).context("--out requires a path")?,
                ));
            }
            "--check" => check_only = true,
            "--audit" => audit_only = true,
            "-h" | "--help" => {
                println!(
                    "xlqy3-scriptc [--data-dir <dir>] [--out <file>] [--check] [--audit]\n\
                     xlqy3-scriptc decompile [--data-dir <dir>] [--out-dir <dir>] [--filter <phase2|items|all>]"
                );
                return Ok(());
            }
            other => bail!("unknown argument: {other}"),
        }
        idx += 1;
    }

    let target_path = out_path.unwrap_or_else(|| data_dir.join("tasks/scripts.fbs"));
    let (compiled_bytes, stats, input_total, dsl) = compile_all(&data_dir)?;

    let ratio = (compiled_bytes.len() as f64) * 100.0 / (input_total as f64);
    println!("xlqy3-scriptc Phase 3 pure-.xlqy compilation summary:");
    println!(
        "  scripts: {} client + {} server = {} total ({} .xlqy DSL, {} legacy JSON)",
        stats.source_client_script_count,
        stats.source_server_script_count,
        stats.source_client_script_count + stats.source_server_script_count,
        stats.dsl_script_count,
        stats.legacy_script_count
    );
    println!(
        "  task metadata: {} objectives ({} steps, {} requirements), NPC task marks + dialogue heads embedded",
        stats.task_objective_count,
        stats.task_objective_step_count,
        stats.task_objective_requirement_count
    );
    println!(
        "  instructions: {} compiled (stripped {} comments, {} unreachable)",
        stats.compiled_instruction_count,
        stats.stripped_comment_count,
        stats.stripped_unreachable_count
    );
    println!(
        "  raw lines: {} stripped, {} retained",
        stats.stripped_raw_count, stats.retained_raw_count
    );
    println!(
        "  optimizations: {} deduplicated strings, {} precomputed If->EndIf jumps, {} batch-eligible items",
        stats.string_pool_count, stats.precomputed_if_jump_count, stats.batch_item_script_count
    );
    println!(
        "  static audit: {} dangling handoffs, {} truncated legacy, {} legacy unguarded item returns, {} tr() keys",
        stats.dangling_handoff_count,
        stats.truncated_script_count,
        dsl.legacy_unguarded_returns,
        dsl.tr_registry.entries.len()
    );
    println!(
        "  size: {:.2} MiB .xlqy + metadata inputs -> {:.2} MiB FlatBuffers ({:.1}%)",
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
                "{} is out of date with scripts/ or task metadata; re-run xlqy3-scriptc",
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
