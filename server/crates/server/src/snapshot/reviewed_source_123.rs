#![cfg(test)]
//! A narrow, reviewed exception for the historical enemy V1 / pet-original pair.
//! The fixture was copied from the 2026-09-08 installation, never inferred from
//! candidate bytes. It preserves the original source oracle and does not prove
//! historical upload identity, aesthetics, or gameplay approval.

use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

const RECEIPT: &str = include_str!("fixtures/source-123-v1-20260908.json");
const VISUAL: &str = "/char/动物/123.chr";
const CHR_SHA: &str = "573a1f3d63ece185ccc757406443390b5a67422199c6a3fa1b737f7bfd373e27";
const PACKAGE_SHA: &str = "4cf687f2297666e189a59e786d2f1e7ee0814af394a28549195e55462e6e63c8";
const INSTALLATION_SHA: &str = "0acc260b14aef352e94e302a8c908f20be64c753c4281bb70c8db9d608025de6";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    format: String,
    schema_version: u32,
    provenance: Provenance,
    records: Vec<Record>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Provenance {
    installation: String,
    installation_sha256: String,
    package: String,
    package_sha256: String,
    documentation: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    runtime_path: String,
    version: String,
    source_sha256: String,
    layer: Value,
    consumers: Vec<Consumer>,
    package_sha256: String,
    sha256: String,
    original_sha256: String,
    frame_count: u32,
    historical_upload_identity_proven: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Consumer {
    visual: String,
    action: String,
    runtime_path: String,
    manifest_image_ref: String,
    manifest_source_sha256: String,
    canonical_identity_proven: bool,
    canonical_chr_sha256: String,
    canonical_image_ref: String,
    canonical_source_sha256: String,
    canonical_archive: String,
    canonical_image_bytes: u64,
    reference_matches: bool,
    source_matches: bool,
    status: String,
}

fn require(condition: bool, message: &str) -> Result<(), String> {
    condition.then_some(()).ok_or_else(|| message.to_owned())
}

fn digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

fn load_receipt(text: &str) -> Result<Receipt, String> {
    let receipt: Receipt =
        serde_json::from_str(text).map_err(|error| format!("invalid reviewed receipt: {error}"))?;
    require(
        receipt.format == "xlqy-reviewed-source123-overlay" && receipt.schema_version == 1,
        "unsupported reviewed receipt format/version",
    )?;
    let provenance = &receipt.provenance;
    require(
        provenance.installation == ".artifacts/game-enemy-animal123-v1-20260908/installation.json"
            && provenance.installation_sha256 == INSTALLATION_SHA
            && provenance.package == ".artifacts/enemy-animal123-v1-packed-20260908/package.json"
            && provenance.package_sha256 == PACKAGE_SHA
            && provenance.documentation == "docs/animal123-v1-completion-2026-09-08.md",
        "unreviewed installation/package provenance",
    )?;
    let mut actions = BTreeSet::new();
    let mut paths = BTreeSet::new();
    for row in &receipt.records {
        require(
            row.version == "v1" && row.package_sha256 == PACKAGE_SHA,
            "unreviewed replacement version/package",
        )?;
        require(
            row.consumers.len() == 1,
            "expected one source123 consumer per action",
        )?;
        let consumer = &row.consumers[0];
        let source_action = match consumer.action.as_str() {
            "站立" => "站立",
            "跑步" => "行走",
            "攻击" => "攻击",
            "死亡" => "死亡",
            _ => return Err("unknown source123 action".into()),
        };
        require(
            actions.insert(consumer.action.clone()) && paths.insert(row.runtime_path.clone()),
            "duplicate reviewed action or output path",
        )?;
        require(
            consumer.visual == VISUAL
                && consumer.canonical_chr_sha256 == CHR_SHA
                && consumer.canonical_image_ref == format!("/npc/动物/123{source_action}.img")
                && consumer.manifest_image_ref == format!("\\Npc\\动物\\123{source_action}.Img")
                && consumer.canonical_archive == "npc6.big"
                && consumer.canonical_image_bytes > 0
                && consumer.canonical_identity_proven
                && consumer.reference_matches
                && consumer.source_matches
                && consumer.status == "canonical-source-matches",
            "reviewed record has mismatched source identity",
        )?;
        require(
            digest(&row.source_sha256)
                && digest(&row.sha256)
                && digest(&row.original_sha256)
                && row.sha256 != row.original_sha256
                && consumer.canonical_source_sha256 == row.source_sha256
                && consumer.manifest_source_sha256 == row.source_sha256
                && row.layer["image_digest"].as_str() == Some(row.source_sha256.as_str())
                && row.layer["image_ref"].as_str() == Some(consumer.manifest_image_ref.as_str())
                && row.layer["source_digest"].as_str().is_some_and(digest),
            "reviewed record has mismatched source/output digest",
        )?;
        require(
            consumer.runtime_path == row.runtime_path
                && row.runtime_path.starts_with("enemies/sheets/")
                && row.layer["sheet"].as_str()
                    == Some(format!("/static/{}", row.runtime_path).as_str())
                && row.frame_count == 80
                && row.layer["frame_count"] == 80
                && !row.historical_upload_identity_proven,
            "reviewed record has mismatched consumer/output metadata",
        )?;
    }
    require(actions.len() == 4, "missing reviewed source123 action")?;
    Ok(receipt)
}

fn verify_digests(
    receipt: &Receipt,
    action: &str,
    enemy: &Value,
    pet: &Value,
    enemy_sha: &str,
    pet_sha: &str,
) -> Result<(), String> {
    let row = receipt
        .records
        .iter()
        .find(|row| row.consumers[0].action == action)
        .ok_or_else(|| format!("no reviewed overlay for {action}"))?;
    let layer = row
        .layer
        .as_object()
        .ok_or("reviewed source layer is not an object")?;
    for (field, expected) in layer {
        // Pet sound is additional metadata; every source animation field and
        // the exact per-domain sheet path must retain the reviewed descriptor.
        let expected_pet = if field == "sheet" {
            Value::String(format!(
                "/static/{}",
                row.runtime_path.replacen("enemies/", "pets/", 1)
            ))
        } else {
            expected.clone()
        };
        require(
            enemy.get(field) == Some(expected) && pet.get(field) == Some(&expected_pet),
            &format!("{action}: source descriptor field {field} differs from reviewed receipt"),
        )?;
    }
    require(
        enemy_sha == row.sha256 && pet_sha == row.original_sha256,
        &format!("{action}: unknown rendered pair enemy={enemy_sha}, pet={pet_sha}"),
    )
}

pub(super) fn verify_rendered_pair(
    action: &str,
    enemy: &Value,
    pet: &Value,
    enemy_bytes: &[u8],
    pet_bytes: &[u8],
) -> Result<(), String> {
    // Preserve the original byte-identical source contract. Different bytes
    // require this exact recorded V1/original pair, never a generic V1 bypass.
    if enemy_bytes == pet_bytes {
        return Ok(());
    }
    let receipt = load_receipt(RECEIPT)?;
    verify_digests(
        &receipt,
        action,
        enemy,
        pet,
        &format!("{:x}", Sha256::digest(enemy_bytes)),
        &format!("{:x}", Sha256::digest(pet_bytes)),
    )
}

#[path = "reviewed_source_123_tests.rs"]
mod tests;
