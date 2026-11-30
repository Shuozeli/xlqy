//! The versioned JSON declaration. Every field is required and unknown fields
//! are rejected; the catalogue converts it into typed lines before use.
use serde::Deserialize;
use std::collections::HashMap;

pub(super) const PATH: &str = "items/equipment_lines.json";
pub(super) const FORMAT: &str = "xlqy-equipment-lines";
pub(super) const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Declaration {
    pub(super) format: String,
    pub(super) schema_version: u32,
    #[allow(dead_code)] // provenance for audits; never interpreted
    pub(super) provenance: HashMap<String, String>,
    pub(super) classes: Vec<ClassDecl>,
    pub(super) costs: Vec<CostDecl>,
    pub(super) lint_exceptions: Vec<LintExceptionDecl>,
    pub(super) lines: Vec<LineDecl>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ClassDecl {
    pub(super) label: String,
    pub(super) item_class: i32,
    pub(super) gem: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CostDecl {
    pub(super) tier: u8,
    pub(super) class: String,
    pub(super) gem: String,
    pub(super) count: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LintExceptionDecl {
    pub(super) from: String,
    pub(super) to: String,
    pub(super) stat: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LineDecl {
    pub(super) id: String,
    pub(super) slot: String,
    pub(super) profession: i32,
    pub(super) gender: i32,
    pub(super) upgradable: bool,
    pub(super) members: Vec<MemberDecl>,
    #[serde(default)]
    #[allow(dead_code)] // documentation only
    pub(super) reason: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MemberDecl {
    pub(super) item: String,
    pub(super) name: String,
    pub(super) tier: u8,
}

impl Declaration {
    pub(super) fn decode(raw: &str) -> anyhow::Result<Self> {
        let declaration: Self = serde_json::from_str(raw)?;
        anyhow::ensure!(
            declaration.format == FORMAT && declaration.schema_version == SCHEMA_VERSION,
            "unsupported equipment line declaration {} v{}",
            declaration.format,
            declaration.schema_version
        );
        Ok(declaration)
    }
}
