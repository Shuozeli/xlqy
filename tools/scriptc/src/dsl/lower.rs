//! Lowers a validated `.xlqy` AST into `IrScript` instructions.

use crate::compile::canonical_script_id;
use crate::dsl::ast::*;
use crate::input::{IrArgument, IrChoice, IrInstruction, IrOperand, IrOperator, IrScript, IrSource};
use anyhow::{bail, Result};
use std::collections::HashMap;

fn invert_compare_op(op: &str) -> Result<&'static str> {
    Ok(match op {
        "==" => "!=",
        "!=" => "==",
        "<" => ">=",
        ">=" => "<",
        "<=" => ">",
        ">" => "<=",
        other => bail!("cannot invert comparison operator '{other}'"),
    })
}

fn lower_cond_operand(op: &DslCondOperand) -> IrOperand {
    match op {
        DslCondOperand::Var { name, raw } => IrOperand {
            kind: "variable".into(),
            name: name.clone(),
            value: 0,
            raw: raw.clone().unwrap_or_else(|| format!("${name}")),
        },
        DslCondOperand::Int { value, raw } => IrOperand {
            kind: "integer".into(),
            name: String::new(),
            value: *value,
            raw: raw.clone().unwrap_or_else(|| value.to_string()),
        },
        DslCondOperand::Invalid { name, raw } => IrOperand {
            kind: "invalid".into(),
            name: name.clone(),
            value: 0,
            raw: raw.clone(),
        },
    }
}

fn lower_arg(arg: &DslArg) -> IrArgument {
    match &arg.kind {
        DslArgKind::Int(n) => IrArgument {
            kind: "integer".into(),
            raw: arg.raw_override.clone().unwrap_or_else(|| n.to_string()),
            name: String::new(),
            value: serde_json::Value::from(*n),
        },
        DslArgKind::Bool(b) => IrArgument {
            kind: "bool".into(),
            raw: arg.raw_override.clone().unwrap_or_else(|| b.to_string()),
            name: String::new(),
            value: serde_json::Value::from(*b),
        },
        DslArgKind::String(s) => IrArgument {
            kind: "string".into(),
            raw: arg.raw_override.clone().unwrap_or_else(|| format!("\"{s}\"")),
            name: String::new(),
            value: serde_json::Value::from(s.as_str()),
        },
        DslArgKind::Tr { zh_default, .. } => IrArgument {
            kind: "string".into(),
            raw: arg
                .raw_override
                .clone()
                .unwrap_or_else(|| format!("\"{zh_default}\"")),
            name: String::new(),
            value: serde_json::Value::from(zh_default.as_str()),
        },
        DslArgKind::TypedRef { value, .. } => IrArgument {
            kind: "string".into(),
            raw: arg
                .raw_override
                .clone()
                .unwrap_or_else(|| format!("\"{value}\"")),
            name: String::new(),
            value: serde_json::Value::from(value.as_str()),
        },
        DslArgKind::Var(name) => IrArgument {
            kind: "variable".into(),
            raw: arg
                .raw_override
                .clone()
                .unwrap_or_else(|| format!("${name}")),
            name: name.clone(),
            value: serde_json::Value::Null,
        },
        DslArgKind::Empty => IrArgument {
            kind: "empty".into(),
            raw: arg.raw_override.clone().unwrap_or_default(),
            name: String::new(),
            value: serde_json::Value::Null,
        },
        DslArgKind::MalformedString(s) => IrArgument {
            kind: "malformed-string".into(),
            raw: arg.raw_override.clone().unwrap_or_default(),
            name: String::new(),
            value: serde_json::Value::from(s.as_str()),
        },
        DslArgKind::Raw(s) => IrArgument {
            kind: "raw".into(),
            raw: arg.raw_override.clone().unwrap_or_else(|| s.clone()),
            name: String::new(),
            value: serde_json::Value::Null,
        },
    }
}

fn make_use_item(line: u32, flag: i64) -> IrInstruction {
    IrInstruction {
        op: "host_call".into(),
        source_line: line,
        raw: format!("UseItem({flag})"),
        source_vm_reachable: true,
        host_name: "UseItem".into(),
        arguments: vec![IrArgument {
            kind: "integer".into(),
            raw: flag.to_string(),
            name: String::new(),
            value: serde_json::Value::from(flag),
        }],
        ..IrInstruction::default()
    }
}

struct LowerCtx {
    safe_on_use: bool,
    instructions: Vec<IrInstruction>,
    procedure_indices: HashMap<String, usize>,
    label_indices: HashMap<String, usize>,
}

impl LowerCtx {
    fn emit_stmts(&mut self, stmts: &[DslStmt], mut consumed: bool) -> Result<bool> {
        for stmt in stmts {
            let line = stmt.line;
            let raw = stmt.raw.clone().unwrap_or_default();
            match &stmt.kind {
                DslStmtKind::Proc {
                    name,
                    body,
                    end_line,
                    end_raw,
                } => {
                    let idx = self.instructions.len();
                    self.procedure_indices.insert(name.clone(), idx);
                    self.instructions.push(IrInstruction {
                        op: "proc".into(),
                        source_line: line,
                        raw,
                        source_vm_reachable: true,
                        name: name.clone(),
                        ..IrInstruction::default()
                    });
                    let end_consumed = self.emit_stmts(body, false)?;
                    if self.safe_on_use && !end_consumed {
                        self.instructions.push(make_use_item(*end_line, 0));
                    }
                    self.instructions.push(IrInstruction {
                        op: "end_proc".into(),
                        source_line: *end_line,
                        raw: end_raw.clone().unwrap_or_default(),
                        source_vm_reachable: true,
                        ..IrInstruction::default()
                    });
                }
                DslStmtKind::ProcOpen { name } => {
                    let idx = self.instructions.len();
                    self.procedure_indices.insert(name.clone(), idx);
                    self.instructions.push(IrInstruction {
                        op: "proc".into(),
                        source_line: line,
                        raw,
                        source_vm_reachable: true,
                        name: name.clone(),
                        ..IrInstruction::default()
                    });
                }
                DslStmtKind::EndProc => {
                    self.instructions.push(IrInstruction {
                        op: "end_proc".into(),
                        source_line: line,
                        raw,
                        source_vm_reachable: true,
                        ..IrInstruction::default()
                    });
                }
                DslStmtKind::Label { name } => {
                    let idx = self.instructions.len();
                    self.label_indices.insert(name.clone(), idx);
                    self.instructions.push(IrInstruction {
                        op: "label".into(),
                        source_line: line,
                        raw,
                        source_vm_reachable: true,
                        name: name.clone(),
                        ..IrInstruction::default()
                    });
                }
                DslStmtKind::Let {
                    var,
                    value,
                    target_raw,
                    value_raw,
                } => {
                    self.instructions.push(IrInstruction {
                        op: "let".into(),
                        source_line: line,
                        raw,
                        source_vm_reachable: true,
                        target: IrOperand {
                            kind: "variable".into(),
                            name: var.clone(),
                            value: 0,
                            raw: target_raw.clone().unwrap_or_else(|| format!("${var}")),
                        },
                        value: IrOperand {
                            kind: "integer".into(),
                            name: String::new(),
                            value: *value,
                            raw: value_raw.clone().unwrap_or_else(|| value.to_string()),
                        },
                        ..IrInstruction::default()
                    });
                }
                DslStmtKind::If {
                    left,
                    op,
                    right,
                    then_body,
                    else_body,
                    end_line,
                    end_raw,
                } => {
                    self.instructions.push(IrInstruction {
                        op: "if".into(),
                        source_line: line,
                        raw,
                        source_vm_reachable: true,
                        left: lower_cond_operand(left),
                        right: lower_cond_operand(right),
                        operator: IrOperator {
                            normalized: op.clone(),
                        },
                        ..IrInstruction::default()
                    });
                    let _ = self.emit_stmts(then_body, consumed)?;
                    self.instructions.push(IrInstruction {
                        op: "end_if".into(),
                        source_line: *end_line,
                        raw: end_raw.clone().unwrap_or_default(),
                        source_vm_reachable: true,
                        ..IrInstruction::default()
                    });
                    if let Some(eb) = else_body {
                        let inv = invert_compare_op(op)?;
                        self.instructions.push(IrInstruction {
                            op: "if".into(),
                            source_line: *end_line,
                            raw: String::new(),
                            source_vm_reachable: true,
                            left: lower_cond_operand(left),
                            right: lower_cond_operand(right),
                            operator: IrOperator {
                                normalized: inv.to_owned(),
                            },
                            ..IrInstruction::default()
                        });
                        let _ = self.emit_stmts(eb, consumed)?;
                        self.instructions.push(IrInstruction {
                            op: "end_if".into(),
                            source_line: *end_line,
                            raw: String::new(),
                            source_vm_reachable: true,
                            ..IrInstruction::default()
                        });
                    }
                }
                DslStmtKind::IfOpen { left, op, right } => {
                    self.instructions.push(IrInstruction {
                        op: "if".into(),
                        source_line: line,
                        raw,
                        source_vm_reachable: true,
                        left: lower_cond_operand(left),
                        right: lower_cond_operand(right),
                        operator: IrOperator {
                            normalized: op.clone(),
                        },
                        ..IrInstruction::default()
                    });
                }
                DslStmtKind::EndIf => {
                    self.instructions.push(IrInstruction {
                        op: "end_if".into(),
                        source_line: line,
                        raw,
                        source_vm_reachable: true,
                        ..IrInstruction::default()
                    });
                }
                DslStmtKind::Call { target, target_raw } => {
                    self.instructions.push(IrInstruction {
                        op: "call".into(),
                        source_line: line,
                        raw,
                        source_vm_reachable: true,
                        target: IrOperand {
                            kind: "identifier".into(),
                            name: target.clone(),
                            value: 0,
                            raw: target_raw.clone().unwrap_or_else(|| target.clone()),
                        },
                        ..IrInstruction::default()
                    });
                }
                DslStmtKind::Goto { target, target_raw } => {
                    self.instructions.push(IrInstruction {
                        op: "goto".into(),
                        source_line: line,
                        raw,
                        source_vm_reachable: true,
                        target: IrOperand {
                            kind: "identifier".into(),
                            name: target.clone(),
                            value: 0,
                            raw: target_raw.clone().unwrap_or_else(|| target.clone()),
                        },
                        ..IrInstruction::default()
                    });
                }
                DslStmtKind::Return => {
                    if self.safe_on_use && !consumed {
                        self.instructions.push(make_use_item(line, 0));
                    }
                    self.instructions.push(IrInstruction {
                        op: "return".into(),
                        source_line: line,
                        raw,
                        source_vm_reachable: true,
                        ..IrInstruction::default()
                    });
                }
                DslStmtKind::ConsumeSelf => {
                    consumed = true;
                    self.instructions.push(make_use_item(line, 1));
                }
                DslStmtKind::KeepItem => {
                    consumed = false;
                    self.instructions.push(make_use_item(line, 0));
                }
                DslStmtKind::Say {
                    id,
                    portrait,
                    speaker,
                    text,
                    explicit_args,
                } => {
                    let zh = text.zh_value();
                    let arguments = if let Some(args) = explicit_args {
                        args.iter().map(lower_arg).collect()
                    } else {
                        vec![
                            str_arg(portrait),
                            str_arg(speaker),
                            str_arg(zh),
                        ]
                    };
                    self.instructions.push(IrInstruction {
                        op: "dialogue".into(),
                        source_line: line,
                        raw,
                        source_vm_reachable: true,
                        id: id.clone(),
                        host_name: "Talk".into(),
                        arguments,
                        portrait: portrait.clone(),
                        speaker: speaker.clone(),
                        text: zh.to_owned(),
                        ..IrInstruction::default()
                    });
                }
                DslStmtKind::Choose {
                    id,
                    portrait,
                    speaker,
                    into_var,
                    options,
                } => {
                    let mut choices = Vec::with_capacity(options.len());
                    let mut sel_args = vec![str_arg(portrait), str_arg(speaker)];
                    for (idx, opt) in options.iter().enumerate() {
                        let ordinal = (idx + 1) as i64;
                        let lbl = opt.label.zh_value();
                        sel_args.push(str_arg(lbl));
                        choices.push(IrChoice {
                            id: format!("opt-{line}-{ordinal}"),
                            source_ordinal: ordinal,
                            label: lbl.to_owned(),
                        });
                    }
                    self.instructions.push(IrInstruction {
                        op: "choice_prompt".into(),
                        source_line: line,
                        raw: String::new(),
                        source_vm_reachable: true,
                        id: if id.is_empty() {
                            format!("choose-{line}")
                        } else {
                            id.clone()
                        },
                        host_name: "Select".into(),
                        arguments: sel_args,
                        portrait: portrait.clone(),
                        speaker: speaker.clone(),
                        choices,
                        ..IrInstruction::default()
                    });
                    self.instructions.push(IrInstruction {
                        op: "read_choice".into(),
                        source_line: line,
                        raw: String::new(),
                        source_vm_reachable: true,
                        host_name: "GetSelection".into(),
                        arguments: vec![var_arg(into_var)],
                        target: IrOperand {
                            kind: "variable".into(),
                            name: into_var.clone(),
                            value: 0,
                            raw: format!("${into_var}"),
                        },
                        ..IrInstruction::default()
                    });
                    for (idx, opt) in options.iter().enumerate() {
                        let ordinal = (idx + 1) as i64;
                        self.instructions.push(IrInstruction {
                            op: "if".into(),
                            source_line: opt.line,
                            raw: String::new(),
                            source_vm_reachable: true,
                            left: IrOperand {
                                kind: "variable".into(),
                                name: into_var.clone(),
                                value: 0,
                                raw: format!("${into_var}"),
                            },
                            operator: IrOperator {
                                normalized: "==".into(),
                            },
                            right: IrOperand {
                                kind: "integer".into(),
                                name: String::new(),
                                value: ordinal,
                                raw: ordinal.to_string(),
                            },
                            ..IrInstruction::default()
                        });
                        let _ = self.emit_stmts(&opt.body, consumed)?;
                        self.instructions.push(IrInstruction {
                            op: "end_if".into(),
                            source_line: opt.line,
                            raw: String::new(),
                            source_vm_reachable: true,
                            ..IrInstruction::default()
                        });
                    }
                }
                DslStmtKind::PromptChoice {
                    id,
                    portrait,
                    speaker,
                    choices,
                    explicit_args,
                } => {
                    let ir_choices: Vec<IrChoice> = choices
                        .iter()
                        .map(|c| IrChoice {
                            id: c.id.clone(),
                            source_ordinal: c.ordinal,
                            label: c.label.zh_value().to_owned(),
                        })
                        .collect();
                    let arguments = if let Some(args) = explicit_args {
                        args.iter().map(lower_arg).collect()
                    } else {
                        let mut a = vec![str_arg(portrait), str_arg(speaker)];
                        for c in &ir_choices {
                            a.push(str_arg(&c.label));
                        }
                        a
                    };
                    self.instructions.push(IrInstruction {
                        op: "choice_prompt".into(),
                        source_line: line,
                        raw,
                        source_vm_reachable: true,
                        id: id.clone(),
                        host_name: "Select".into(),
                        arguments,
                        portrait: portrait.clone(),
                        speaker: speaker.clone(),
                        choices: ir_choices,
                        ..IrInstruction::default()
                    });
                }
                DslStmtKind::ReadChoice { var, explicit_args } => {
                    let arguments = if let Some(args) = explicit_args {
                        args.iter().map(lower_arg).collect()
                    } else {
                        vec![var_arg(var)]
                    };
                    self.instructions.push(IrInstruction {
                        op: "read_choice".into(),
                        source_line: line,
                        raw,
                        source_vm_reachable: true,
                        host_name: "GetSelection".into(),
                        arguments,
                        target: IrOperand {
                            kind: "variable".into(),
                            name: var.clone(),
                            value: 0,
                            raw: format!("${var}"),
                        },
                        ..IrInstruction::default()
                    });
                }
                DslStmtKind::ScriptHandoff {
                    host_name,
                    target_runtime,
                    path,
                    normalized_target,
                    resolution,
                    explicit_args,
                } => {
                    let arguments = if let Some(args) = explicit_args {
                        args.iter().map(lower_arg).collect()
                    } else {
                        vec![str_arg(path)]
                    };
                    let norm = normalized_target
                        .clone()
                        .unwrap_or_else(|| canonical_script_id(path));
                    let res = resolution
                        .clone()
                        .unwrap_or_else(|| "resolved".to_owned());
                    self.instructions.push(IrInstruction {
                        op: "script_handoff".into(),
                        source_line: line,
                        raw,
                        source_vm_reachable: true,
                        host_name: host_name.clone(),
                        arguments,
                        target_runtime: target_runtime.clone(),
                        target: IrOperand {
                            kind: "path".into(),
                            name: path.clone(),
                            value: 0,
                            raw: path.clone(),
                        },
                        normalized_target: norm,
                        resolution: res,
                        ..IrInstruction::default()
                    });
                }
                DslStmtKind::HostCall { host_name, args } => {
                    self.instructions.push(IrInstruction {
                        op: "host_call".into(),
                        source_line: line,
                        raw,
                        source_vm_reachable: true,
                        host_name: host_name.clone(),
                        arguments: args.iter().map(lower_arg).collect(),
                        ..IrInstruction::default()
                    });
                }
                DslStmtKind::Comment(text) => {
                    self.instructions.push(IrInstruction {
                        op: "comment".into(),
                        source_line: line,
                        raw: text.clone(),
                        source_vm_reachable: true,
                        ..IrInstruction::default()
                    });
                }
                DslStmtKind::Unsupported { token, reason } => {
                    self.instructions.push(IrInstruction {
                        op: "unsupported".into(),
                        source_line: line,
                        raw,
                        source_vm_reachable: true,
                        token: token.clone(),
                        reason: reason.clone(),
                        ..IrInstruction::default()
                    });
                }
            }
        }
        Ok(consumed)
    }
}

fn str_arg(s: &str) -> IrArgument {
    IrArgument {
        kind: "string".into(),
        raw: format!("\"{s}\""),
        name: String::new(),
        value: serde_json::Value::from(s),
    }
}

fn var_arg(name: &str) -> IrArgument {
    IrArgument {
        kind: "variable".into(),
        raw: format!("${name}"),
        name: name.to_owned(),
        value: serde_json::Value::Null,
    }
}

pub fn lower_dsl_file(file: &DslFile) -> Result<IrScript> {
    let entry_procedure = file
        .attrs
        .entry_procedure
        .clone()
        .unwrap_or_else(|| "Main".to_owned());
    let has_explicit_proc = file.body.iter().any(|s| {
        matches!(
            s.kind,
            DslStmtKind::Proc { .. } | DslStmtKind::ProcOpen { .. }
        )
    });
    let safe_on_use = file.header.is_on_use() && !file.attrs.allow_legacy_consume;
    let mut ctx = LowerCtx {
        safe_on_use,
        instructions: Vec::new(),
        procedure_indices: HashMap::new(),
        label_indices: HashMap::new(),
    };
    if has_explicit_proc || file.attrs.no_implicit_proc {
        let _ = ctx.emit_stmts(&file.body, false)?;
    } else {
        let first_line = file.body.first().map_or(1, |s| s.line);
        let last_line = file.body.last().map_or(first_line, |s| s.line);
        ctx.procedure_indices.insert(entry_procedure.clone(), 0);
        ctx.instructions.push(IrInstruction {
            op: "proc".into(),
            source_line: first_line,
            raw: format!("Proc{entry_procedure}"),
            source_vm_reachable: true,
            name: entry_procedure.clone(),
            ..IrInstruction::default()
        });
        let end_consumed = ctx.emit_stmts(&file.body, false)?;
        if safe_on_use && !end_consumed {
            ctx.instructions.push(make_use_item(last_line, 0));
        }
        ctx.instructions.push(IrInstruction {
            op: "end_proc".into(),
            source_line: last_line,
            raw: "EndProc".into(),
            source_vm_reachable: true,
            ..IrInstruction::default()
        });
    }

    let mut operation_counts: HashMap<String, usize> = HashMap::new();
    for ins in &ctx.instructions {
        *operation_counts.entry(ins.op.clone()).or_insert(0) += 1;
    }

    Ok(IrScript {
        id: file.header.id().to_owned(),
        runtime: file.header.runtime().to_owned(),
        virtual_path: file.header.virtual_path().to_owned(),
        source: file.attrs.source.clone().unwrap_or_else(|| IrSource {
            path: file.header.virtual_path().to_owned(),
            encoding: "utf-8".into(),
            ..IrSource::default()
        }),
        entry_procedure,
        source_vm_parse_status: file
            .attrs
            .parse_status
            .clone()
            .unwrap_or_else(|| "source-vm-parseable".to_owned()),
        source_vm_first_invalid_line: file.attrs.first_invalid_line,
        operation_counts,
        procedure_indices: ctx.procedure_indices,
        label_indices: ctx.label_indices,
        instructions: ctx.instructions,
    })
}
