//! Shared JSON readers, manifest hashing, string interning, and FlatBuffers helpers.

use crate::schema::xlqy_3::world_tables as fb;
use anyhow::{Context, Result};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

pub const WORLD_TABLES_SCHEMA_VERSION: u32 = 1;
pub const WORLD_TABLES_IDENTIFIER: &str = "XWT1";

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

#[derive(Debug, Clone)]
pub struct SourcePin {
    pub relative_path: String,
    pub sha256: String,
    pub fnv1a64: u64,
    pub byte_len: u64,
}

pub struct InputLoader<'a> {
    pub data_dir: &'a Path,
    pub pins: Vec<SourcePin>,
    pub total_json_bytes: u64,
}

impl<'a> InputLoader<'a> {
    pub fn new(data_dir: &'a Path) -> Self {
        Self {
            data_dir,
            pins: Vec::new(),
            total_json_bytes: 0,
        }
    }

    pub fn read_raw(&mut self, relative: &str) -> Result<(Vec<u8>, u64)> {
        let path = self.data_dir.join(relative);
        let bytes = std::fs::read(&path)
            .with_context(|| format!("read source table {}", path.display()))?;
        let sha256 = sha256_hex(&bytes);
        let fnv = fnv1a64(&bytes);
        let byte_len = bytes.len() as u64;
        self.total_json_bytes += byte_len;
        self.pins.push(SourcePin {
            relative_path: relative.to_owned(),
            sha256,
            fnv1a64: fnv,
            byte_len,
        });
        Ok((bytes, fnv))
    }

    pub fn read_json<T: serde::de::DeserializeOwned>(&mut self, relative: &str) -> Result<T> {
        let (bytes, _) = self.read_raw(relative)?;
        serde_json::from_slice(&bytes)
            .with_context(|| format!("parse JSON source table {relative}"))
    }

    pub fn read_json_with_fnv<T: serde::de::DeserializeOwned>(
        &mut self,
        relative: &str,
    ) -> Result<(T, u64)> {
        let (bytes, fnv) = self.read_raw(relative)?;
        let parsed = serde_json::from_slice(&bytes)
            .with_context(|| format!("parse JSON source table {relative}"))?;
        Ok((parsed, fnv))
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

pub fn fnv1a64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(FNV_OFFSET, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(FNV_PRIME)
    })
}

pub struct StringPool {
    values: Vec<String>,
    index: HashMap<String, u32>,
}

impl StringPool {
    pub fn new() -> Self {
        let mut index = HashMap::with_capacity(16_384);
        index.insert(String::new(), 0);
        Self {
            values: vec![String::new()],
            index,
        }
    }

    pub fn intern(&mut self, value: &str) -> u32 {
        if value.is_empty() {
            return 0;
        }
        if let Some(&idx) = self.index.get(value) {
            return idx;
        }
        let idx = self.values.len() as u32;
        self.values.push(value.to_owned());
        self.index.insert(value.to_owned(), idx);
        idx
    }

    pub fn values(&self) -> &[String] {
        &self.values
    }
}

impl Default for StringPool {
    fn default() -> Self {
        Self::new()
    }
}

pub fn str_vec<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    items: &[String],
) -> flatbuffers::WIPOffset<flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<&'a str>>> {
    let offs: Vec<_> = items.iter().map(|s| b.create_string(s)).collect();
    b.create_vector(&offs)
}

pub fn kv_i32_vec<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    map: &BTreeMap<String, i32>,
) -> flatbuffers::WIPOffset<flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<fb::StringI32Kv<'a>>>> {
    let offs: Vec<_> = map
        .iter()
        .map(|(k, &v)| {
            let key = Some(b.create_string(k));
            fb::StringI32Kv::create(b, &fb::StringI32KvArgs { key, value: v })
        })
        .collect();
    b.create_vector(&offs)
}

pub fn kv_u16_vec<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    map: &BTreeMap<String, u16>,
) -> flatbuffers::WIPOffset<flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<fb::StringU16Kv<'a>>>> {
    let offs: Vec<_> = map
        .iter()
        .map(|(k, &v)| {
            let key = Some(b.create_string(k));
            fb::StringU16Kv::create(b, &fb::StringU16KvArgs { key, value: v })
        })
        .collect();
    b.create_vector(&offs)
}

pub fn kv_u8_vec<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    map: &BTreeMap<String, u8>,
) -> flatbuffers::WIPOffset<flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<fb::StringU8Kv<'a>>>> {
    let offs: Vec<_> = map
        .iter()
        .map(|(k, &v)| {
            let key = Some(b.create_string(k));
            fb::StringU8Kv::create(b, &fb::StringU8KvArgs { key, value: v })
        })
        .collect();
    b.create_vector(&offs)
}

pub fn kv_f64_vec<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    map: &BTreeMap<String, f64>,
) -> flatbuffers::WIPOffset<flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<fb::StringF64Kv<'a>>>> {
    let offs: Vec<_> = map
        .iter()
        .map(|(k, &v)| {
            let key = Some(b.create_string(k));
            fb::StringF64Kv::create(b, &fb::StringF64KvArgs { key, value: v })
        })
        .collect();
    b.create_vector(&offs)
}

pub fn quad_i32(q: [[i32; 2]; 4]) -> fb::QuadI32 {
    fb::QuadI32::new(
        q[0][0], q[0][1], q[1][0], q[1][1], q[2][0], q[2][1], q[3][0], q[3][1],
    )
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum RewardEntryJson {
    Numen { amount: i32 },
    Gold { amount: u64 },
    Yuanbao { amount: u64 },
    Item { name: String, count: u32 },
    RandomInlayGem { count: u32 },
    Title { title: String },
}

pub fn build_reward<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    entry: &RewardEntryJson,
) -> flatbuffers::WIPOffset<fb::RewardEntryTable<'a>> {
    match entry {
        RewardEntryJson::Numen { amount } => fb::RewardEntryTable::create(
            b,
            &fb::RewardEntryTableArgs {
                kind: fb::RewardKind::Numen,
                amount_i32: *amount,
                amount_u64: 0,
                count_u32: 0,
                text: None,
            },
        ),
        RewardEntryJson::Gold { amount } => fb::RewardEntryTable::create(
            b,
            &fb::RewardEntryTableArgs {
                kind: fb::RewardKind::Gold,
                amount_i32: 0,
                amount_u64: *amount,
                count_u32: 0,
                text: None,
            },
        ),
        RewardEntryJson::Yuanbao { amount } => fb::RewardEntryTable::create(
            b,
            &fb::RewardEntryTableArgs {
                kind: fb::RewardKind::Yuanbao,
                amount_i32: 0,
                amount_u64: *amount,
                count_u32: 0,
                text: None,
            },
        ),
        RewardEntryJson::Item { name, count } => {
            let text = Some(b.create_string(name));
            fb::RewardEntryTable::create(
                b,
                &fb::RewardEntryTableArgs {
                    kind: fb::RewardKind::Item,
                    amount_i32: 0,
                    amount_u64: 0,
                    count_u32: *count,
                    text,
                },
            )
        }
        RewardEntryJson::RandomInlayGem { count } => fb::RewardEntryTable::create(
            b,
            &fb::RewardEntryTableArgs {
                kind: fb::RewardKind::RandomInlayGem,
                amount_i32: 0,
                amount_u64: 0,
                count_u32: *count,
                text: None,
            },
        ),
        RewardEntryJson::Title { title } => {
            let text = Some(b.create_string(title));
            fb::RewardEntryTable::create(
                b,
                &fb::RewardEntryTableArgs {
                    kind: fb::RewardKind::Title,
                    amount_i32: 0,
                    amount_u64: 0,
                    count_u32: 0,
                    text,
                },
            )
        }
    }
}

pub fn build_reward_vec<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    entries: &[RewardEntryJson],
) -> flatbuffers::WIPOffset<flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<fb::RewardEntryTable<'a>>>> {
    let offs: Vec<_> = entries.iter().map(|e| build_reward(b, e)).collect();
    b.create_vector(&offs)
}

#[derive(Debug, Clone, Deserialize)]
pub struct SourceFileHashJson {
    pub path: String,
    pub sha256: String,
}

pub fn build_file_hash<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    h: &SourceFileHashJson,
) -> flatbuffers::WIPOffset<fb::SourceFileHashTable<'a>> {
    let path = Some(b.create_string(&h.path));
    let sha256 = Some(b.create_string(&h.sha256));
    fb::SourceFileHashTable::create(b, &fb::SourceFileHashTableArgs { path, sha256 })
}

