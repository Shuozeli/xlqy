//! FlatBuffers decoders for source loot drops and source death scripts.

use anyhow::{anyhow, bail, Result};
use xlqy3_shared::world_tables_fb as fb;

use super::{pool_str, str_vec, verify};
use crate::death_scripts::{
    SourceArgument, SourceDeathRoot, SourceDeathSummary, SourceInstruction, SourceInstructionKind,
    SourceOperand, SourceScript, SourceValue,
};
use crate::loot::{
    SourceDropFile, SourceDropRow, SourceSection, SourceTaskCompletion, SourceTaskDropRow,
};

pub(crate) fn decode_source_drops(bytes: &[u8]) -> Result<SourceDropFile> {
    let root = verify(bytes)?;
    let pool = root.strings().ok_or_else(|| anyhow!("missing string pool"))?;
    let t = root.loot().ok_or_else(|| anyhow!("missing loot"))?;
    let mut drop_sections = Vec::new();
    if let Some(secs) = t.drop_sections() {
        drop_sections.reserve(secs.len());
        for s in secs.iter() {
            let mut rows = Vec::new();
            if let Some(rs) = s.rows() {
                rows.reserve(rs.len());
                for r in rs.iter() {
                    rows.push(SourceDropRow {
                        item_name: pool_str(&pool, r.item_name_idx())?.to_owned(),
                        denominator: r.denominator(),
                        source_line: r.source_line(),
                    });
                }
            }
            drop_sections.push(SourceSection {
                name: pool_str(&pool, s.name_idx())?.to_owned(),
                source_line: s.source_line(),
                rows,
            });
        }
    }
    let mut task_sections = Vec::new();
    if let Some(secs) = t.task_sections() {
        task_sections.reserve(secs.len());
        for s in secs.iter() {
            let mut rows = Vec::new();
            if let Some(rs) = s.rows() {
                rows.reserve(rs.len());
                for r in rs.iter() {
                    rows.push(SourceTaskDropRow {
                        source_key: pool_str(&pool, r.source_key_idx())?.to_owned(),
                        task_name: pool_str(&pool, r.task_name_idx())?.to_owned(),
                        item_name: pool_str(&pool, r.item_name_idx())?.to_owned(),
                        denominator: r.denominator(),
                        source_line: r.source_line(),
                    });
                }
            }
            task_sections.push(SourceSection {
                name: pool_str(&pool, s.name_idx())?.to_owned(),
                source_line: s.source_line(),
                rows,
            });
        }
    }
    let mut task_completion = Vec::new();
    if let Some(tc) = t.task_completion() {
        task_completion.reserve(tc.len());
        for c in tc.iter() {
            task_completion.push(SourceTaskCompletion {
                task_name: pool_str(&pool, c.task_name_idx())?.to_owned(),
                completion: c.completion(),
                source_line: c.source_line(),
            });
        }
    }
    Ok(SourceDropFile {
        schema_version: t.schema_version(),
        drop_sections,
        task_sections,
        task_completion,
    })
}

fn decode_atom(
    pool: &flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<&str>>,
    atom: &fb::DeathAtomRecord,
) -> Result<(String, SourceValue)> {
    match atom.kind() {
        fb::DeathValueKind::Int => Ok(("int".to_owned(), SourceValue::Int(atom.int_val()))),
        fb::DeathValueKind::Var => Ok((
            "var".to_owned(),
            SourceValue::String(pool_str(pool, atom.str_idx())?.to_owned()),
        )),
        fb::DeathValueKind::StringVal => Ok((
            "string".to_owned(),
            SourceValue::String(pool_str(pool, atom.str_idx())?.to_owned()),
        )),
        other => bail!("unknown DeathValueKind {:?}", other),
    }
}

pub(crate) fn decode_death_scripts(bytes: &[u8]) -> Result<SourceDeathRoot> {
    let root = verify(bytes)?;
    let pool = root.strings().ok_or_else(|| anyhow!("missing string pool"))?;
    let t = root
        .death_scripts()
        .ok_or_else(|| anyhow!("missing death_scripts"))?;
    let mut scripts = Vec::new();
    if let Some(sv) = t.scripts() {
        scripts.reserve(sv.len());
        for s in sv.iter() {
            let mut requested_aliases = Vec::new();
            if let Some(al) = s.requested_alias_indices() {
                for idx in al.iter() {
                    requested_aliases.push(pool_str(&pool, idx)?.to_owned());
                }
            }
            let mut instructions = Vec::new();
            if let Some(ins) = s.instructions() {
                instructions.reserve(ins.len());
                for i in ins.iter() {
                    let kind = match i.op() {
                        fb::DeathOpKind::Proc => SourceInstructionKind::Proc {
                            name: pool_str(&pool, i.name_idx())?.to_owned(),
                        },
                        fb::DeathOpKind::EndProc => SourceInstructionKind::EndProc,
                        fb::DeathOpKind::Call => SourceInstructionKind::Call {
                            name: pool_str(&pool, i.name_idx())?.to_owned(),
                        },
                        fb::DeathOpKind::Let => SourceInstructionKind::Let {
                            variable: pool_str(&pool, i.name_idx())?.to_owned(),
                            value: i.let_value(),
                        },
                        fb::DeathOpKind::If => {
                            let l = i.left().ok_or_else(|| anyhow!("if missing left"))?;
                            let r = i.right().ok_or_else(|| anyhow!("if missing right"))?;
                            let (lk, lv) = decode_atom(&pool, l)?;
                            let (rk, rv) = decode_atom(&pool, r)?;
                            SourceInstructionKind::If {
                                left: SourceOperand { kind: lk, value: lv },
                                operator: pool_str(&pool, i.operator_idx())?.to_owned(),
                                right: SourceOperand { kind: rk, value: rv },
                            }
                        }
                        fb::DeathOpKind::EndIf => SourceInstructionKind::EndIf,
                        fb::DeathOpKind::Goto => SourceInstructionKind::Goto {
                            name: pool_str(&pool, i.name_idx())?.to_owned(),
                        },
                        fb::DeathOpKind::Label => SourceInstructionKind::Label {
                            name: pool_str(&pool, i.name_idx())?.to_owned(),
                        },
                        fb::DeathOpKind::Return => SourceInstructionKind::Return,
                        fb::DeathOpKind::Comment => SourceInstructionKind::Comment,
                        fb::DeathOpKind::Function => {
                            let mut args = Vec::new();
                            if let Some(av) = i.args() {
                                for a in av.iter() {
                                    let (k, v) = decode_atom(&pool, a)?;
                                    args.push(SourceArgument { kind: k, value: v });
                                }
                            }
                            SourceInstructionKind::Function {
                                name: pool_str(&pool, i.name_idx())?.to_owned(),
                                args,
                            }
                        }
                        other => bail!("unknown DeathOpKind {:?}", other),
                    };
                    instructions.push(SourceInstruction {
                        source_line: i.source_line() as usize,
                        _raw: String::new(),
                        kind,
                    });
                }
            }
            scripts.push(SourceScript {
                requested_path: pool_str(&pool, s.requested_path_idx())?.to_owned(),
                requested_aliases,
                resolved: s.resolved(),
                instructions,
            });
        }
    }
    Ok(SourceDeathRoot {
        schema_version: t.schema_version(),
        summary: SourceDeathSummary {
            unique_reference_count: t.unique_reference_count() as usize,
            resolved_script_count: t.resolved_script_count() as usize,
            missing_script_count: t.missing_script_count() as usize,
            parse_error_count: t.parse_error_count() as usize,
            host_command_count: t.host_command_count() as usize,
        },
        supported_host_commands: str_vec(t.supported_host_commands()),
        scripts,
    })
}
