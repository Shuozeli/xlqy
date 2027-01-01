//! `.xlqy` Source DSL front-end: lexer, parser, static checker, lowering,
//! directory loader, and mechanical decompiler.

pub mod ast;
pub mod checker;
pub mod decompile;
pub mod lexer;
pub mod lower;
pub mod parser;
#[cfg(test)]
mod tests;

use crate::compile::canonical_script_id;
use crate::dsl::checker::{allows_batch, check_dsl_file, StaticCheckReport, TrRegistry};
use crate::dsl::decompile::{decompile_script, verify_round_trip_parity};
use crate::dsl::lower::lower_dsl_file;
use crate::dsl::parser::parse_dsl;
use crate::input::IrScript;
use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct CompiledDslScript {
    pub script: IrScript,
    pub report: StaticCheckReport,
}

pub struct LoadedDslDirectory {
    /// Canonical script id -> compiled IR + static check report.
    pub scripts: HashMap<String, CompiledDslScript>,
    pub tr_registry: TrRegistry,
    pub sources_sha256: String,
    pub legacy_unguarded_returns: usize,
    pub total_source_bytes: usize,
}

pub fn compile_dsl_source(source: &str, tr_reg: &mut TrRegistry) -> Result<CompiledDslScript> {
    let ast = parse_dsl(source)?;
    let mut report = check_dsl_file(&ast, tr_reg)?;
    let script = lower_dsl_file(&ast)?;
    report.allows_batch = allows_batch(&script);
    Ok(CompiledDslScript { script, report })
}

fn collect_xlqy_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir).with_context(|| format!("read dir {}", dir.display()))? {
        let path = entry?.path();
        if path.is_dir() {
            collect_xlqy_files(&path, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("xlqy") {
            out.push(path);
        }
    }
    Ok(())
}

pub fn load_dsl_directory(scripts_dir: &Path) -> Result<LoadedDslDirectory> {
    let mut files = Vec::new();
    collect_xlqy_files(scripts_dir, &mut files)?;
    files.sort();

    let mut hasher = Sha256::new();
    let mut scripts = HashMap::with_capacity(files.len());
    let mut tr_registry = TrRegistry::default();
    let mut legacy_unguarded_returns = 0usize;
    let mut total_source_bytes = 0usize;

    for path in &files {
        let rel = path
            .strip_prefix(scripts_dir)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        let content =
            std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
        total_source_bytes += content.len();
        hasher.update(rel.as_bytes());
        hasher.update([0u8]);
        hasher.update(content.as_bytes());
        hasher.update([0u8]);

        let compiled = compile_dsl_source(&content, &mut tr_registry)
            .with_context(|| format!("compile DSL {}", path.display()))?;
        legacy_unguarded_returns += compiled.report.legacy_unguarded_returns;
        let canon = canonical_script_id(&compiled.script.id);
        if scripts.insert(canon.clone(), compiled).is_some() {
            bail!(
                "duplicate .xlqy script id '{}' (canonical '{canon}') at {}",
                rel,
                path.display()
            );
        }
    }

    let digest = hasher.finalize();
    let mut sources_sha256 = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut sources_sha256, "{b:02x}");
    }

    Ok(LoadedDslDirectory {
        scripts,
        tr_registry,
        sources_sha256,
        legacy_unguarded_returns,
        total_source_bytes,
    })
}

pub fn decompile_and_verify(script: &IrScript) -> Result<String> {
    let source = decompile_script(script)?;
    let mut tr_reg = TrRegistry::default();
    let recompiled = compile_dsl_source(&source, &mut tr_reg)
        .with_context(|| format!("round-trip compile failed for {}", script.id))?;
    verify_round_trip_parity(script, &recompiled.script)
        .with_context(|| format!("round-trip parity failed for {}", script.id))?;
    Ok(source)
}

pub fn script_output_path(out_dir: &Path, script_id: &str) -> PathBuf {
    let rel = script_id.replace('\\', "/");
    let stripped = rel.strip_suffix(".txt").unwrap_or(&rel);
    out_dir.join(format!("{stripped}.xlqy"))
}
