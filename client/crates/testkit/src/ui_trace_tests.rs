use super::*;

fn node(id: &str, rect: LogicalRect) -> UiRenderNode {
    UiRenderNode {
        id: id.into(),
        parent_id: Some("window/inventory".into()),
        kind: UiNodeKind::Slot,
        rect: Some(rect),
        clip_rect: None,
        declared_z: None,
        computed_order: Some(1),
        trace_metadata_present: true,
        visible: true,
        paint: Vec::new(),
        interaction: None,
        components: UiComponentObservation::default(),
    }
}

#[test]
fn reports_field_level_geometry_and_structural_differences() {
    let expected_rect = LogicalRect::from_f32(497.0, 179.0, 36.0, 36.0);
    let contract = UiContract {
        id: "inventory".into(),
        logical_size: [800, 600],
        scope_prefixes: vec!["inventory.".into()],
        reject_unexpected_nodes: true,
        observation_policy: UiObservationPolicy::default(),
        nodes: vec![UiNodeContract::layout(
            "inventory.bag.0",
            ContractProvenance::OriginalClient,
            "window/inventory",
            UiNodeKind::Slot,
            expected_rect,
        )],
    };
    let actual = UiRenderTree {
        logical_size: [800, 600],
        nodes: vec![
            node(
                "inventory.bag.0",
                LogicalRect::from_f32(510.0, 200.0, 42.0, 42.0),
            ),
            node("inventory.summary", expected_rect),
        ],
        coverage: UiTraceCoverage::default(),
    };
    let report = compare_ui_tree(&contract, &actual, 100);
    assert!(!report.passed);
    assert!(report
        .diffs
        .iter()
        .any(|diff| diff.node_id == "inventory.bag.0" && diff.path == "rect"));
    assert!(report.diffs.iter().any(|diff| {
        diff.node_id == "inventory.summary" && diff.kind == UiDiffKind::UnexpectedNode
    }));
}

#[test]
fn permits_subpixel_layout_rounding() {
    let expected = LogicalRect::from_f32(10.0, 20.0, 36.0, 36.0);
    let contract = UiContract {
        id: "rounding".into(),
        logical_size: [800, 600],
        scope_prefixes: vec!["inventory.".into()],
        reject_unexpected_nodes: false,
        observation_policy: UiObservationPolicy::default(),
        nodes: vec![UiNodeContract::layout(
            "inventory.bag.0",
            ContractProvenance::OriginalClient,
            "window/inventory",
            UiNodeKind::Slot,
            expected,
        )],
    };
    let actual = UiRenderTree {
        logical_size: [800, 600],
        nodes: vec![node(
            "inventory.bag.0",
            LogicalRect::from_f32(10.49, 19.51, 36.1, 35.9),
        )],
        coverage: UiTraceCoverage::default(),
    };
    assert!(compare_ui_tree(&contract, &actual, 100).passed);
}

#[test]
fn reports_tree_identity_order_and_missing_trace_metadata() {
    let rect = LogicalRect::from_f32(10.0, 20.0, 36.0, 36.0);
    let mut expected = UiNodeContract::layout(
        "inventory.bag.0",
        ContractProvenance::OriginalClient,
        "window/inventory",
        UiNodeKind::Slot,
        rect,
    );
    expected.computed_order = Some(7);
    let contract = UiContract {
        id: "observer-integrity".into(),
        logical_size: [800, 600],
        scope_prefixes: vec!["inventory.".into()],
        reject_unexpected_nodes: true,
        observation_policy: UiObservationPolicy::default(),
        nodes: vec![expected],
    };
    let mut first = node("inventory.bag.0", rect);
    first.computed_order = Some(2);
    first.trace_metadata_present = false;
    let actual = UiRenderTree {
        logical_size: [1024, 768],
        nodes: vec![first, node("inventory.bag.0", rect)],
        coverage: UiTraceCoverage::default(),
    };

    let report = compare_ui_tree(&contract, &actual, 0);
    for path in [
        "logical_size",
        "semantic_id",
        "computed_order",
        "trace_metadata",
    ] {
        assert!(
            report.diffs.iter().any(|diff| diff.path == path),
            "missing diff for {path}: {:?}",
            report.diffs
        );
    }
}

#[test]
fn reports_individual_paint_fields() {
    let rect = LogicalRect::from_f32(10.0, 20.0, 36.0, 36.0);
    let mut expected = UiNodeContract::layout(
        "inventory.icon",
        ContractProvenance::OriginalManifest,
        "window/inventory",
        UiNodeKind::Image,
        rect,
    );
    expected.paint = Some(vec![UiPaintTrace::Image {
        asset_id: "expected-icon".into(),
        mode: UiImageMode::Exact,
    }]);
    let contract = UiContract {
        id: "paint-fields".into(),
        logical_size: [800, 600],
        scope_prefixes: vec!["inventory.".into()],
        reject_unexpected_nodes: false,
        observation_policy: UiObservationPolicy::default(),
        nodes: vec![expected],
    };
    let mut actual_node = node("inventory.icon", rect);
    actual_node.kind = UiNodeKind::Image;
    actual_node.paint = vec![UiPaintTrace::Image {
        asset_id: "wrong-icon".into(),
        mode: UiImageMode::NineSlice,
    }];
    let actual = UiRenderTree {
        logical_size: [800, 600],
        nodes: vec![actual_node],
        coverage: UiTraceCoverage::default(),
    };

    let report = compare_ui_tree(&contract, &actual, 0);
    assert!(report
        .diffs
        .iter()
        .any(|diff| diff.path == "paint[0].asset_id"));
    assert!(report.diffs.iter().any(|diff| diff.path == "paint[0].mode"));
    assert!(!report.diffs.iter().any(|diff| diff.path == "paint"));
}

#[test]
fn reports_real_component_fields_independently_from_declared_paint() {
    let rect = LogicalRect::from_f32(10.0, 20.0, 36.0, 36.0);
    let mut expected = UiNodeContract::layout(
        "inventory.panel",
        ContractProvenance::OriginalManifest,
        "window/inventory",
        UiNodeKind::Image,
        rect,
    );
    expected.paint = Some(vec![UiPaintTrace::Image {
        asset_id: "panel-inventory".into(),
        mode: UiImageMode::Exact,
    }]);
    expected.components = Some(UiComponentContract {
        display: Some("Flex".into()),
        position_type: Some("Absolute".into()),
        image_present: Some(true),
        image_path_suffix: Some("assets/ui/items/panel-inventory_f000.png".into()),
        image_mode: Some(UiImageMode::Exact),
        image_tint: Some("#ffffffff".into()),
        image_asset_state: Some("Loaded".into()),
        image_decoded_size: Some([309, 376]),
        background_color: Some("#00000000".into()),
        button_present: Some(false),
        focused: Some(false),
        ..UiComponentContract::default()
    });
    let contract = UiContract {
        id: "component-observation".into(),
        logical_size: [800, 600],
        scope_prefixes: vec!["inventory.".into()],
        reject_unexpected_nodes: false,
        observation_policy: UiObservationPolicy::default(),
        nodes: vec![expected],
    };
    let mut actual_node = node("inventory.panel", rect);
    actual_node.kind = UiNodeKind::Image;
    // The semantic declaration is deliberately correct. Only the real
    // component observation is wrong, proving it cannot hide behind metadata.
    actual_node.paint = vec![UiPaintTrace::Image {
        asset_id: "panel-inventory".into(),
        mode: UiImageMode::Exact,
    }];
    actual_node.components = UiComponentObservation {
        node_present: true,
        display: Some("Grid".into()),
        position_type: Some("Relative".into()),
        image_present: true,
        image_path: Some("https://assets/assets/ui/items/wrong.png".into()),
        image_mode: Some(UiImageMode::NineSlice),
        image_tint: Some("#ffffff80".into()),
        image_asset_state: Some("Failed".into()),
        image_decoded_size: Some([410, 440]),
        background_present: true,
        background_color: Some("#102030ff".into()),
        ..UiComponentObservation::default()
    };
    let actual = UiRenderTree {
        logical_size: [800, 600],
        nodes: vec![actual_node],
        coverage: UiTraceCoverage::default(),
    };

    let report = compare_ui_tree(&contract, &actual, 0);
    for path in [
        "components.image_path",
        "components.image_mode",
        "components.image_tint",
        "components.image_asset_state",
        "components.image_decoded_size",
        "components.background_color",
        "components.display",
        "components.position_type",
    ] {
        assert!(
            report.diffs.iter().any(|diff| diff.path == path),
            "missing real-component diff for {path}: {:?}",
            report.diffs
        );
    }
    assert!(!report
        .diffs
        .iter()
        .any(|diff| diff.path.starts_with("paint")));
}

#[test]
fn rejects_ambiguous_contracts() {
    let rect = LogicalRect::from_f32(10.0, 20.0, 36.0, 36.0);
    let repeated = UiNodeContract::layout(
        "outside.node",
        ContractProvenance::OriginalClient,
        "window/inventory",
        UiNodeKind::Slot,
        rect,
    );
    let contract = UiContract {
        id: "invalid".into(),
        logical_size: [800, 600],
        scope_prefixes: vec!["inventory.".into()],
        reject_unexpected_nodes: false,
        observation_policy: UiObservationPolicy::default(),
        nodes: vec![repeated.clone(), repeated],
    };
    let actual = UiRenderTree {
        logical_size: [800, 600],
        nodes: Vec::new(),
        coverage: UiTraceCoverage::default(),
    };

    let report = compare_ui_tree(&contract, &actual, 0);
    assert!(report
        .diffs
        .iter()
        .any(|diff| { diff.path == "node" && diff.kind == UiDiffKind::InvalidContract }));
    assert!(report
        .diffs
        .iter()
        .any(|diff| { diff.path == "scope" && diff.kind == UiDiffKind::InvalidContract }));
}

#[test]
fn coverage_policy_rejects_unexplained_paint_but_not_layout() {
    let contract = UiContract {
        id: "coverage".into(),
        logical_size: [800, 600],
        scope_prefixes: vec!["inventory.".into()],
        reject_unexpected_nodes: false,
        observation_policy: UiObservationPolicy {
            reject_unobserved_paint: true,
            ..UiObservationPolicy::default()
        },
        nodes: Vec::new(),
    };
    let actual = UiRenderTree {
        logical_size: [800, 600],
        nodes: Vec::new(),
        coverage: UiTraceCoverage {
            gaps: vec![UiTraceCoverageGap {
                nearest_semantic_ancestor: Some("inventory.bag".into()),
                layout_nodes: 2,
                paint_nodes: 1,
                interaction_nodes: 0,
            }],
            ..UiTraceCoverage::default()
        },
    };

    let report = compare_ui_tree(&contract, &actual, 0);
    assert_eq!(report.diffs.len(), 1);
    assert_eq!(report.diffs[0].kind, UiDiffKind::UnobservedNode);
    assert_eq!(report.diffs[0].path, "trace_coverage.paint");
}

#[test]
fn coverage_policy_rejects_stable_invalid_ownership_in_scope() {
    let contract = UiContract {
        id: "ownership".into(),
        logical_size: [800, 600],
        scope_prefixes: vec!["inventory.".into()],
        reject_unexpected_nodes: false,
        observation_policy: UiObservationPolicy {
            reject_invalid_ownership: true,
            ..UiObservationPolicy::default()
        },
        nodes: Vec::new(),
    };
    let actual = UiRenderTree {
        logical_size: [800, 600],
        nodes: Vec::new(),
        coverage: UiTraceCoverage {
            ownership_issues: vec![UiTraceOwnershipIssue {
                owner_id: "inventory.sort".into(),
                nearest_semantic_ancestor: Some("inventory.actions".into()),
                role: "label".into(),
                reason: "owner is not the nearest semantic ancestor".into(),
                count: 2,
            }],
            ..UiTraceCoverage::default()
        },
    };

    let report = compare_ui_tree(&contract, &actual, 0);
    assert_eq!(report.diffs.len(), 1);
    assert_eq!(report.diffs[0].kind, UiDiffKind::InvalidOwnership);
    assert_eq!(report.diffs[0].node_id, "inventory.sort");
    assert!(report.diffs[0].actual.contains("2 node(s)"));
}

#[test]
fn declaration_coverage_fails_closed_on_omission_and_unknown_targets() {
    let mut manifest_node = UiNodeContract::layout(
        "inventory.gold-icon",
        ContractProvenance::OriginalManifest,
        "window.Inventory",
        UiNodeKind::Image,
        LogicalRect::from_f32(1.0, 2.0, 16.0, 15.0),
    );
    manifest_node.require_trace_metadata = true;
    let contract = UiContract {
        id: "ledger".into(),
        logical_size: [800, 600],
        scope_prefixes: vec!["inventory.".into()],
        reject_unexpected_nodes: false,
        observation_policy: UiObservationPolicy::default(),
        nodes: vec![manifest_node],
    };
    let declarations = vec![
        UiSourceDeclaration {
            id: "items.icon-gold".into(),
            source: "assets/ui/items/manifest.json".into(),
        },
        UiSourceDeclaration {
            id: "items.button-close".into(),
            source: "assets/ui/items/manifest.json".into(),
        },
    ];
    let decisions = vec![UiDeclarationDecision {
        declaration_id: "items.icon-gold".into(),
        disposition: UiDeclarationDisposition::ContractNodes {
            node_ids: vec!["inventory.missing".into()],
        },
    }];

    let report = compare_declaration_coverage(&declarations, &decisions, &contract);
    assert!(!report.passed);
    for kind in [
        UiDeclarationDiffKind::MissingDecision,
        UiDeclarationDiffKind::MissingContractNode,
        UiDeclarationDiffKind::UnaccountedContractNode,
    ] {
        assert!(report.diffs.iter().any(|diff| diff.kind == kind));
    }
}
