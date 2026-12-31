//! FlatBuffers decoders for mounts (gameplay + render), pets, and summons.

use std::collections::BTreeMap;

use anyhow::{anyhow, Result};
use xlqy3_shared::world_tables_fb as fb;

use super::{opt_str, str_vec, verify};
use crate::mount_render::{
    EquipmentLayers, MountRenderCatalogue, MountVisual, RiderAction, RiderVisual, SheetLayer,
    SourceContract as MountRenderContract,
};
use crate::mounts::{MountDefinition, MountFile, SourceContract as MountContract};
use crate::pets::{
    Counts as PetCounts, PetAction, PetCharacter, PetCharacterIdentity, PetDefinition, PetKind,
    SourceCatalogue as PetSourceCatalogue, SourceContract as PetContract, SourceItem as PetSourceItem,
};
use crate::summons::{
    SourceSummonCatalogueFile, SourceSummonLevel, SourceSummonSkill, SourceSummonVisual,
};

pub(crate) fn decode_mounts(bytes: &[u8]) -> Result<MountFile> {
    let root = verify(bytes)?;
    let t = root.mounts().ok_or_else(|| anyhow!("missing mounts"))?;
    let mounts = t
        .mounts()
        .map(|v| {
            v.iter()
                .map(|m| MountDefinition {
                    name: opt_str(m.name()),
                    source_profession: m.source_profession(),
                    profession: opt_str(m.profession()),
                    render_profession: opt_str(m.render_profession()),
                    mount_id: m.mount_id(),
                    level: m.level(),
                    speed_bonus: m.speed_bonus(),
                    item_image: opt_str(m.item_image()),
                    description: opt_str(m.description()),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(MountFile {
        schema_version: t.schema_version(),
        source_contract: MountContract {
            item_kind: t.item_kind(),
            base_speed: t.base_speed(),
            min_speed: t.min_speed(),
            max_speed: t.max_speed(),
            tick_ms: t.tick_ms(),
            mounted_z_offset: t.mounted_z_offset(),
            item_list: opt_str(t.item_list()),
            item_list_sha256: opt_str(t.item_list_sha256()),
        },
        mounts,
    })
}

fn decode_sheet(l: Option<fb::MountSheetLayerTable<'_>>) -> Result<SheetLayer> {
    let l = l.ok_or_else(|| anyhow!("missing MountSheetLayerTable"))?;
    Ok(SheetLayer {
        sheet: opt_str(l.sheet()),
        frame_width: l.frame_width(),
        frame_height: l.frame_height(),
        directions: l.directions(),
        frames_per_direction: l.frames_per_direction(),
        center_x: l.center_x(),
        center_y: l.center_y(),
        first_frame_offset_y_by_direction: l
            .first_frame_offset_y_by_direction()
            .map(|v| v.iter().collect())
            .unwrap_or_default(),
    })
}

fn decode_named_sheets(
    v: Option<flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<fb::NamedMountSheetTable<'_>>>>,
) -> Result<BTreeMap<String, SheetLayer>> {
    let mut map = BTreeMap::new();
    if let Some(vec) = v {
        for entry in vec.iter() {
            map.insert(opt_str(entry.key()), decode_sheet(entry.layer())?);
        }
    }
    Ok(map)
}

pub(crate) fn decode_mount_render(bytes: &[u8]) -> Result<MountRenderCatalogue> {
    let root = verify(bytes)?;
    let t = root.mounts().ok_or_else(|| anyhow!("missing mounts"))?;
    let mut visuals = BTreeMap::new();
    if let Some(vv) = t.visuals() {
        for v in vv.iter() {
            visuals.insert(
                opt_str(v.key()),
                MountVisual {
                    actions: decode_named_sheets(v.actions())?,
                },
            );
        }
    }
    let mut rider_visuals = BTreeMap::new();
    if let Some(rv) = t.rider_visuals() {
        for r in rv.iter() {
            let mut actions = BTreeMap::new();
            if let Some(av) = r.actions() {
                for a in av.iter() {
                    actions.insert(
                        opt_str(a.action_name()),
                        RiderAction {
                            clothes: decode_sheet(a.clothes())?,
                            weapon: decode_sheet(a.weapon())?,
                            equipment_layers: EquipmentLayers {
                                clothes: decode_named_sheets(a.equip_clothes())?,
                                weapon: decode_named_sheets(a.equip_weapon())?,
                            },
                        },
                    );
                }
            }
            rider_visuals.insert(opt_str(r.key()), RiderVisual { actions });
        }
    }
    let mut layer_orders = BTreeMap::new();
    if let Some(lo) = t.layer_orders() {
        for e in lo.iter() {
            layer_orders.insert(opt_str(e.key()), str_vec(e.orders()));
        }
    }
    Ok(MountRenderCatalogue {
        schema_version: u32::from(t.schema_version()),
        source_contract: MountRenderContract {
            mounted_z_offset: u32::from(t.mounted_z_offset()),
        },
        visuals,
        rider_visuals,
        layer_orders,
    })
}

pub(crate) fn decode_pets(bytes: &[u8]) -> Result<PetSourceCatalogue> {
    let root = verify(bytes)?;
    let t = root.pets().ok_or_else(|| anyhow!("missing pets"))?;
    let pets = t
        .pets()
        .map(|v| {
            v.iter()
                .map(|p| {
                    let identity = p.has_identity().then(|| PetCharacterIdentity {
                        speed: p.identity_speed(),
                        behavior: p.identity_behavior(),
                        flying: p.identity_flying(),
                    });
                    let actions = p.has_actions().then(|| {
                        p.actions()
                            .map(|av| {
                                av.iter()
                                    .map(|a| PetAction {
                                        action: opt_str(a.action()),
                                        status: opt_str(a.status()),
                                        source: a.has_source().then(|| opt_str(a.source())),
                                        source_sha256: a
                                            .has_source_sha256()
                                            .then(|| opt_str(a.source_sha256())),
                                    })
                                    .collect()
                            })
                            .unwrap_or_default()
                    });
                    PetDefinition {
                        id: opt_str(p.id()),
                        name: opt_str(p.name()),
                        source_order: p.source_order() as usize,
                        source_item: PetSourceItem {
                            catalogue_sha256: opt_str(p.catalogue_sha256()),
                            server_line: p.server_line() as usize,
                            client_line: p.client_line() as usize,
                            kind: PetKind {
                                source_id: p.kind_source_id(),
                            },
                            equip_id: p.equip_id(),
                            image_base: opt_str(p.image_base()),
                            visual_asset_id: opt_str(p.visual_asset_id()),
                        },
                        classification: opt_str(p.classification()),
                        character: PetCharacter {
                            status: opt_str(p.char_status()),
                            virtual_path: p
                                .has_char_virtual_path()
                                .then(|| opt_str(p.char_virtual_path())),
                            source: p.has_char_source().then(|| opt_str(p.char_source())),
                            source_sha256: p
                                .has_char_source_sha256()
                                .then(|| opt_str(p.char_source_sha256())),
                            identity,
                            actions,
                        },
                        unresolved_reasons: str_vec(p.unresolved_reasons()),
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(PetSourceCatalogue {
        schema_version: t.schema_version(),
        source_contract: PetContract {
            selected_build: opt_str(t.selected_build()),
            item_catalogue: opt_str(t.item_catalogue()),
            item_catalogue_sha256: opt_str(t.item_catalogue_sha256()),
            pet_kind: t.pet_kind(),
            client_chr_rule: opt_str(t.client_chr_rule()),
            client_chr_rule_source: opt_str(t.client_chr_rule_source()),
            archive_order: str_vec(t.archive_order()),
            action_archive_order: str_vec(t.action_archive_order()),
        },
        counts: PetCounts {
            pet_image_items: t.count_pet_image_items() as usize,
            true_pet_items: t.count_true_pet_items() as usize,
            non_pet_image_items: t.count_non_pet_image_items() as usize,
            resolved_characters: t.count_resolved_characters() as usize,
            unresolved_characters: t.count_unresolved_characters() as usize,
        },
        pets,
    })
}

pub(crate) fn decode_summons(bytes: &[u8]) -> Result<SourceSummonCatalogueFile> {
    let root = verify(bytes)?;
    let t = root.summons().ok_or_else(|| anyhow!("missing summons"))?;
    let skills = t
        .skills()
        .map(|v| {
            v.iter()
                .map(|s| SourceSummonSkill {
                    skill_path: opt_str(s.skill_path()),
                    normalized_skill_path: opt_str(s.normalized_skill_path()),
                    source_path: opt_str(s.source_path()),
                    source_sha256: opt_str(s.source_sha256()),
                    name: opt_str(s.name()),
                    function: s.function_code(),
                    max_level: s.max_level(),
                    levels: s
                        .levels()
                        .map(|lv| {
                            lv.iter()
                                .map(|l| SourceSummonLevel {
                                    level: l.level(),
                                    accuracy: l.accuracy(),
                                    dodge: l.dodge(),
                                    life: l.life(),
                                    physical_attack: l.physical_attack(),
                                    physical_defense: l.physical_defense(),
                                    magic_attack: l.magic_attack(),
                                    magic_defense: l.magic_defense(),
                                    fire_attack: l.fire_attack(),
                                    fire_defense: l.fire_defense(),
                                    lightning_attack: l.lightning_attack(),
                                    lightning_defense: l.lightning_defense(),
                                    ice_attack: l.ice_attack(),
                                    ice_defense: l.ice_defense(),
                                    poison_attack: l.poison_attack(),
                                    poison_defense: l.poison_defense(),
                                    range: l.range(),
                                    speed: l.speed(),
                                    element: l.element(),
                                    summon_index: l.summon_index(),
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default();
    let visuals = t
        .visuals()
        .map(|v| {
            v.iter()
                .map(|vis| SourceSummonVisual {
                    index: vis.index(),
                    chr_file: opt_str(vis.chr_file()),
                    source_path: opt_str(vis.source_path()),
                    source_sha256: opt_str(vis.source_sha256()),
                    source_valid_character_ini: vis.source_valid_character_ini(),
                    no_draw: vis.no_draw(),
                    display_name: opt_str(vis.display_name()),
                    directions: vis.directions(),
                    behavior: vis.behavior(),
                    speed: vis.speed(),
                    flying: vis.flying(),
                    magic_count: vis.magic_count(),
                    magic_level: vis.magic_level(),
                    magic_interval: vis.magic_interval(),
                    magic_files: str_vec(vis.magic_files()),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(SourceSummonCatalogueFile {
        schema_version: t.schema_version(),
        skills,
        visuals,
    })
}
