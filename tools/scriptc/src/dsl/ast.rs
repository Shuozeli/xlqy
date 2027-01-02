//! Abstract syntax tree for `.xlqy` script source files.

use crate::input::IrSource;

#[derive(Debug, Clone)]
pub struct DslFile {
    pub attrs: DslAttrs,
    pub header: ScriptHeader,
    pub body: Vec<DslStmt>,
}

#[derive(Debug, Clone, Default)]
pub struct DslAttrs {
    pub source: Option<IrSource>,
    pub entry_procedure: Option<String>,
    pub parse_status: Option<String>,
    pub first_invalid_line: Option<u32>,
    pub allow_legacy_consume: bool,
    pub allow_legacy_unbalanced: bool,
    pub allow_legacy_truncated: bool,
    pub keep_raw: bool,
    pub no_implicit_proc: bool,
}

#[derive(Debug, Clone)]
pub enum ScriptHeader {
    OnUse {
        item_name: String,
        id: String,
        virtual_path: String,
    },
    OnTalk {
        npc_path: String,
        id: String,
        virtual_path: String,
    },
    Script {
        runtime: String,
        id: String,
        virtual_path: String,
    },
}

impl ScriptHeader {
    pub fn runtime(&self) -> &str {
        match self {
            Self::OnUse { .. } => "server",
            Self::OnTalk { .. } => "client",
            Self::Script { runtime, .. } => runtime,
        }
    }

    pub fn id(&self) -> &str {
        match self {
            Self::OnUse { id, .. } | Self::OnTalk { id, .. } | Self::Script { id, .. } => id,
        }
    }

    pub fn virtual_path(&self) -> &str {
        match self {
            Self::OnUse { virtual_path, .. }
            | Self::OnTalk { virtual_path, .. }
            | Self::Script { virtual_path, .. } => virtual_path,
        }
    }

    pub fn is_on_use(&self) -> bool {
        matches!(self, Self::OnUse { .. })
    }
}

#[derive(Debug, Clone)]
pub struct DslStmt {
    pub line: u32,
    pub raw: Option<String>,
    pub kind: DslStmtKind,
}

#[derive(Debug, Clone)]
pub enum DslStmtKind {
    Proc {
        name: String,
        body: Vec<DslStmt>,
        end_line: u32,
        end_raw: Option<String>,
    },
    /// Legacy unbalanced proc opener (only allowed with `#[allow(legacy_unbalanced)]`).
    ProcOpen { name: String },
    /// Legacy unbalanced end_proc (only allowed with `#[allow(legacy_unbalanced)]`).
    EndProc,
    Label { name: String },
    Let {
        var: String,
        value: i64,
        target_raw: Option<String>,
        value_raw: Option<String>,
    },
    If {
        left: DslCondOperand,
        op: String,
        right: DslCondOperand,
        then_body: Vec<DslStmt>,
        else_body: Option<Vec<DslStmt>>,
        end_line: u32,
        end_raw: Option<String>,
    },
    /// Legacy unbalanced `If` without matching `EndIf` (gated by `#[allow(legacy_unbalanced)]`).
    IfOpen {
        left: DslCondOperand,
        op: String,
        right: DslCondOperand,
    },
    /// Legacy stray `EndIf` (gated by `#[allow(legacy_unbalanced)]`).
    EndIf,
    Call { target: String, target_raw: Option<String> },
    Goto { target: String, target_raw: Option<String> },
    Return,
    ConsumeSelf,
    KeepItem,
    Say {
        id: String,
        portrait: String,
        speaker: String,
        text: DslText,
        explicit_args: Option<Vec<DslArg>>,
    },
    /// Structured high-level choice dispatch: `choose(...) { option ... => ... }`.
    Choose {
        id: String,
        portrait: String,
        speaker: String,
        into_var: String,
        options: Vec<ChooseOption>,
    },
    /// Exact low-level choice prompt (lossless round-trip for legacy scripts).
    PromptChoice {
        id: String,
        portrait: String,
        speaker: String,
        choices: Vec<PromptChoiceEntry>,
        explicit_args: Option<Vec<DslArg>>,
    },
    ReadChoice {
        var: String,
        explicit_args: Option<Vec<DslArg>>,
    },
    ScriptHandoff {
        host_name: String,
        target_runtime: String,
        path: String,
        normalized_target: Option<String>,
        resolution: Option<String>,
        explicit_args: Option<Vec<DslArg>>,
    },
    HostCall {
        host_name: String,
        args: Vec<DslArg>,
    },
    /// Legacy raw comment retained only for raw-replay scripts.
    Comment(String),
    /// Legacy unsupported instruction (gated by `#[allow(legacy_truncated)]`).
    Unsupported { token: String, reason: String },
}

#[derive(Debug, Clone)]
pub enum DslCondOperand {
    Var { name: String, raw: Option<String> },
    Int { value: i64, raw: Option<String> },
    Invalid { name: String, raw: String },
}

#[derive(Debug, Clone)]
pub struct ChooseOption {
    pub line: u32,
    pub label: DslText,
    pub body: Vec<DslStmt>,
}

#[derive(Debug, Clone)]
pub struct PromptChoiceEntry {
    pub ordinal: i64,
    pub id: String,
    pub label: DslText,
}

#[derive(Debug, Clone)]
pub enum DslText {
    Plain(String),
    Tr { key: String, zh_default: String },
}

impl DslText {
    pub fn zh_value(&self) -> &str {
        match self {
            Self::Plain(s) => s,
            Self::Tr { zh_default, .. } => zh_default,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DslArg {
    pub kind: DslArgKind,
    pub raw_override: Option<String>,
}

#[derive(Debug, Clone)]
pub enum DslArgKind {
    Int(i64),
    Bool(bool),
    String(String),
    Tr { key: String, zh_default: String },
    TypedRef { kind: String, value: String },
    Var(String),
    Empty,
    MalformedString(String),
    Raw(String),
}
