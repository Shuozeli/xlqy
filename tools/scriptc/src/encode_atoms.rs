//! Low-level FlatBuffers atom encoders (opcodes, operands, arguments, source metadata).

use crate::compile::StringPool;
use crate::input::{IrArgument, IrOperand, IrSource};
use crate::schema::xlqy_3::script_ir as fb;
use anyhow::{bail, Result};

pub fn op_to_fb(op: &str) -> Result<fb::IrOpStorage> {
    Ok(match op {
        "proc" => fb::IrOpStorage::Proc,
        "end_proc" => fb::IrOpStorage::EndProc,
        "label" => fb::IrOpStorage::Label,
        "comment" => fb::IrOpStorage::Comment,
        "let" => fb::IrOpStorage::Let,
        "if" => fb::IrOpStorage::If,
        "end_if" => fb::IrOpStorage::EndIf,
        "call" => fb::IrOpStorage::Call,
        "goto" => fb::IrOpStorage::Goto,
        "return" => fb::IrOpStorage::Return,
        "dialogue" => fb::IrOpStorage::Dialogue,
        "choice_prompt" => fb::IrOpStorage::ChoicePrompt,
        "read_choice" => fb::IrOpStorage::ReadChoice,
        "script_handoff" => fb::IrOpStorage::ScriptHandoff,
        "host_call" => fb::IrOpStorage::HostCall,
        "unsupported" => fb::IrOpStorage::Unsupported,
        other => bail!("unknown IR op '{other}'"),
    })
}

fn operand_kind_to_fb(kind: &str) -> Result<fb::OperandKindStorage> {
    Ok(match kind {
        "" => fb::OperandKindStorage::Empty,
        "variable" => fb::OperandKindStorage::Variable,
        "integer" => fb::OperandKindStorage::Integer,
        "identifier" => fb::OperandKindStorage::Identifier,
        "path" => fb::OperandKindStorage::Path,
        "invalid" => fb::OperandKindStorage::Invalid,
        "raw" => fb::OperandKindStorage::Raw,
        "string" => fb::OperandKindStorage::String,
        other => bail!("unknown operand kind '{other}'"),
    })
}

pub fn compare_op_to_fb(op: &str) -> Result<fb::CompareOpStorage> {
    Ok(match op {
        "" => fb::CompareOpStorage::None,
        "==" => fb::CompareOpStorage::Eq,
        "!=" => fb::CompareOpStorage::Ne,
        ">=" => fb::CompareOpStorage::Ge,
        "<=" => fb::CompareOpStorage::Le,
        ">" => fb::CompareOpStorage::Gt,
        "<" => fb::CompareOpStorage::Lt,
        other => bail!("unknown compare operator '{other}'"),
    })
}

pub fn build_source<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    pool: &mut StringPool,
    src: &IrSource,
) -> flatbuffers::WIPOffset<fb::ScriptSourceStorage<'a>> {
    let path_idx = pool.intern(&src.path);
    let sha256_idx = pool.intern(&src.sha256);
    let encoding_idx = pool.intern(&src.encoding);
    fb::ScriptSourceStorage::create(
        b,
        &fb::ScriptSourceStorageArgs {
            path_idx,
            sha256_idx,
            bytes: src.bytes as u32,
            encoding_idx,
            decode_replacement: src.decode_replacement,
        },
    )
}

pub fn build_operand<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    pool: &mut StringPool,
    op: &IrOperand,
) -> Result<Option<flatbuffers::WIPOffset<fb::OperandStorage<'a>>>> {
    if op.kind.is_empty() && op.name.is_empty() && op.value == 0 && op.raw.is_empty() {
        return Ok(None);
    }
    let kind = operand_kind_to_fb(&op.kind)?;
    let name_idx = pool.intern(&op.name);
    let canonical_raw = match op.kind.as_str() {
        "integer" => op.value.to_string(),
        "variable" => format!("${}", op.name),
        "identifier" | "path" if !op.name.is_empty() => op.name.clone(),
        _ => String::new(),
    };
    let raw_idx = if !op.raw.is_empty() && (canonical_raw.is_empty() || op.raw != canonical_raw) {
        pool.intern(&op.raw)
    } else {
        0
    };
    Ok(Some(fb::OperandStorage::create(
        b,
        &fb::OperandStorageArgs {
            kind,
            name_idx,
            int_value: op.value,
            raw_idx,
        },
    )))
}

pub fn build_arg<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    pool: &mut StringPool,
    arg: &IrArgument,
) -> Result<flatbuffers::WIPOffset<fb::ArgStorage<'a>>> {
    let mut name_idx = 0;
    let mut str_idx = 0;
    let mut int_value = 0i64;
    let mut bool_value = false;
    let mut canonical_raw = None;
    let kind = match arg.kind.as_str() {
        "" | "empty" => fb::ArgKindStorage::Empty,
        "integer" => {
            int_value = arg.value.as_i64().unwrap_or(0);
            canonical_raw = Some(int_value.to_string());
            fb::ArgKindStorage::Integer
        }
        "string" => {
            let s = arg.value.as_str().unwrap_or("");
            str_idx = pool.intern(s);
            canonical_raw = Some(format!("\"{s}\""));
            fb::ArgKindStorage::String
        }
        "malformed-string" => {
            let s = arg.value.as_str().unwrap_or("");
            str_idx = pool.intern(s);
            fb::ArgKindStorage::MalformedString
        }
        "variable" => {
            name_idx = pool.intern(&arg.name);
            canonical_raw = Some(format!("${}", arg.name));
            fb::ArgKindStorage::Variable
        }
        "raw" => fb::ArgKindStorage::Raw,
        "bool" => {
            bool_value = arg.value.as_bool().unwrap_or(false);
            canonical_raw = Some(bool_value.to_string());
            fb::ArgKindStorage::Bool
        }
        other => bail!("unknown argument kind '{other}'"),
    };
    let raw_idx = if !arg.raw.is_empty() && canonical_raw.as_deref() != Some(arg.raw.as_str()) {
        pool.intern(&arg.raw)
    } else {
        0
    };
    Ok(fb::ArgStorage::create(
        b,
        &fb::ArgStorageArgs {
            kind,
            name_idx,
            str_idx,
            int_value,
            bool_value,
            raw_idx,
        },
    ))
}
