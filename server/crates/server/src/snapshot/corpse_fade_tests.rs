#![cfg(test)]
//! Source CHR `[衣服] 死亡=` / `[Init] 尸体=` reach the typed sprite descriptor.
use super::desc_from_visual;

fn npc_manifest() -> Option<(std::path::PathBuf, serde_json::Value)> {
    let assets = crate::map_transport::test_assets::optional_assets()?;
    let manifest =
        serde_json::from_slice(&std::fs::read(assets.join("npcs/manifest.json")).unwrap()).unwrap();
    Some((assets, manifest))
}

#[test]
fn every_elemental_chest_descriptor_carries_its_opened_death_frame_and_fades() {
    // Arrange
    let Some((assets, manifest)) = npc_manifest() else {
        return;
    };
    for (chr, opened) in [
        ("/Char/地图/资源/宝箱/物品/006.chr", "037_2"),
        ("/Char/地图/资源/宝箱/物品/007.chr", "035_2"),
        ("/Char/地图/资源/宝箱/物品/008.chr", "033_2"),
        ("/Char/地图/资源/宝箱/物品/009.chr", "031_2"),
        ("/Char/地图/资源/宝箱/物品/010.chr", "039_2"),
    ] {
        let visual = &manifest["visuals"][chr];

        // Act
        let desc = desc_from_visual(&assets, visual, 160).expect("chest descriptor");

        // Assert
        let death = desc
            .actions
            .iter()
            .find(|action| action.name == "死亡")
            .unwrap_or_else(|| panic!("{chr} lacks the source 死亡 action"));
        assert!(desc.corpse_fades, "{chr} is 尸体=0");
        assert_ne!(
            death.id, desc.id,
            "{chr} opened lid must not reuse the closed sheet"
        );
        assert_eq!((death.frames, death.dirs), (1, 1));
        assert!(visual["actions"]["死亡"]["image_ref"]
            .as_str()
            .unwrap()
            .contains(opened));
    }
}

#[test]
fn ordinary_npcs_keep_the_source_default_persistent_corpse() {
    // Arrange: `尸体` defaults to 1 in KmNpc::Load.
    let Some((assets, manifest)) = npc_manifest() else {
        return;
    };
    let visual = &manifest["visuals"]["/Char/地图/资源/矿石/001.chr"];

    // Act
    let desc = desc_from_visual(&assets, visual, 160).expect("mine descriptor");

    // Assert
    assert!(!desc.corpse_fades);
    assert!(desc.actions.is_empty());
}
