//! Per-script & per-instruction FlatBuffers decoders for `scripts.fbs`.

use super::schema::xlqy_3::script_ir as fb;
use crate::task_ir::{
    IrArgument, IrChoice, IrInstruction, IrOperand, IrOperator, IrScript, IrSource,
};
use anyhow::{bail, ensure, Result};
use std::collections::HashMap;

pub(super) fn pool_str<'a>(
    pool: &flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<&'a str>>,
    idx: u32,
) -> Result<&'a str> {
    let i = idx as usize;
    ensure!(
        i < pool.len(),
        "script IR string pool index {idx} out of bounds (pool len {})",
        pool.len()
    );
    Ok(pool.get(i))
}

fn decode_op(op: fb::IrOpStorage) -> Result<&'static str> {
    Ok(match op {
        fb::IrOpStorage::Proc => "proc",
        fb::IrOpStorage::EndProc => "end_proc",
        fb::IrOpStorage::Label => "label",
        fb::IrOpStorage::Comment => "comment",
        fb::IrOpStorage::Let => "let",
        fb::IrOpStorage::If => "if",
        fb::IrOpStorage::EndIf => "end_if",
        fb::IrOpStorage::Call => "call",
        fb::IrOpStorage::Goto => "goto",
        fb::IrOpStorage::Return => "return",
        fb::IrOpStorage::Dialogue => "dialogue",
        fb::IrOpStorage::ChoicePrompt => "choice_prompt",
        fb::IrOpStorage::ReadChoice => "read_choice",
        fb::IrOpStorage::ScriptHandoff => "script_handoff",
        fb::IrOpStorage::HostCall => "host_call",
        fb::IrOpStorage::Unsupported => "unsupported",
        other => bail!("unknown compiled IR op {}", other.0),
    })
}

fn decode_operand_kind(kind: fb::OperandKindStorage) -> Result<&'static str> {
    Ok(match kind {
        fb::OperandKindStorage::Empty => "",
        fb::OperandKindStorage::Variable => "variable",
        fb::OperandKindStorage::Integer => "integer",
        fb::OperandKindStorage::Identifier => "identifier",
        fb::OperandKindStorage::Path => "path",
        fb::OperandKindStorage::Invalid => "invalid",
        fb::OperandKindStorage::Raw => "raw",
        fb::OperandKindStorage::String => "string",
        other => bail!("unknown compiled operand kind {}", other.0),
    })
}

fn decode_compare_op(op: fb::CompareOpStorage) -> Result<&'static str> {
    Ok(match op {
        fb::CompareOpStorage::None => "",
        fb::CompareOpStorage::Eq => "==",
        fb::CompareOpStorage::Ne => "!=",
        fb::CompareOpStorage::Ge => ">=",
        fb::CompareOpStorage::Le => "<=",
        fb::CompareOpStorage::Gt => ">",
        fb::CompareOpStorage::Lt => "<",
        other => bail!("unknown compiled compare op {}", other.0),
    })
}

fn decode_operand<'a>(
    pool: &flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<&'a str>>,
    operand: Option<fb::OperandStorage<'a>>,
) -> Result<IrOperand> {
    let Some(op) = operand else {
        return Ok(IrOperand::default());
    };
    let kind = decode_operand_kind(op.kind())?;
    let name = pool_str(pool, op.name_idx())?;
    let value = op.int_value();
    let raw = if op.raw_idx() != 0 {
        pool_str(pool, op.raw_idx())?.to_owned()
    } else {
        match op.kind() {
            fb::OperandKindStorage::Integer => value.to_string(),
            fb::OperandKindStorage::Variable if !name.is_empty() => format!("${name}"),
            fb::OperandKindStorage::Identifier | fb::OperandKindStorage::Path
                if !name.is_empty() =>
            {
                name.to_owned()
            }
            _ => String::new(),
        }
    };
    Ok(IrOperand {
        kind: kind.to_owned(),
        name: name.to_owned(),
        value,
        raw,
    })
}

fn decode_arg<'a>(
    pool: &flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<&'a str>>,
    arg: fb::ArgStorage<'a>,
) -> Result<IrArgument> {
    let explicit_raw = if arg.raw_idx() != 0 {
        Some(pool_str(pool, arg.raw_idx())?.to_owned())
    } else {
        None
    };
    Ok(match arg.kind() {
        fb::ArgKindStorage::Empty => IrArgument {
            kind: "empty".to_owned(),
            raw: explicit_raw.unwrap_or_default(),
            ..IrArgument::default()
        },
        fb::ArgKindStorage::Integer => {
            let v = arg.int_value();
            IrArgument {
                kind: "integer".to_owned(),
                raw: explicit_raw.unwrap_or_else(|| v.to_string()),
                name: String::new(),
                value: v.into(),
            }
        }
        fb::ArgKindStorage::String => {
            let s = pool_str(pool, arg.str_idx())?;
            IrArgument {
                kind: "string".to_owned(),
                raw: explicit_raw.unwrap_or_else(|| format!("\"{s}\"")),
                name: String::new(),
                value: s.into(),
            }
        }
        fb::ArgKindStorage::MalformedString => {
            let s = pool_str(pool, arg.str_idx())?;
            IrArgument {
                kind: "malformed-string".to_owned(),
                raw: explicit_raw.unwrap_or_default(),
                name: String::new(),
                value: s.into(),
            }
        }
        fb::ArgKindStorage::Variable => {
            let name = pool_str(pool, arg.name_idx())?;
            IrArgument {
                kind: "variable".to_owned(),
                raw: explicit_raw.unwrap_or_else(|| format!("${name}")),
                name: name.to_owned(),
                ..IrArgument::default()
            }
        }
        fb::ArgKindStorage::Raw => IrArgument {
            kind: "raw".to_owned(),
            raw: explicit_raw.unwrap_or_default(),
            ..IrArgument::default()
        },
        fb::ArgKindStorage::Bool => {
            let b = arg.bool_value();
            IrArgument {
                kind: "bool".to_owned(),
                raw: explicit_raw.unwrap_or_else(|| b.to_string()),
                name: String::new(),
                value: b.into(),
            }
        }
        other => bail!("unknown compiled argument kind {}", other.0),
    })
}

pub(super) fn decode_source<'a>(
    pool: &flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<&'a str>>,
    source: Option<fb::ScriptSourceStorage<'a>>,
) -> Result<IrSource> {
    let Some(src) = source else {
        return Ok(IrSource::default());
    };
    Ok(IrSource {
        path: pool_str(pool, src.path_idx())?.to_owned(),
        sha256: pool_str(pool, src.sha256_idx())?.to_owned(),
        bytes: src.bytes() as usize,
        encoding: pool_str(pool, src.encoding_idx())?.to_owned(),
        decode_replacement: src.decode_replacement(),
    })
}

fn render_host_call_raw(host_name: &str, arguments: &[IrArgument]) -> String {
    let mut rendered = String::with_capacity(host_name.len() + 2);
    rendered.push_str(host_name);
    rendered.push('(');
    for (idx, arg) in arguments.iter().enumerate() {
        if idx > 0 {
            rendered.push(',');
        }
        rendered.push_str(&arg.raw);
    }
    rendered.push(')');
    rendered
}

pub(super) fn decode_script<'a>(
    pool: &flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<&'a str>>,
    script: fb::ScriptStorage<'a>,
) -> Result<IrScript> {
    let runtime = match script.runtime() {
        fb::ScriptRuntimeStorage::Client => "client",
        fb::ScriptRuntimeStorage::Server => "server",
        other => bail!("unknown compiled script runtime {}", other.0),
    };
    let parse_status = match script.parse_status() {
        fb::ParseStatusStorage::Parseable => "source-vm-parseable".to_owned(),
        fb::ParseStatusStorage::Truncated => "source-vm-truncated".to_owned(),
        fb::ParseStatusStorage::Other => pool_str(pool, script.parse_status_raw_idx())?.to_owned(),
        other => bail!("unknown compiled parse status {}", other.0),
    };

    let fb_ins = script.instructions().unwrap_or_default();
    let mut instructions = Vec::with_capacity(fb_ins.len());
    let mut operation_counts: HashMap<String, usize> = HashMap::new();
    for ins in fb_ins.iter() {
        let op = decode_op(ins.op())?;
        *operation_counts.entry(op.to_owned()).or_insert(0) += 1;
        let jump_target = ins
            .jump_target_plus_one()
            .checked_sub(1)
            .map(|target| target as usize);
        if let Some(target) = jump_target {
            ensure!(
                target < fb_ins.len(),
                "precomputed jump target {target} exceeds instruction count {}",
                fb_ins.len()
            );
        }
        let arguments = if let Some(args) = ins.arguments() {
            let mut decoded = Vec::with_capacity(args.len());
            for a in args.iter() {
                decoded.push(decode_arg(pool, a)?);
            }
            decoded
        } else {
            Vec::new()
        };
        let choices = if let Some(ch) = ins.choices() {
            let mut decoded = Vec::with_capacity(ch.len());
            for c in ch.iter() {
                decoded.push(IrChoice {
                    id: pool_str(pool, c.id_idx())?.to_owned(),
                    source_ordinal: c.source_ordinal(),
                    label: pool_str(pool, c.label_idx())?.to_owned(),
                });
            }
            decoded
        } else {
            Vec::new()
        };
        let host_name = pool_str(pool, ins.host_name_idx())?.to_owned();
        let raw = if ins.raw_idx() != 0 {
            pool_str(pool, ins.raw_idx())?.to_owned()
        } else if op == "host_call" && !host_name.is_empty() {
            render_host_call_raw(&host_name, &arguments)
        } else {
            String::new()
        };
        instructions.push(IrInstruction {
            op: op.to_owned(),
            source_line: ins.source_line(),
            raw,
            source_vm_reachable: true,
            id: pool_str(pool, ins.id_idx())?.to_owned(),
            name: String::new(),
            target: decode_operand(pool, ins.target())?,
            value: decode_operand(pool, ins.value())?,
            left: decode_operand(pool, ins.left())?,
            right: decode_operand(pool, ins.right())?,
            operator: IrOperator {
                normalized: decode_compare_op(ins.operator())?.to_owned(),
            },
            host_name,
            arguments,
            portrait: pool_str(pool, ins.portrait_idx())?.to_owned(),
            speaker: pool_str(pool, ins.speaker_idx())?.to_owned(),
            text: pool_str(pool, ins.text_idx())?.to_owned(),
            choices,
            target_runtime: pool_str(pool, ins.target_runtime_idx())?.to_owned(),
            normalized_target: pool_str(pool, ins.normalized_target_idx())?.to_owned(),
            resolution: pool_str(pool, ins.resolution_idx())?.to_owned(),
            resolved_sources: Vec::new(),
            token: pool_str(pool, ins.token_idx())?.to_owned(),
            reason: pool_str(pool, ins.reason_idx())?.to_owned(),
            jump_target,
        });
    }

    let mut procedure_indices = HashMap::new();
    if let Some(procs) = script.procedures() {
        for p in procs.iter() {
            let idx = p.index() as usize;
            ensure!(idx <= instructions.len(), "procedure index out of bounds");
            let name = pool_str(pool, p.name_idx())?.to_owned();
            if let Some(ins) = instructions.get_mut(idx) {
                if ins.op == "proc" {
                    ins.name = name.clone();
                }
            }
            procedure_indices.insert(name, idx);
        }
    }
    let mut label_indices = HashMap::new();
    if let Some(labels) = script.labels() {
        for l in labels.iter() {
            let idx = l.index() as usize;
            ensure!(idx <= instructions.len(), "label index out of bounds");
            let name = pool_str(pool, l.name_idx())?.to_owned();
            if let Some(ins) = instructions.get_mut(idx) {
                if ins.op == "label" {
                    ins.name = name.clone();
                }
            }
            label_indices.insert(name, idx);
        }
    }

    Ok(IrScript {
        id: pool_str(pool, script.id_idx())?.to_owned(),
        runtime: runtime.to_owned(),
        virtual_path: pool_str(pool, script.virtual_path_idx())?.to_owned(),
        source: decode_source(pool, script.source())?,
        entry_procedure: pool_str(pool, script.entry_procedure_idx())?.to_owned(),
        source_vm_parse_status: parse_status,
        source_vm_first_invalid_line: script
            .has_first_invalid_line()
            .then_some(script.first_invalid_line()),
        operation_counts,
        procedure_indices,
        label_indices,
        instructions,
        solo_team_gate_blocked: script.solo_team_gate_blocked(),
    })
}
