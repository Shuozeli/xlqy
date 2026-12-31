//! Compiler for `pets/catalogue.json`.

use crate::common::{str_vec, InputLoader};
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::{ensure, Result};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct PetContractJson {
    selected_build: String,
    item_catalogue: String,
    item_catalogue_sha256: String,
    pet_kind: u8,
    client_chr_rule: String,
    client_chr_rule_source: String,
    archive_order: Vec<String>,
    action_archive_order: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct PetCountsJson {
    pet_image_items: u32,
    true_pet_items: u32,
    non_pet_image_items: u32,
    resolved_characters: u32,
    unresolved_characters: u32,
}

#[derive(Debug, Deserialize)]
struct PetKindJson {
    source_id: u8,
}

#[derive(Debug, Deserialize)]
struct PetSourceItemJson {
    catalogue_sha256: String,
    server_line: u32,
    client_line: u32,
    kind: PetKindJson,
    equip_id: i32,
    image_base: String,
    visual_asset_id: String,
}

#[derive(Debug, Deserialize)]
struct PetActionJson {
    action: String,
    status: String,
    source: Option<String>,
    source_sha256: Option<String>,
}

#[derive(Debug, Deserialize)]
struct PetIdentityJson {
    speed: u8,
    behavior: u8,
    #[serde(default)]
    flying: bool,
}

#[derive(Debug, Deserialize)]
struct PetCharJson {
    status: String,
    virtual_path: Option<String>,
    source: Option<String>,
    source_sha256: Option<String>,
    identity: Option<PetIdentityJson>,
    actions: Option<Vec<PetActionJson>>,
}

#[derive(Debug, Deserialize)]
struct PetDefJson {
    id: String,
    name: String,
    source_order: u32,
    source_item: PetSourceItemJson,
    classification: String,
    character: PetCharJson,
    unresolved_reasons: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct PetsFileJson {
    schema_version: u8,
    source_contract: PetContractJson,
    counts: PetCountsJson,
    pets: Vec<PetDefJson>,
}

pub fn compile_pets<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::PetCatalogueTable<'a>>> {
    let src: PetsFileJson = loader.read_json("pets/catalogue.json")?;
    ensure!(src.schema_version == 1, "unsupported pets schema_version");

    let pet_offs: Vec<_> = src
        .pets
        .iter()
        .map(|p| {
            let id = Some(b.create_string(&p.id));
            let name = Some(b.create_string(&p.name));
            let catalogue_sha256 = Some(b.create_string(&p.source_item.catalogue_sha256));
            let image_base = Some(b.create_string(&p.source_item.image_base));
            let visual_asset_id = Some(b.create_string(&p.source_item.visual_asset_id));
            let classification = Some(b.create_string(&p.classification));
            let char_status = Some(b.create_string(&p.character.status));
            let char_virtual_path = p.character.virtual_path.as_deref().map(|s| b.create_string(s));
            let char_source = p.character.source.as_deref().map(|s| b.create_string(s));
            let char_source_sha256 = p
                .character
                .source_sha256
                .as_deref()
                .map(|s| b.create_string(s));
            let actions_vec = p.character.actions.as_ref().map(|acts| {
                let offs: Vec<_> = acts
                    .iter()
                    .map(|a| {
                        let action = Some(b.create_string(&a.action));
                        let status = Some(b.create_string(&a.status));
                        let source = a.source.as_deref().map(|s| b.create_string(s));
                        let source_sha256 = a.source_sha256.as_deref().map(|s| b.create_string(s));
                        fb::PetActionTable::create(
                            b,
                            &fb::PetActionTableArgs {
                                action,
                                status,
                                source,
                                has_source: a.source.is_some(),
                                source_sha256,
                                has_source_sha256: a.source_sha256.is_some(),
                            },
                        )
                    })
                    .collect();
                b.create_vector(&offs)
            });
            let unresolved_reasons = Some(str_vec(b, &p.unresolved_reasons));
            let (has_identity, id_speed, id_behavior, id_flying) = match &p.character.identity {
                Some(i) => (true, i.speed, i.behavior, i.flying),
                None => (false, 0, 0, false),
            };
            fb::PetDefinitionTable::create(
                b,
                &fb::PetDefinitionTableArgs {
                    id,
                    name,
                    source_order: p.source_order,
                    catalogue_sha256,
                    server_line: p.source_item.server_line,
                    client_line: p.source_item.client_line,
                    kind_source_id: p.source_item.kind.source_id,
                    equip_id: p.source_item.equip_id,
                    image_base,
                    visual_asset_id,
                    classification,
                    char_status,
                    char_virtual_path,
                    has_char_virtual_path: p.character.virtual_path.is_some(),
                    char_source,
                    has_char_source: p.character.source.is_some(),
                    char_source_sha256,
                    has_char_source_sha256: p.character.source_sha256.is_some(),
                    has_identity,
                    identity_speed: id_speed,
                    identity_behavior: id_behavior,
                    identity_flying: id_flying,
                    has_actions: p.character.actions.is_some(),
                    actions: actions_vec,
                    unresolved_reasons,
                },
            )
        })
        .collect();

    let c = &src.source_contract;
    let selected_build = Some(b.create_string(&c.selected_build));
    let item_catalogue = Some(b.create_string(&c.item_catalogue));
    let item_catalogue_sha256 = Some(b.create_string(&c.item_catalogue_sha256));
    let client_chr_rule = Some(b.create_string(&c.client_chr_rule));
    let client_chr_rule_source = Some(b.create_string(&c.client_chr_rule_source));
    let archive_order = Some(str_vec(b, &c.archive_order));
    let action_archive_order = Some(str_vec(b, &c.action_archive_order));
    let pets = Some(b.create_vector(&pet_offs));
    Ok(fb::PetCatalogueTable::create(
        b,
        &fb::PetCatalogueTableArgs {
            schema_version: src.schema_version,
            selected_build,
            item_catalogue,
            item_catalogue_sha256,
            pet_kind: c.pet_kind,
            client_chr_rule,
            client_chr_rule_source,
            archive_order,
            action_archive_order,
            count_pet_image_items: src.counts.pet_image_items,
            count_true_pet_items: src.counts.true_pet_items,
            count_non_pet_image_items: src.counts.non_pet_image_items,
            count_resolved_characters: src.counts.resolved_characters,
            count_unresolved_characters: src.counts.unresolved_characters,
            pets,
        },
    ))
}

