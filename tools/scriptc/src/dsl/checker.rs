//! Fail-closed static checker for `.xlqy` scripts and static `allows_batch` derivation.

use crate::dsl::ast::*;
use crate::input::IrScript;
use anyhow::{bail, ensure, Result};
use std::collections::{BTreeMap, HashSet};

const BATCH_GRANTS: [&str; 11] = [
    "AddExp",
    "AddNumen",
    "AddFame",
    "AddHonor",
    "AddFlagTime",
    "AddPetExp",
    "AddRecover",
    "DropItem",
    "GiveGold",
    "GiveItem",
    "GiveTaskItem",
];

const BATCH_HARMLESS: [&str; 22] = [
    "AddEffect",
    "CheckDate",
    "CheckTime",
    "CmpPetLevel",
    "GetClassLevel",
    "GetClassType",
    "GetCombItemKind",
    "GetCombItemNum",
    "GetFlagTime",
    "GetHonor",
    "GetItemNum",
    "GetLevel",
    "GetMapPk",
    "GetNumen",
    "GetProfession",
    "GetSex",
    "MsgLog",
    "Random",
    "SendMsgToSpc",
    "SendMsgToWorld",
    "SetItemDate",
    "SetItemFlag",
];

#[derive(Debug, Default)]
pub struct TrRegistry {
    pub entries: BTreeMap<String, String>,
}

impl TrRegistry {
    pub fn record(&mut self, key: &str, zh_default: &str, context: &str) -> Result<()> {
        ensure!(!key.trim().is_empty(), "{context}: empty tr() key");
        ensure!(
            !zh_default.is_empty(),
            "{context}: empty zh_default for tr(\"{key}\")"
        );
        if let Some(existing) = self.entries.get(key) {
            ensure!(
                existing == zh_default,
                "{context}: conflicting tr(\"{key}\"): existing \"{existing}\" vs \"{zh_default}\""
            );
        } else {
            self.entries.insert(key.to_owned(), zh_default.to_owned());
        }
        Ok(())
    }
}

#[derive(Debug, Default, Clone)]
pub struct StaticCheckReport {
    pub tr_count: usize,
    pub legacy_unguarded_returns: usize,
    pub allows_batch: bool,
}

pub fn check_dsl_file(file: &DslFile, tr_reg: &mut TrRegistry) -> Result<StaticCheckReport> {
    let sid = file.header.id();
    match &file.header {
        ScriptHeader::OnUse { item_name, .. } => {
            ensure!(!item_name.trim().is_empty(), "{sid}: empty on_use item name");
        }
        ScriptHeader::OnTalk { npc_path, .. } => {
            ensure!(!npc_path.trim().is_empty(), "{sid}: empty on_talk npc path");
        }
        ScriptHeader::Script { .. } => {}
    }
    let mut procs = HashSet::new();
    let mut labels = HashSet::new();
    let mut calls = Vec::new();
    let mut gotos = Vec::new();
    let mut report = StaticCheckReport::default();

    let has_explicit_proc = file.body.iter().any(|s| {
        matches!(
            s.kind,
            DslStmtKind::Proc { .. } | DslStmtKind::ProcOpen { .. }
        )
    });
    if !has_explicit_proc && !file.attrs.no_implicit_proc {
        procs.insert(
            file.attrs
                .entry_procedure
                .clone()
                .unwrap_or_else(|| "Main".to_owned()),
        );
    }

    collect_defs_and_validate(
        &file.body,
        file,
        &mut procs,
        &mut labels,
        &mut calls,
        &mut gotos,
        tr_reg,
        &mut report,
        false,
        false,
    )?;

    if !file.attrs.allow_legacy_unbalanced {
        for (line, target) in calls {
            ensure!(
                procs.contains(&target),
                "{sid} line {line}: call to undefined procedure '{target}'"
            );
        }
        for (line, target) in gotos {
            ensure!(
                labels.contains(&target) || target == "ReturnMap",
                "{sid} line {line}: goto to undefined label '{target}'"
            );
        }
    }

    Ok(report)
}

#[allow(clippy::too_many_arguments)]
fn collect_defs_and_validate(
    stmts: &[DslStmt],
    file: &DslFile,
    procs: &mut HashSet<String>,
    labels: &mut HashSet<String>,
    calls: &mut Vec<(u32, String)>,
    gotos: &mut Vec<(u32, String)>,
    tr_reg: &mut TrRegistry,
    report: &mut StaticCheckReport,
    mut consumed_on_path: bool,
    mut had_effect_after_consume: bool,
) -> Result<()> {
    let sid = file.header.id();
    let safe_on_use = file.header.is_on_use() && !file.attrs.allow_legacy_consume;
    let legacy_on_use = file.header.is_on_use() && file.attrs.allow_legacy_consume;
    let mut kept_on_path = false;

    for stmt in stmts {
        match &stmt.kind {
            DslStmtKind::Proc { name, body, .. } => {
                ensure!(
                    procs.insert(name.clone()),
                    "{sid} line {}: duplicate procedure '{name}'",
                    stmt.line
                );
                collect_defs_and_validate(
                    body,
                    file,
                    procs,
                    labels,
                    calls,
                    gotos,
                    tr_reg,
                    report,
                    false,
                    false,
                )?;
            }
            DslStmtKind::ProcOpen { name } => {
                ensure!(
                    file.attrs.allow_legacy_unbalanced,
                    "{sid} line {}: unbalanced proc_open requires #[allow(legacy_unbalanced)]",
                    stmt.line
                );
                procs.insert(name.clone());
            }
            DslStmtKind::EndProc => {
                ensure!(
                    file.attrs.allow_legacy_unbalanced,
                    "{sid} line {}: stray end_proc requires #[allow(legacy_unbalanced)]",
                    stmt.line
                );
            }
            DslStmtKind::Label { name } => {
                ensure!(
                    labels.insert(name.clone()),
                    "{sid} line {}: duplicate label '{name}'",
                    stmt.line
                );
            }
            DslStmtKind::If {
                then_body,
                else_body,
                ..
            } => {
                collect_defs_and_validate(
                    then_body,
                    file,
                    procs,
                    labels,
                    calls,
                    gotos,
                    tr_reg,
                    report,
                    consumed_on_path,
                    had_effect_after_consume,
                )?;
                if let Some(eb) = else_body {
                    collect_defs_and_validate(
                        eb,
                        file,
                        procs,
                        labels,
                        calls,
                        gotos,
                        tr_reg,
                        report,
                        consumed_on_path,
                        had_effect_after_consume,
                    )?;
                }
            }
            DslStmtKind::IfOpen { .. } | DslStmtKind::EndIf => {
                ensure!(
                    file.attrs.allow_legacy_unbalanced,
                    "{sid} line {}: unbalanced if/end_if requires #[allow(legacy_unbalanced)]",
                    stmt.line
                );
            }
            DslStmtKind::Unsupported { .. } => {
                ensure!(
                    file.attrs.allow_legacy_truncated,
                    "{sid} line {}: unsupported op requires #[allow(legacy_truncated)]",
                    stmt.line
                );
            }
            DslStmtKind::Call { target, .. } => {
                calls.push((stmt.line, target.clone()));
                if consumed_on_path {
                    had_effect_after_consume = true;
                }
            }
            DslStmtKind::Goto { target, .. } => {
                gotos.push((stmt.line, target.clone()));
            }
            DslStmtKind::ConsumeSelf => {
                consumed_on_path = true;
                kept_on_path = false;
            }
            DslStmtKind::KeepItem => {
                consumed_on_path = false;
                kept_on_path = true;
            }
            DslStmtKind::Return => {
                if safe_on_use && consumed_on_path && !had_effect_after_consume {
                    bail!(
                        "{sid} line {}: early return immediately after consume_self() without side effect; move consume_self() after precondition checks or annotate #[allow(legacy_consume)]",
                        stmt.line
                    );
                }
                if legacy_on_use && !kept_on_path && !had_effect_after_consume {
                    report.legacy_unguarded_returns += 1;
                }
            }
            DslStmtKind::Say {
                text,
                explicit_args,
                ..
            } => {
                check_text(text, tr_reg, report, sid, stmt.line)?;
                if let Some(args) = explicit_args {
                    check_args(args, tr_reg, report, sid, stmt.line)?;
                }
            }
            DslStmtKind::Choose { options, .. } => {
                ensure!(
                    !options.is_empty(),
                    "{sid} line {}: choose block must have at least one option",
                    stmt.line
                );
                for opt in options {
                    check_text(&opt.label, tr_reg, report, sid, opt.line)?;
                    collect_defs_and_validate(
                        &opt.body,
                        file,
                        procs,
                        labels,
                        calls,
                        gotos,
                        tr_reg,
                        report,
                        consumed_on_path,
                        had_effect_after_consume,
                    )?;
                }
            }
            DslStmtKind::PromptChoice {
                choices,
                explicit_args,
                ..
            } => {
                for c in choices {
                    check_text(&c.label, tr_reg, report, sid, stmt.line)?;
                }
                if let Some(args) = explicit_args {
                    check_args(args, tr_reg, report, sid, stmt.line)?;
                }
            }
            DslStmtKind::ReadChoice { explicit_args, .. }
            | DslStmtKind::ScriptHandoff { explicit_args, .. } => {
                if let Some(args) = explicit_args {
                    check_args(args, tr_reg, report, sid, stmt.line)?;
                }
            }
            DslStmtKind::HostCall { host_name, args } => {
                check_args(args, tr_reg, report, sid, stmt.line)?;
                if safe_on_use && host_name == "UseItem" {
                    bail!(
                        "{sid} line {}: raw UseItem() is forbidden in safe on_use scripts; use consume_self() or keep_item()",
                        stmt.line
                    );
                }
                if host_name == "UseItem" {
                    if let Some(DslArg {
                        kind: DslArgKind::Int(0),
                        ..
                    }) = args.first()
                    {
                        kept_on_path = true;
                        consumed_on_path = false;
                    }
                } else if is_effectful_host(host_name) {
                    had_effect_after_consume = true;
                }
            }
            DslStmtKind::Let { .. } | DslStmtKind::Comment(_) => {}
        }
    }
    Ok(())
}

fn check_text(
    text: &DslText,
    tr_reg: &mut TrRegistry,
    report: &mut StaticCheckReport,
    sid: &str,
    line: u32,
) -> Result<()> {
    if let DslText::Tr { key, zh_default } = text {
        tr_reg.record(key, zh_default, &format!("{sid} line {line}"))?;
        report.tr_count += 1;
    }
    Ok(())
}

fn check_args(
    args: &[DslArg],
    tr_reg: &mut TrRegistry,
    report: &mut StaticCheckReport,
    sid: &str,
    line: u32,
) -> Result<()> {
    for arg in args {
        match &arg.kind {
            DslArgKind::Tr { key, zh_default } => {
                tr_reg.record(key, zh_default, &format!("{sid} line {line}"))?;
                report.tr_count += 1;
            }
            DslArgKind::TypedRef { kind, value } => {
                ensure!(
                    !value.trim().is_empty(),
                    "{sid} line {line}: empty {kind}() reference"
                );
            }
            _ => {}
        }
    }
    Ok(())
}

fn is_effectful_host(name: &str) -> bool {
    !matches!(
        name,
        "GetTaskLog"
            | "GetTaskVar"
            | "GetItem"
            | "GetItemNum"
            | "GetLevel"
            | "GetNpcNum"
            | "GetSex"
            | "GetProfession"
            | "GetClassLevel"
            | "GetClassType"
            | "GetTeamNum"
            | "GetMap"
            | "GetFlagTime"
            | "GetSpcTime"
            | "GetHonor"
            | "GetNumen"
            | "GetGold"
            | "CheckDate"
            | "CheckTime"
            | "SendMsgToSpc"
            | "AddEffect"
    )
}

/// Static derivation of whether an item script permits batch-use execution
/// (matches `server/crates/server/src/task_ir/batch_use.rs`).
pub fn allows_batch(script: &IrScript) -> bool {
    let mut grants = false;
    for ins in &script.instructions {
        if !ins.source_vm_reachable {
            continue;
        }
        match ins.op.as_str() {
            "proc" | "end_proc" | "if" | "end_if" | "return" | "call" | "goto" | "label"
            | "let" | "comment" => {}
            "host_call" => {
                let name = ins.host_name.as_str();
                let gives = BATCH_GRANTS.contains(&name);
                if !gives && !BATCH_HARMLESS.contains(&name) && name != "UseItem" {
                    return false;
                }
                grants |= gives;
            }
            _ => return false,
        }
    }
    grants
}
