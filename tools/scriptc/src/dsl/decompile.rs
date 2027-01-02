//! Mechanical decompiler from legacy `IrScript` to readable `.xlqy` source,
//! with built-in 100% lossless round-trip parity verification.

use crate::emit::{instruction_needs_raw, script_keep_all_raw, script_needs_raw_replay};
use crate::input::{IrArgument, IrInstruction, IrOperand, IrScript};
use anyhow::{bail, ensure, Result};
use std::collections::HashMap;
use std::fmt::Write as _;

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\0' => out.push_str("\\0"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn format_cond_operand(op: &IrOperand) -> Result<String> {
    Ok(match op.kind.as_str() {
        "variable" => {
            let canon = format!("${}", op.name);
            if !op.raw.is_empty() && op.raw != canon {
                format!("{canon} @raw({})", esc(&op.raw))
            } else {
                canon
            }
        }
        "integer" => {
            let canon = op.value.to_string();
            if !op.raw.is_empty() && op.raw != canon {
                format!("{canon} @raw({})", esc(&op.raw))
            } else {
                canon
            }
        }
        "invalid" => format!("invalid({}, raw = {})", esc(&op.name), esc(&op.raw)),
        other => bail!("unsupported condition operand kind '{other}'"),
    })
}

fn is_plain_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    let start_ok = first.is_alphabetic() || first == '_' || (!first.is_ascii() && !first.is_whitespace());
    start_ok
        && chars.all(|c| c.is_alphanumeric() || c == '_' || (!c.is_ascii() && !c.is_whitespace()))
}

fn format_name(name: &str) -> String {
    if is_plain_ident(name) {
        name.to_owned()
    } else {
        esc(name)
    }
}

fn format_arg(arg: &IrArgument) -> Result<String> {
    let (base, canon) = match arg.kind.as_str() {
        "integer" => {
            let v = arg.value.as_i64().unwrap_or(0);
            let s = v.to_string();
            (s.clone(), Some(s))
        }
        "bool" => {
            let b = arg.value.as_bool().unwrap_or(false);
            let s = b.to_string();
            (s.clone(), Some(s))
        }
        "string" => {
            let s = arg.value.as_str().unwrap_or("");
            (esc(s), Some(format!("\"{s}\"")))
        }
        "variable" => {
            let canon = format!("${}", arg.name);
            let valid_var = !arg.name.is_empty()
                && arg.name.chars().all(|c| {
                    c.is_alphanumeric() || c == '_' || (!c.is_ascii() && !c.is_whitespace())
                });
            let base = if valid_var {
                canon.clone()
            } else {
                format!("var({})", esc(&arg.name))
            };
            (base, Some(canon))
        }
        "" | "empty" => ("_".to_owned(), Some(String::new())),
        "malformed-string" => {
            let s = arg.value.as_str().unwrap_or("");
            (format!("malformed({})", esc(s)), None)
        }
        "raw" => (format!("raw({})", esc(&arg.raw)), Some(arg.raw.clone())),
        other => bail!("unsupported argument kind '{other}'"),
    };
    if !arg.raw.is_empty() && canon.as_deref() != Some(arg.raw.as_str()) {
        Ok(format!("{base} @raw({})", esc(&arg.raw)))
    } else {
        Ok(base)
    }
}

fn format_args_list(args: &[IrArgument]) -> Result<String> {
    let mut parts = Vec::with_capacity(args.len());
    for a in args {
        parts.push(format_arg(a)?);
    }
    Ok(parts.join(", "))
}

fn raw_suffix(keep_all_raw: bool, ins: &IrInstruction) -> String {
    if instruction_needs_raw(keep_all_raw, ins) && !ins.raw.is_empty() {
        format!(" @raw({})", esc(&ins.raw))
    } else {
        String::new()
    }
}

fn is_default_say_args(ins: &IrInstruction) -> bool {
    ins.arguments.len() == 3
        && ins.arguments[0].kind == "string"
        && ins.arguments[0].value.as_str() == Some(ins.portrait.as_str())
        && ins.arguments[0].raw == format!("\"{}\"", ins.portrait)
        && ins.arguments[1].kind == "string"
        && ins.arguments[1].value.as_str() == Some(ins.speaker.as_str())
        && ins.arguments[1].raw == format!("\"{}\"", ins.speaker)
        && ins.arguments[2].kind == "string"
        && ins.arguments[2].value.as_str() == Some(ins.text.as_str())
        && ins.arguments[2].raw == format!("\"{}\"", ins.text)
}

fn is_default_choice_args(ins: &IrInstruction) -> bool {
    if ins.arguments.len() != 2 + ins.choices.len() {
        return false;
    }
    let check_s = |a: &IrArgument, expected: &str| {
        a.kind == "string"
            && a.value.as_str() == Some(expected)
            && a.raw == format!("\"{expected}\"")
    };
    if !check_s(&ins.arguments[0], &ins.portrait) || !check_s(&ins.arguments[1], &ins.speaker) {
        return false;
    }
    ins.choices
        .iter()
        .enumerate()
        .all(|(i, c)| check_s(&ins.arguments[2 + i], &c.label))
}

fn is_default_read_choice_args(ins: &IrInstruction) -> bool {
    ins.arguments.len() == 1
        && ins.arguments[0].kind == "variable"
        && ins.arguments[0].name == ins.target.name
        && ins.arguments[0].raw == format!("${}", ins.target.name)
}

fn is_default_handoff_args(ins: &IrInstruction) -> bool {
    ins.arguments.len() == 1
        && ins.arguments[0].kind == "string"
        && ins.arguments[0].value.as_str() == Some(ins.target.name.as_str())
        && ins.arguments[0].raw == format!("\"{}\"", ins.target.name)
}

pub fn decompile_script(script: &IrScript) -> Result<String> {
    let raw_replay = script_needs_raw_replay(script);
    let keep_all_raw = script_keep_all_raw(script);
    let kept: Vec<&IrInstruction> = script
        .instructions
        .iter()
        .filter(|ins| ins.source_vm_reachable && (raw_replay || ins.op != "comment"))
        .collect();

    // Map old instruction index -> kept index, and recover proc/label names by kept index.
    let mut old_to_kept: Vec<Option<usize>> = vec![None; script.instructions.len()];
    let mut k_idx = 0usize;
    for (old, ins) in script.instructions.iter().enumerate() {
        if ins.source_vm_reachable && (raw_replay || ins.op != "comment") {
            old_to_kept[old] = Some(k_idx);
            k_idx += 1;
        }
    }
    let mut proc_name_at: HashMap<usize, String> = HashMap::new();
    for (name, &old) in &script.procedure_indices {
        if let Some(Some(ki)) = old_to_kept.get(old) {
            proc_name_at.insert(*ki, name.clone());
        }
    }
    let mut label_name_at: HashMap<usize, String> = HashMap::new();
    for (name, &old) in &script.label_indices {
        if let Some(Some(ki)) = old_to_kept.get(old) {
            label_name_at.insert(*ki, name.clone());
        }
    }

    // Match balanced `proc`..`end_proc` and `if`..`end_if` pairs.
    let mut proc_matches: HashMap<usize, usize> = HashMap::new();
    let mut proc_stack: Vec<usize> = Vec::new();
    let mut if_matches: HashMap<usize, usize> = HashMap::new();
    let mut if_stack: Vec<usize> = Vec::new();
    let mut unbalanced = false;
    let mut has_unsupported = false;

    for (idx, ins) in kept.iter().enumerate() {
        match ins.op.as_str() {
            "proc" => proc_stack.push(idx),
            "end_proc" => {
                if let Some(open) = proc_stack.pop() {
                    // Only pair as structured block if no unclosed `if` inside this proc
                    if if_stack.last().is_none_or(|&i| i < open) {
                        proc_matches.insert(open, idx);
                    } else {
                        unbalanced = true;
                    }
                } else {
                    unbalanced = true;
                }
            }
            "if" => if_stack.push(idx),
            "end_if" => {
                if let Some(open) = if_stack.pop() {
                    if proc_stack.last().is_none_or(|&p| p < open) {
                        if_matches.insert(open, idx);
                    } else {
                        unbalanced = true;
                    }
                } else {
                    unbalanced = true;
                }
            }
            "unsupported" => has_unsupported = true,
            "comment" => {}
            _ => {}
        }
    }
    if !proc_stack.is_empty() || !if_stack.is_empty() {
        unbalanced = true;
    }

    let is_item_script = script.runtime == "server"
        && (script.id.starts_with(r"task\物品\") || script.id.starts_with(r"task\特殊道具\"));
    let is_talk_script = script.runtime == "client" && script.id.starts_with(r"talk\");

    let mut out = String::with_capacity(4096);
    writeln!(out, "// Migrated from {}", script.id)?;

    // Attributes
    if !script.source.path.is_empty() || !script.source.sha256.is_empty() {
        write!(
            out,
            "#[source(path = {}, sha256 = {}, bytes = {}, encoding = {}",
            esc(&script.source.path),
            esc(&script.source.sha256),
            script.source.bytes,
            esc(&script.source.encoding)
        )?;
        if script.source.decode_replacement {
            write!(out, ", decode_replacement = true")?;
        }
        writeln!(out, ")]")?;
    }
    if script.entry_procedure != "Main" {
        writeln!(out, "#[entry({})]", esc(&script.entry_procedure))?;
    }
    if script.source_vm_parse_status != "source-vm-parseable"
        || script.source_vm_first_invalid_line.is_some()
    {
        write!(out, "#[status({}", esc(&script.source_vm_parse_status))?;
        if let Some(fl) = script.source_vm_first_invalid_line {
            write!(out, ", first_invalid_line = {fl}")?;
        }
        writeln!(out, ")]")?;
    }
    if keep_all_raw {
        writeln!(out, "#[keep_raw]")?;
    }
    if !kept.iter().any(|ins| ins.op == "proc") {
        writeln!(out, "#[no_implicit_proc]")?;
    }
    let mut allows = Vec::new();
    if is_item_script {
        allows.push("legacy_consume");
    }
    if unbalanced {
        allows.push("legacy_unbalanced");
    }
    if has_unsupported {
        allows.push("legacy_truncated");
    }
    if !allows.is_empty() {
        writeln!(out, "#[allow({})]", allows.join(", "))?;
    }

    // Header
    if is_item_script {
        let stem = script
            .id
            .rsplit('\\')
            .next()
            .unwrap_or(&script.id)
            .strip_suffix(".txt")
            .unwrap_or(&script.id);
        writeln!(
            out,
            "on_use item({}) id {} vpath {} {{",
            esc(stem),
            esc(&script.id),
            esc(&script.virtual_path)
        )?;
    } else if is_talk_script {
        let npc = script
            .id
            .strip_prefix(r"talk\")
            .unwrap_or(&script.id)
            .strip_suffix(".txt")
            .unwrap_or(&script.id)
            .replace('\\', "/");
        writeln!(
            out,
            "on_talk npc({}) id {} vpath {} {{",
            esc(&npc),
            esc(&script.id),
            esc(&script.virtual_path)
        )?;
    } else {
        writeln!(
            out,
            "script {} {} vpath {} {{",
            script.runtime,
            esc(&script.id),
            esc(&script.virtual_path)
        )?;
    }

    emit_range(
        &mut out,
        &kept,
        0,
        kept.len(),
        1,
        keep_all_raw,
        &proc_matches,
        &if_matches,
        &proc_name_at,
        &label_name_at,
    )?;

    writeln!(out, "}}")?;
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn emit_range(
    out: &mut String,
    kept: &[&IrInstruction],
    start: usize,
    end: usize,
    depth: usize,
    keep_all_raw: bool,
    proc_matches: &HashMap<usize, usize>,
    if_matches: &HashMap<usize, usize>,
    proc_name_at: &HashMap<usize, String>,
    label_name_at: &HashMap<usize, String>,
) -> Result<()> {
    let indent = "    ".repeat(depth);
    let mut i = start;
    while i < end {
        let ins = kept[i];
        let line = ins.source_line;
        let rs = raw_suffix(keep_all_raw, ins);
        match ins.op.as_str() {
            "proc" => {
                let name = proc_name_at
                    .get(&i)
                    .map(String::as_str)
                    .filter(|s| !s.is_empty())
                    .or_else(|| (!ins.name.is_empty()).then_some(ins.name.as_str()))
                    .unwrap_or("Main");
                let name_tok = format_name(name);
                if let Some(&close_idx) = proc_matches.get(&i) {
                    if close_idx < end {
                        writeln!(out, "{indent}@{line} proc {name_tok}{rs} {{")?;
                        emit_range(
                            out,
                            kept,
                            i + 1,
                            close_idx,
                            depth + 1,
                            keep_all_raw,
                            proc_matches,
                            if_matches,
                            proc_name_at,
                            label_name_at,
                        )?;
                        let end_ins = kept[close_idx];
                        let ers = raw_suffix(keep_all_raw, end_ins);
                        writeln!(out, "{indent}}} @{}{ers}", end_ins.source_line)?;
                        i = close_idx + 1;
                        continue;
                    }
                }
                writeln!(out, "{indent}@{line} proc_open {name_tok}{rs}")?;
            }
            "end_proc" => {
                writeln!(out, "{indent}@{line} end_proc{rs}")?;
            }
            "label" => {
                let name = label_name_at
                    .get(&i)
                    .map(String::as_str)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(ins.name.as_str());
                writeln!(out, "{indent}@{line} label {}:{rs}", format_name(name))?;
            }
            "let" => {
                let t_raw = if !ins.target.raw.is_empty()
                    && ins.target.raw != format!("${}", ins.target.name)
                {
                    format!(" @raw({})", esc(&ins.target.raw))
                } else {
                    String::new()
                };
                writeln!(
                    out,
                    "{indent}@{line} let ${}{t_raw} = {}{rs}",
                    ins.target.name, ins.value.value
                )?;
            }
            "if" => {
                let lhs = format_cond_operand(&ins.left)?;
                let rhs = format_cond_operand(&ins.right)?;
                let op = &ins.operator.normalized;
                if let Some(&close_idx) = if_matches.get(&i) {
                    if close_idx < end {
                        writeln!(out, "{indent}@{line} if ({lhs} {op} {rhs}){rs} {{")?;
                        emit_range(
                            out,
                            kept,
                            i + 1,
                            close_idx,
                            depth + 1,
                            keep_all_raw,
                            proc_matches,
                            if_matches,
                            proc_name_at,
                            label_name_at,
                        )?;
                        let end_ins = kept[close_idx];
                        let ers = raw_suffix(keep_all_raw, end_ins);
                        writeln!(out, "{indent}}} @{}{ers}", end_ins.source_line)?;
                        i = close_idx + 1;
                        continue;
                    }
                }
                writeln!(out, "{indent}@{line} if_open ({lhs} {op} {rhs}){rs}")?;
            }
            "end_if" => {
                writeln!(out, "{indent}@{line} end_if{rs}")?;
            }
            "call" => {
                writeln!(out, "{indent}@{line} call {}{rs}", format_name(&ins.target.name))?;
            }
            "goto" => {
                writeln!(out, "{indent}@{line} goto {}{rs}", format_name(&ins.target.name))?;
            }
            "return" => {
                writeln!(out, "{indent}@{line} return{rs}")?;
            }
            "dialogue" => {
                write!(
                    out,
                    "{indent}@{line} say({}, {}",
                    esc(&ins.speaker),
                    esc(&ins.text)
                )?;
                if !ins.portrait.is_empty() {
                    write!(out, ", portrait = {}", esc(&ins.portrait))?;
                }
                if !ins.id.is_empty() {
                    write!(out, ", id = {}", esc(&ins.id))?;
                }
                if !is_default_say_args(ins) {
                    write!(out, ", args = [{}]", format_args_list(&ins.arguments)?)?;
                }
                writeln!(out, "){rs}")?;
            }
            "choice_prompt" => {
                write!(
                    out,
                    "{indent}@{line} prompt_choice(speaker = {}, portrait = {}",
                    esc(&ins.speaker),
                    esc(&ins.portrait)
                )?;
                if !ins.id.is_empty() {
                    write!(out, ", id = {}", esc(&ins.id))?;
                }
                write!(out, ", [")?;
                for (ci, c) in ins.choices.iter().enumerate() {
                    if ci > 0 {
                        write!(out, ", ")?;
                    }
                    write!(out, "{} => ({}, {})", c.source_ordinal, esc(&c.id), esc(&c.label))?;
                }
                write!(out, "]")?;
                if !is_default_choice_args(ins) {
                    write!(out, ", args = [{}]", format_args_list(&ins.arguments)?)?;
                }
                writeln!(out, "){rs}")?;
            }
            "read_choice" => {
                write!(out, "{indent}@{line} read_choice(${}", ins.target.name)?;
                if !is_default_read_choice_args(ins) {
                    write!(out, ", args = [{}]", format_args_list(&ins.arguments)?)?;
                }
                writeln!(out, "){rs}")?;
            }
            "script_handoff" => {
                let kw = match ins.host_name.as_str() {
                    "RunTask" => "run_task",
                    "RunScript" => "run_script",
                    other => bail!("unknown handoff host '{other}'"),
                };
                write!(out, "{indent}@{line} {kw}({}", esc(&ins.target.name))?;
                write!(out, ", target = {}", esc(&ins.normalized_target))?;
                if !ins.resolution.is_empty() {
                    write!(out, ", resolution = {}", esc(&ins.resolution))?;
                }
                if !is_default_handoff_args(ins) {
                    write!(out, ", args = [{}]", format_args_list(&ins.arguments)?)?;
                }
                writeln!(out, "){rs}")?;
            }
            "host_call" => {
                let args = format_args_list(&ins.arguments)?;
                writeln!(out, "{indent}@{line} {}({args}){rs}", ins.host_name)?;
            }
            "comment" => {
                writeln!(out, "{indent}@{line} comment({})", esc(&ins.raw))?;
            }
            "unsupported" => {
                writeln!(
                    out,
                    "{indent}@{line} unsupported(token = {}, reason = {}){rs}",
                    esc(&ins.token),
                    esc(&ins.reason)
                )?;
            }
            other => bail!("cannot decompile unknown op '{other}'"),
        }
        i += 1;
    }
    Ok(())
}

/// Asserts 100% lossless semantic parity between an original `IrScript` from
/// `task_ir.json` and the re-compiled `IrScript` from `.xlqy`.
pub fn verify_round_trip_parity(orig: &IrScript, compiled: &IrScript) -> Result<()> {
    let raw_replay = script_needs_raw_replay(orig);
    let keep_all_raw = script_keep_all_raw(orig);
    ensure!(orig.id == compiled.id, "id mismatch");
    ensure!(orig.runtime == compiled.runtime, "runtime mismatch");
    ensure!(orig.virtual_path == compiled.virtual_path, "virtual_path mismatch");
    ensure!(orig.source == compiled.source, "source mismatch");
    ensure!(orig.entry_procedure == compiled.entry_procedure, "entry_procedure mismatch");
    ensure!(
        orig.source_vm_parse_status == compiled.source_vm_parse_status,
        "parse_status mismatch"
    );
    ensure!(
        orig.source_vm_first_invalid_line == compiled.source_vm_first_invalid_line,
        "first_invalid_line mismatch"
    );

    let orig_exec: Vec<&IrInstruction> = orig
        .instructions
        .iter()
        .filter(|ins| ins.source_vm_reachable && (raw_replay || ins.op != "comment"))
        .collect();
    ensure!(
        orig_exec.len() == compiled.instructions.len(),
        "{}: instruction count {} != {}",
        orig.id,
        orig_exec.len(),
        compiled.instructions.len()
    );
    for (idx, (a, b)) in orig_exec.iter().zip(&compiled.instructions).enumerate() {
        ensure!(a.op == b.op, "{}[{idx}]: op {} != {}", orig.id, a.op, b.op);
        ensure!(
            a.source_line == b.source_line,
            "{}[{idx}]: line {} != {}",
            orig.id,
            a.source_line,
            b.source_line
        );
        ensure!(a.id == b.id, "{}[{idx}]: id", orig.id);
        ensure!(a.host_name == b.host_name, "{}[{idx}]: host_name", orig.id);
        ensure!(a.target.kind == b.target.kind && a.target.name == b.target.name && a.target.value == b.target.value, "{}[{idx}]: target", orig.id);
        ensure!(a.value.kind == b.value.kind && a.value.name == b.value.name && a.value.value == b.value.value, "{}[{idx}]: value", orig.id);
        ensure!(a.left.kind == b.left.kind && a.left.name == b.left.name && a.left.value == b.left.value, "{}[{idx}]: left", orig.id);
        ensure!(a.right.kind == b.right.kind && a.right.name == b.right.name && a.right.value == b.right.value, "{}[{idx}]: right", orig.id);
        ensure!(a.operator.normalized == b.operator.normalized, "{}[{idx}]: operator", orig.id);
        ensure!(a.arguments == b.arguments, "{}[{idx}]: args {:?} != {:?}", orig.id, a.arguments, b.arguments);
        ensure!(a.portrait == b.portrait, "{}[{idx}]: portrait", orig.id);
        ensure!(a.speaker == b.speaker, "{}[{idx}]: speaker", orig.id);
        ensure!(a.text == b.text, "{}[{idx}]: text", orig.id);
        ensure!(a.choices == b.choices, "{}[{idx}]: choices", orig.id);
        ensure!(a.target_runtime == b.target_runtime, "{}[{idx}]: target_runtime", orig.id);
        ensure!(a.normalized_target == b.normalized_target, "{}[{idx}]: normalized_target", orig.id);
        ensure!(a.resolution == b.resolution, "{}[{idx}]: resolution", orig.id);
        ensure!(a.token == b.token, "{}[{idx}]: token", orig.id);
        ensure!(a.reason == b.reason, "{}[{idx}]: reason", orig.id);
        if instruction_needs_raw(keep_all_raw, a) {
            ensure!(a.raw == b.raw, "{}[{idx}]: required raw {:?} != {:?}", orig.id, a.raw, b.raw);
        }
    }
    Ok(())
}
