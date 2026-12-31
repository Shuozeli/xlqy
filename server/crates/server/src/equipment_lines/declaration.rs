//! The versioned JSON declaration. Every field is required and unknown fields
//! are rejected; the catalogue converts it into typed lines before use.
use serde::Deserialize;
use std::collections::HashMap;

#[cfg(test)]
pub(super) const PATH: &str = "items/equipment_lines.json";
pub(super) const FORMAT: &str = "xlqy-equipment-lines";
pub(super) const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Declaration {
    pub(crate) format: String,
    pub(crate) schema_version: u32,
    #[allow(dead_code)] // provenance for audits; never interpreted
    pub(crate) provenance: HashMap<String, String>,
    pub(crate) classes: Vec<ClassDecl>,
    pub(crate) costs: Vec<CostDecl>,
    pub(crate) lint_exceptions: Vec<LintExceptionDecl>,
    pub(crate) lines: Vec<LineDecl>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ClassDecl {
    pub(crate) label: String,
    pub(crate) item_class: i32,
    pub(crate) gem: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CostDecl {
    pub(crate) tier: u8,
    pub(crate) class: String,
    pub(crate) gem: String,
    pub(crate) count: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LintExceptionDecl {
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) stat: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LineDecl {
    pub(crate) id: String,
    pub(crate) slot: String,
    pub(crate) profession: i32,
    pub(crate) gender: i32,
    pub(crate) upgradable: bool,
    pub(crate) members: Vec<MemberDecl>,
    #[serde(default)]
    #[allow(dead_code)] // documentation only
    pub(crate) reason: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MemberDecl {
    pub(crate) item: String,
    pub(crate) name: String,
    pub(crate) tier: u8,
}

#[cfg(test)]
impl Declaration {
    pub(super) fn decode(raw: &str) -> anyhow::Result<Self> {
        let declaration: Self = serde_json::from_str(raw)?;
        declaration.check_header()?;
        Ok(declaration)
    }
}

impl Declaration {
    pub(super) fn check_header(&self) -> anyhow::Result<()> {
        anyhow::ensure!(
            self.format == FORMAT && self.schema_version == SCHEMA_VERSION,
            "unsupported equipment line declaration {} v{}",
            self.format,
            self.schema_version
        );
        Ok(())
    }
}
