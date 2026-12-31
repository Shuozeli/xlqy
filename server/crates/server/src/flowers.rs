//! Source-authentic flower names used by the task-script `SetFlower` host.
//!
//! The selected Windows server loads `Data/Flower.ini`, draws an inclusive
//! one-based index, persists the chosen text, and never derives the list from
//! the browser.  The checked-in manifest is a deterministic conversion of
//! that exact file and is validated again at server startup.

use std::path::Path;

use anyhow::{bail, Context, Result};
use rand::Rng;
use serde::Deserialize;

const SELECTED_SOURCE_PATH: &str = "Usr/GameServer/Data/Flower.ini";
const SELECTED_SOURCE_SHA256: &str =
    "b2ab4e6c9740440a18475019a4d4b4012f28b02f500c030b90ca636e22a8b697";
const SELECTED_NAME_COUNT: usize = 100;

#[derive(Debug, Deserialize)]
pub(crate) struct SourceContract {
    pub(crate) path: String,
    pub(crate) sha256: String,
    pub(crate) decoded_as: String,
    pub(crate) count_key: String,
    pub(crate) name_section: String,
    pub(crate) index_base: u8,
}

#[derive(Debug, Deserialize)]
pub(crate) struct SourceFlowerRecord {
    pub(crate) source_index: usize,
    pub(crate) name: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct SourceFlowerFile {
    pub(crate) schema_version: u32,
    pub(crate) source_contract: SourceContract,
    pub(crate) declared_count: usize,
    pub(crate) flowers: Vec<SourceFlowerRecord>,
}

/// Validated, immutable `Flower.ini` row order shared by all sessions.
#[derive(Debug, Clone, Default)]
pub struct SourceFlowerCatalogue {
    names: Vec<String>,
}

impl SourceFlowerCatalogue {
    pub fn load(data_dir: &Path) -> Result<Self> {
        let path = data_dir.join(crate::world_tables_fbs::WORLD_TABLES_FILE);
        let raw = std::fs::read(&path)
            .with_context(|| format!("read source flower catalogue {}", path.display()))?;
        let source = crate::world_tables_fbs::world_maps::decode_flowers(&raw)
            .with_context(|| format!("decode source flower catalogue {}", path.display()))?;
        Self::from_source(source)
            .with_context(|| format!("validate source flower catalogue {}", path.display()))
    }

    fn from_source(source: SourceFlowerFile) -> Result<Self> {
        if source.schema_version != 1 {
            bail!(
                "unsupported source flower catalogue version {}",
                source.schema_version
            );
        }
        let contract = &source.source_contract;
        if contract.path != SELECTED_SOURCE_PATH
            || contract.sha256 != SELECTED_SOURCE_SHA256
            || contract.decoded_as != "utf-8-sig"
            || contract.count_key != "Init/数量"
            || contract.name_section != "Name"
            || contract.index_base != 1
        {
            bail!("source flower catalogue provenance does not match the selected build");
        }
        if source.declared_count != SELECTED_NAME_COUNT
            || source.flowers.len() != source.declared_count
        {
            bail!(
                "source flower catalogue count is {}/{}, expected {}",
                source.flowers.len(),
                source.declared_count,
                SELECTED_NAME_COUNT
            );
        }

        let mut names = Vec::with_capacity(source.flowers.len());
        for (offset, record) in source.flowers.into_iter().enumerate() {
            let expected_index = offset + 1;
            if record.source_index != expected_index {
                bail!(
                    "source flower row {} has index {}",
                    expected_index,
                    record.source_index
                );
            }
            if record.name.is_empty() {
                bail!("source flower row {} is empty", expected_index);
            }
            let (encoded, _, had_errors) = encoding_rs::GBK.encode(&record.name);
            if had_errors || encoded.len() > 19 {
                bail!(
                    "source flower row {} does not fit the Windows CP936 char[20] field",
                    expected_index
                );
            }
            names.push(record.name);
        }
        Ok(Self { names })
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// Resolve the original one-based INI key.
    pub fn name_at_source_index(&self, source_index: usize) -> Option<&str> {
        source_index
            .checked_sub(1)
            .and_then(|offset| self.names.get(offset))
            .map(String::as_str)
    }

    /// Mirror `GmRandom(1, Max)` while retaining the original row order.
    pub fn random_name<'a>(&'a self, rng: &mut impl Rng) -> Result<&'a str> {
        if self.names.is_empty() {
            bail!("source flower catalogue is empty");
        }
        let source_index = rng.gen_range(1..=self.names.len());
        Ok(self
            .name_at_source_index(source_index)
            .expect("generated source flower index is in range"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;

    #[test]
    fn selected_catalogue_preserves_all_one_based_source_rows() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = SourceFlowerCatalogue::load(&data).expect("source flowers");
        assert_eq!(catalogue.len(), 100);
        assert!(!catalogue.is_empty());
        assert_eq!(catalogue.name_at_source_index(0), None);
        assert_eq!(catalogue.name_at_source_index(1), Some("曼陀罗花"));
        assert_eq!(catalogue.name_at_source_index(100), Some("百合花"));
        assert_eq!(catalogue.name_at_source_index(101), None);

        let mut rng = rand::rngs::StdRng::seed_from_u64(0x584c_5159);
        for _ in 0..1_000 {
            let selected = catalogue.random_name(&mut rng).unwrap();
            assert!(catalogue.names.iter().any(|name| name == selected));
        }
    }
}
