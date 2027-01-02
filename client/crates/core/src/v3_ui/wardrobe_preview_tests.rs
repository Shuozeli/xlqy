use super::*;

fn sample_wardrobe() -> WardrobeUiState {
    WardrobeUiState {
        exclusives: vec![
            WardrobeExclusiveUiView {
                id: "exclusive_hongmeng_gold".into(),
                name: "鸿蒙紫金".into(),
                description: "典藏".into(),
                price_money: 5_000_000,
                aura_tint_id: 11,
                cloth_aura_class: 4,
                owned: false,
            },
            WardrobeExclusiveUiView {
                id: "exclusive_taichu_ice".into(),
                name: "太初玄冰".into(),
                description: "典藏".into(),
                price_money: 8_000_000,
                aura_tint_id: 12,
                cloth_aura_class: 4,
                owned: true,
            },
        ],
        ..Default::default()
    }
}

#[test]
fn pet_transmog_nameplate_distinguishes_default_renamed_and_plain() {
    assert_eq!(pet_transmog_nameplate_tag("齐天大圣", "齐天大圣", ""), None);
    assert_eq!(
        pet_transmog_nameplate_tag("齐天大圣", "齐天大圣", "冬之仙子").as_deref(),
        Some("[幻·冬之仙子]")
    );
    assert_eq!(
        pet_transmog_nameplate_tag("小乖乖", "齐天大圣", "冬之仙子").as_deref(),
        Some("[本体:齐天大圣 · 幻:冬之仙子]")
    );
}

#[test]
fn pet_transmog_target_subline_and_strip_tag_format_dual_identity() {
    assert_eq!(pet_transmog_target_subline("齐天大圣", ""), None);
    assert_eq!(
        pet_transmog_target_subline("齐天大圣", "冬之仙子").as_deref(),
        Some("本体：齐天大圣 · 幻化：冬之仙子")
    );
    assert_eq!(pet_transmog_strip_tag(""), None);
    assert_eq!(
        pet_transmog_strip_tag("冬之仙子").as_deref(),
        Some("幻化：冬之仙子")
    );
}

#[test]
fn preview_draft_accumulates_changes_without_spending_until_confirm() {
    let equipped = sample_wardrobe();
    let mut draft = WardrobePreviewDraft::default();
    draft.sync_from_equipped(&equipped);
    assert!(draft.diff(&equipped).is_empty());
    assert_eq!(draft.confirm_button_label(&equipped), "当前已穿戴");

    // Select cloth & weapon in preview — does not mutate equipped or emit anything yet.
    draft.select_preview_key("cloth:7", &equipped);
    draft.select_preview_key("weapon:hide", &equipped);
    let diff = draft.diff(&equipped);
    assert_eq!(
        diff.actions,
        vec![
            V3ActionRequest::ApplyCosmetic("cloth:7".into()),
            V3ActionRequest::ApplyCosmetic("weapon:hide".into()),
        ]
    );
    assert_eq!(diff.total_cost, equipped.cloth_price + equipped.weapon_price);
    assert!(!diff.has_unlock);
    assert!(draft.confirm_button_label(&equipped).contains("确认应用"));

    // Reset preview clears pending changes cleanly.
    draft.reset_to(&equipped);
    assert!(draft.diff(&equipped).is_empty());
}

#[test]
fn preview_draft_handles_free_reset_mythic_pet_and_exclusives() {
    let mut equipped = sample_wardrobe();
    equipped.cloth_override = 5;
    equipped.pet_skin_override = "冬之仙子".into();

    let mut draft = WardrobePreviewDraft::default();
    draft.sync_from_equipped(&equipped);

    // Free reset to default
    draft.select_preview_key("cloth:0", &equipped);
    let diff = draft.diff(&equipped);
    assert_eq!(diff.total_cost, 0);
    assert_eq!(draft.confirm_button_label(&equipped), "免费恢复默认");

    // Unowned exclusive -> UnlockCosmetic without double-charging aura_tint/cloth_aura
    draft.reset_to(&equipped);
    draft.select_preview_key("exclusive:exclusive_hongmeng_gold", &equipped);
    let diff = draft.diff(&equipped);
    assert!(diff.has_unlock);
    assert_eq!(diff.total_cost, 5_000_000);
    assert_eq!(
        diff.actions,
        vec![V3ActionRequest::UnlockCosmetic(
            "exclusive_hongmeng_gold".into()
        )]
    );
    assert!(draft.confirm_button_label(&equipped).contains("确认解锁并装备"));

    // Owned exclusive -> free ApplyCosmetic
    draft.reset_to(&equipped);
    draft.select_preview_key("exclusive:exclusive_taichu_ice", &equipped);
    let diff = draft.diff(&equipped);
    assert!(!diff.has_unlock);
    assert_eq!(diff.total_cost, 0);
    assert_eq!(
        diff.actions,
        vec![V3ActionRequest::ApplyCosmetic(
            "exclusive:exclusive_taichu_ice".into()
        )]
    );

    // Rotation wraps across all 8 directions.
    draft.direction = 0;
    draft.rotate(-1);
    assert_eq!(draft.direction, 7);
    draft.rotate(1);
    assert_eq!(draft.direction, 0);
}
