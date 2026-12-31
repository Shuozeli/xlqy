//! Compiler for `monsters/source_death_scripts.json`.

use crate::common::{str_vec, InputLoader, StringPool};
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct DeathRootJson {
    schema_version: u32,
    summary: DeathSummaryJson,
    supported_host_commands: Vec<String>,
    scripts: Vec<DeathScriptJson>,
}

#[derive(Debug, Deserialize)]
struct DeathSummaryJson {
    unique_reference_count: u32,
    resolved_script_count: u32,
    missing_script_count: u32,
    parse_error_count: u32,
    host_command_count: u32,
}

#[derive(Debug, Deserialize)]
struct DeathScriptJson {
    requested_path: String,
    #[serde(default)]
    requested_aliases: Vec<String>,
    resolved: bool,
    parse_errors: Vec<serde_json::Value>,
    instructions: Vec<DeathInstructionJson>,
}

#[derive(Debug, Deserialize)]
struct DeathInstructionJson {
    source_line: u32,
    #[serde(flatten)]
    kind: DeathInstructionKindJson,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum DeathInstructionKindJson {
    Proc {
        name: String,
    },
    EndProc,
    Call {
        name: String,
    },
    Let {
        variable: String,
        value: i32,
    },
    If {
        left: DeathAtomJson,
        operator: String,
        right: DeathAtomJson,
    },
    EndIf,
    Goto {
        name: String,
    },
    Label {
        name: String,
    },
    Return,
    Comment,
    Function {
        name: String,
        args: Vec<DeathAtomJson>,
    },
}

#[derive(Debug, Deserialize)]
struct DeathAtomJson {
    kind: String,
    value: serde_json::Value,
}

fn encode_atom(atom: &DeathAtomJson, pool: &mut StringPool) -> Result<fb::DeathAtomRecord> {
    match atom.kind.as_str() {
        "int" => {
            let v = atom
                .value
                .as_i64()
                .with_context(|| format!("expected int value in death atom: {:?}", atom.value))?;
            Ok(fb::DeathAtomRecord::new(fb::DeathValueKind::Int, v, 0))
        }
        "var" => {
            let s = atom
                .value
                .as_str()
                .with_context(|| format!("expected var string in death atom: {:?}", atom.value))?;
            Ok(fb::DeathAtomRecord::new(
                fb::DeathValueKind::Var,
                0,
                pool.intern(s),
            ))
        }
        "string" => {
            let s = atom
                .value
                .as_str()
                .with_context(|| format!("expected string value in death atom: {:?}", atom.value))?;
            Ok(fb::DeathAtomRecord::new(
                fb::DeathValueKind::StringVal,
                0,
                pool.intern(s),
            ))
        }
        other => bail!("unknown death script atom kind '{other}'"),
    }
}

pub fn compile_death_scripts<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    pool: &mut StringPool,
) -> Result<flatbuffers::WIPOffset<fb::DeathScriptCatalogueTable<'a>>> {
    let root: DeathRootJson = loader.read_json("monsters/source_death_scripts.json")?;
    ensure!(root.schema_version == 1, "unsupported death scripts schema");
    ensure!(
        root.summary.parse_error_count == 0,
        "death scripts contain parse errors"
    );

    let mut script_offs = Vec::with_capacity(root.scripts.len());
    for s in &root.scripts {
        ensure!(s.parse_errors.is_empty(), "death script retains parse errors");
        let requested_path_idx = pool.intern(&s.requested_path);
        let alias_idxs: Vec<u32> = s
            .requested_aliases
            .iter()
            .map(|a| pool.intern(a))
            .collect();
        let requested_alias_indices = Some(b.create_vector(&alias_idxs));

        let mut ins_offs = Vec::with_capacity(s.instructions.len());
        for ins in &s.instructions {
            let (op, name_idx, let_value, operator_idx, left, right, args_vec) = match &ins.kind {
                DeathInstructionKindJson::Proc { name } => {
                    (fb::DeathOpKind::Proc, pool.intern(name), 0, 0, None, None, Vec::new())
                }
                DeathInstructionKindJson::EndProc => {
                    (fb::DeathOpKind::EndProc, 0, 0, 0, None, None, Vec::new())
                }
                DeathInstructionKindJson::Call { name } => {
                    (fb::DeathOpKind::Call, pool.intern(name), 0, 0, None, None, Vec::new())
                }
                DeathInstructionKindJson::Let { variable, value } => (
                    fb::DeathOpKind::Let,
                    pool.intern(variable),
                    *value,
                    0,
                    None,
                    None,
                    Vec::new(),
                ),
                DeathInstructionKindJson::If {
                    left,
                    operator,
                    right,
                } => (
                    fb::DeathOpKind::If,
                    0,
                    0,
                    pool.intern(operator),
                    Some(encode_atom(left, pool)?),
                    Some(encode_atom(right, pool)?),
                    Vec::new(),
                ),
                DeathInstructionKindJson::EndIf => {
                    (fb::DeathOpKind::EndIf, 0, 0, 0, None, None, Vec::new())
                }
                DeathInstructionKindJson::Goto { name } => {
                    (fb::DeathOpKind::Goto, pool.intern(name), 0, 0, None, None, Vec::new())
                }
                DeathInstructionKindJson::Label { name } => {
                    (fb::DeathOpKind::Label, pool.intern(name), 0, 0, None, None, Vec::new())
                }
                DeathInstructionKindJson::Return => {
                    (fb::DeathOpKind::Return, 0, 0, 0, None, None, Vec::new())
                }
                DeathInstructionKindJson::Comment => {
                    (fb::DeathOpKind::Comment, 0, 0, 0, None, None, Vec::new())
                }
                DeathInstructionKindJson::Function { name, args } => {
                    let mut encoded = Vec::with_capacity(args.len());
                    for a in args {
                        encoded.push(encode_atom(a, pool)?);
                    }
                    (
                        fb::DeathOpKind::Function,
                        pool.intern(name),
                        0,
                        0,
                        None,
                        None,
                        encoded,
                    )
                }
            };
            let args = if args_vec.is_empty() {
                None
            } else {
                Some(b.create_vector(&args_vec))
            };
            ins_offs.push(fb::DeathInstructionTable::create(
                b,
                &fb::DeathInstructionTableArgs {
                    source_line: ins.source_line,
                    op,
                    name_idx,
                    let_value,
                    operator_idx,
                    has_left: left.is_some(),
                    left: left.as_ref(),
                    has_right: right.is_some(),
                    right: right.as_ref(),
                    args,
                },
            ));
        }

        let instructions = Some(b.create_vector(&ins_offs));
        script_offs.push(fb::DeathScriptTable::create(
            b,
            &fb::DeathScriptTableArgs {
                requested_path_idx,
                requested_alias_indices,
                resolved: s.resolved,
                instructions,
            },
        ));
    }

    let supported_host_commands = Some(str_vec(b, &root.supported_host_commands));
    let scripts = Some(b.create_vector(&script_offs));
    Ok(fb::DeathScriptCatalogueTable::create(
        b,
        &fb::DeathScriptCatalogueTableArgs {
            schema_version: root.schema_version,
            unique_reference_count: root.summary.unique_reference_count,
            resolved_script_count: root.summary.resolved_script_count,
            missing_script_count: root.summary.missing_script_count,
            parse_error_count: root.summary.parse_error_count,
            host_command_count: root.summary.host_command_count,
            supported_host_commands,
            scripts,
        },
    ))
}
