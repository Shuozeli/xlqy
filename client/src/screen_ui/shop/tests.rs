use super::*;
use xlqy_core::{ItemDef, ShopEntry, ShopSnap, UiModel, WorldSnapshot};

#[test]
fn shop_image_trace_reports_actual_texture_failure_not_just_a_nonempty_icon_id() {
    // Arrange: no image loader installed in this isolated egui context.
    let context = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let world = WorldSnapshot {
        item_defs: vec![ItemDef {
            definition_id: "item/test-image".into(),
            visual_asset_id: "visual/test-image".into(),
            ..Default::default()
        }].into(),
        shop: Some(ShopSnap {
            items: vec![ShopEntry {
                item_id: "item/test-image".into(),
                hud_x: 7,
                hud_y: 40,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let shop = xlqy_core::project_shop(&UiModel::default(), &world).unwrap();
    let assets = ScreenAssets::default();
    let mut trace = UiRenderTree::default();
    let mut events = Vec::new();
    let mut interactive = Vec::new();
    // Act
    let _ = context.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            ..Default::default()
        },
        |ui| {
            let mut frame = ScreenFrame::new(plane, &mut interactive, &mut events, &mut trace);
            super::view::draw(ui, &mut frame, &assets, &shop);
        },
    );
    // Assert
    let icon = trace
        .nodes
        .iter()
        .find(|node| node.id == "shop.item.item/test-image.icon")
        .unwrap();
    assert!(icon.components.image_present);
    assert_eq!(icon.components.image_asset_state.as_deref(), Some("Failed"));
    assert!(icon
        .components
        .image_path
        .as_ref()
        .is_some_and(|path| path.contains("test-image")));
}

#[test]
fn off_grid_source_item_is_drawn_and_clickable_at_its_declared_position() {
    // Arrange: original miscellaneous shop has egg at y=77 and answer paper at y=110.
    let context = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let world = WorldSnapshot {
        item_defs: vec![ItemDef {
            definition_id: "item/paper".into(),
            visual_asset_id: "visual/paper".into(),
            ..Default::default()
        }].into(),
        shop: Some(ShopSnap {
            shop_id: "normal/杭州城/杂货".into(),
            items: vec![ShopEntry {
                item_id: "item/paper".into(),
                item_name: "答题纸".into(),
                hud_x: 7,
                hud_y: 110,
                available: true,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let shop = xlqy_core::project_shop(&UiModel::default(), &world).unwrap();
    let render = |input: Vec<egui::Event>| {
        let mut trace = UiRenderTree::default();
        let mut events = Vec::new();
        let _ = context.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events: input,
                ..Default::default()
            },
            |ui| {
                let mut interactive = Vec::new();
                let mut frame = ScreenFrame::new(plane, &mut interactive, &mut events, &mut trace);
                super::view::draw(ui, &mut frame, &ScreenAssets::default(), &shop);
            },
        );
        (trace, events)
    };
    let point = egui::pos2(24.0, 145.0); // inside the source (7, 18+110) item, not a snapped row.
    render(Vec::new());
    render(vec![egui::Event::PointerMoved(point)]);
    // Act
    let mut events = Vec::new();
    let mut trace = UiRenderTree::default();
    for pressed in [true, false] {
        let result = render(vec![egui::Event::PointerButton {
            pos: point,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        }]);
        trace = result.0;
        events.extend(result.1);
    }
    // Assert: every declared item gets its own identity; no floor-division slot alias.
    let icon = trace
        .nodes
        .iter()
        .find(|node| node.id == "shop.item.item/paper.icon")
        .expect("off-grid item must render");
    let rect = icon.rect.as_ref().unwrap();
    assert_eq!((rect.x, rect.y), (800, 12900));
    assert!(
        matches!(events.as_slice(), [xlqy_core::UiEvent::ShopBuyRequested { item_name, .. }] if item_name == "答题纸")
    );
}

fn render_trace(shop: &xlqy_core::ShopView) -> UiRenderTree {
    let context = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let mut trace = UiRenderTree::default();
    let mut events = Vec::new();
    let mut interactive = Vec::new();
    let _ = context.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            ..Default::default()
        },
        |ui| {
            let mut frame = ScreenFrame::new(plane, &mut interactive, &mut events, &mut trace);
            super::view::draw(ui, &mut frame, &ScreenAssets::default(), shop);
        },
    );
    trace
}

#[test]
fn cash_shop_draws_the_remaining_item_gold_like_item_shop_gold_num() {
    // Arrange: Classic 藏珍阁 (`KmItemShop`) returns in XLQY 3.0 settled strictly in
    // pure 「钱」 (`world.char.gold`), never 元宝 (`item_gold`).
    let mut world = WorldSnapshot {
        item_gold: 999_999,
        shop: Some(ShopSnap {
            shop_id: "cash/藏珍阁/其他".into(),
            kind: xlqy_core::ShopKind::Cash,
            ..Default::default()
        }),
        ..Default::default()
    };
    world.char.gold = 100_000;
    let shop = xlqy_core::project_shop(&UiModel::default(), &world).unwrap();

    // Act
    let trace = render_trace(&shop);

    // Assert: Classic 藏珍阁 bottom readout displays `10万 钱` from `world.char.gold`.
    for id in [
        "shop.cash.item-gold",
        "shop.cash.gold-panel",
        "shop.cash.gold-icon",
    ] {
        assert!(
            trace.nodes.iter().any(|node| node.id == id),
            "XLQY 3.0 classic 藏珍阁 must draw {id}"
        );
    }
    let money_node = trace
        .nodes
        .iter()
        .find(|n| n.id == "shop.cash.item-gold")
        .expect("shop.cash.item-gold node");
    let rendered = money_node
        .paint
        .iter()
        .find_map(|p| match p {
            xlqy_testkit::UiPaintTrace::Text { value, .. } => Some(value.as_str()),
            _ => None,
        })
        .unwrap_or("");
    assert_eq!(rendered, "100,000");
    assert!(
        !trace.nodes.iter().any(|node| node.id == "shop.identify"),
        "KmItemShop has no identify/repair buttons"
    );
}

#[test]
fn npc_shop_keeps_its_service_buttons_and_no_item_gold() {
    // Arrange
    let world = WorldSnapshot {
        item_gold: 100_000,
        shop: Some(ShopSnap {
            kind: xlqy_core::ShopKind::Normal,
            ..Default::default()
        }),
        ..Default::default()
    };
    let shop = xlqy_core::project_shop(&UiModel::default(), &world).unwrap();

    // Act
    let trace = render_trace(&shop);

    // Assert
    assert!(trace.nodes.iter().any(|node| node.id == "shop.identify"));
    assert!(!trace.nodes.iter().any(|node| node.id == "shop.cash.item-gold"));
}

#[test]
fn hovering_a_shelf_item_paints_the_source_hint_like_shop_onmousemove() {
    // Arrange: KmShop::OnMouseMove sets m_HintItem and KmShop::Draw paints
    // DrawHint (Shop.cpp:182 and Shop.cpp:123). The shelf entry resolves to a
    // unique definition, so the hint carries that item's real attributes.
    let context = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let world = WorldSnapshot {
        item_defs: vec![ItemDef {
            definition_id: "item/hint".into(),
            name: "暗龙冠".into(),
            visual_asset_id: "visual/hint".into(),
            kind: xlqy_core::ItemKind::Hat,
            ..Default::default()
        }].into(),
        shop: Some(ShopSnap {
            items: vec![ShopEntry {
                item_id: "item/hint".into(),
                item_name: "暗龙冠".into(),
                unit_price: 8_000,
                currency: xlqy_core::ShopCurrency::Gold,
                hud_x: 7,
                hud_y: 40,
                available: true,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let shop = xlqy_core::project_shop(&UiModel::default(), &world).unwrap();
    let render = |input: Vec<egui::Event>| {
        let mut trace = UiRenderTree::default();
        let mut events = Vec::new();
        let _ = context.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events: input,
                ..Default::default()
            },
            |ui| {
                let mut interactive = Vec::new();
                let mut frame = ScreenFrame::new(plane, &mut interactive, &mut events, &mut trace);
                super::view::draw(ui, &mut frame, &ScreenAssets::default(), &shop);
            },
        );
        trace
    };
    let point = egui::pos2(24.0, 75.0); // inside the source (7, 18+40) shelf slot.

    // Act
    let away = render(Vec::new());
    let over = render(vec![egui::Event::PointerMoved(point)]);

    // Assert
    assert!(
        !away.nodes.iter().any(|node| node.id == "shop.tooltip"),
        "hint must not paint while the pointer is off every shelf slot"
    );
    assert!(
        over.nodes.iter().any(|node| node.id == "shop.tooltip"),
        "hovering a shelf item must paint the original hint"
    );
    assert!(
        over.nodes
            .iter()
            .any(|node| node.id.starts_with("shop.tooltip.line.")
                && node
                    .components
                    .text_value
                    .as_deref()
                    .is_some_and(|text| text.contains("暗龙冠"))),
        "the hint must name the hovered item: {:?}",
        over.nodes
            .iter()
            .filter(|node| node.id.starts_with("shop.tooltip"))
            .map(|node| (&node.id, &node.components.text_value))
            .collect::<Vec<_>>()
    );
    assert!(
        over.nodes
            .iter()
            .any(|node| node.id.starts_with("shop.tooltip.line.")
                && node.components.text_value.as_deref() == Some("买入价格 8000")),
        "the hint must show the shelf item's authoritative price: {:?}",
        over.nodes
            .iter()
            .filter(|node| node.id.starts_with("shop.tooltip"))
            .map(|node| (&node.id, &node.components.text_value))
            .collect::<Vec<_>>()
    );
}

#[test]
fn hovering_a_cash_shop_item_displays_its_ingot_price() {
    let context = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let world = WorldSnapshot {
        item_gold: 500,
        item_defs: vec![ItemDef {
            definition_id: "item/pill".into(),
            name: "元神丹".into(),
            visual_asset_id: "visual/pill".into(),
            kind: xlqy_core::ItemKind::Obj,
            ..Default::default()
        }]
        .into(),
        shop: Some(ShopSnap {
            shop_id: "cash/藏珍阁/常用".into(),
            kind: xlqy_core::ShopKind::Cash,
            items: vec![ShopEntry {
                item_id: "item/pill".into(),
                item_name: "元神丹".into(),
                unit_price: 100,
                currency: xlqy_core::ShopCurrency::ItemGold,
                hud_x: 7,
                hud_y: 40,
                available: true,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let shop = xlqy_core::project_shop(&UiModel::default(), &world).unwrap();
    let point = egui::pos2(24.0, 75.0);
    let mut trace = UiRenderTree::default();
    let mut events = Vec::new();
    let _ = context.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            events: vec![egui::Event::PointerMoved(point)],
            ..Default::default()
        },
        |ui| {
            let mut interactive = Vec::new();
            let mut frame = ScreenFrame::new(plane, &mut interactive, &mut events, &mut trace);
            super::view::draw(ui, &mut frame, &ScreenAssets::default(), &shop);
        },
    );
    assert!(
        trace.nodes.iter().any(|node| {
            node.id.starts_with("shop.tooltip.line.")
                && node.components.text_value.as_deref() == Some("买入价格 100元宝")
        }),
        "cash shop hint must show ingot price: {:?}",
        trace
            .nodes
            .iter()
            .filter(|node| node.id.starts_with("shop.tooltip"))
            .map(|node| (&node.id, &node.components.text_value))
            .collect::<Vec<_>>()
    );
}

struct LocalAssetsBytesLoader {
    assets_root: std::path::PathBuf,
}

impl egui::load::BytesLoader for LocalAssetsBytesLoader {
    fn id(&self) -> &str {
        "shop_tests::LocalAssetsBytesLoader"
    }

    fn load(&self, _ctx: &egui::Context, uri: &str) -> egui::load::BytesLoadResult {
        let Some(rel) = uri
            .strip_prefix("xlqy://static/assets/")
            .or_else(|| uri.strip_prefix("/assets/"))
            .or_else(|| uri.strip_prefix("assets/"))
        else {
            return Err(egui::load::LoadError::NotSupported);
        };
        let bytes = std::fs::read(self.assets_root.join(rel))
            .map_err(|err| egui::load::LoadError::Loading(err.to_string()))?;
        Ok(egui::load::BytesPoll::Ready {
            size: None,
            bytes: egui::load::Bytes::Shared(bytes.into()),
            mime: Some("image/png".into()),
        })
    }

    fn forget(&self, _uri: &str) {}
    fn forget_all(&self) {}
    fn byte_size(&self) -> usize {
        0
    }
}

/// Review-evidence PNG exporter for the shop price tooltip fix (normal NPC shop,
/// 藏珍阁 cash shop, and English locale). Runs only when `XLQY_EXPORT_SHOP_PNG_DIR`
/// is set; semantic tests above remain the test oracle.
#[test]
fn export_shop_price_review_snapshots() {
    let Ok(out_dir) = std::env::var("XLQY_EXPORT_SHOP_PNG_DIR") else {
        return;
    };
    let out = std::path::PathBuf::from(out_dir);
    std::fs::create_dir_all(&out).expect("create shop snapshot dir");

    let assets_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
    let make_renderer = || {
        let renderer = crate::screen_ui::activity_hub::snapshot_tests::EguiSoftwareRenderer::new();
        egui_extras::install_image_loaders(&renderer.ctx);
        renderer.ctx.add_bytes_loader(std::sync::Arc::new(LocalAssetsBytesLoader {
            assets_root: assets_root.clone(),
        }));
        renderer
    };

    let normal_world = WorldSnapshot {
        item_defs: vec![
            ItemDef {
                definition_id: "item/shop/helm".into(),
                name: "暗龙冠".into(),
                visual_asset_id: "item-visual/00175d637f51077e".into(),
                kind: xlqy_core::ItemKind::Hat,
                req: xlqy_core::ItemReq {
                    level: 30,
                    ..Default::default()
                },
                description: "精铁锻造的护首头冠，可有效抵御物理伤害。".into(),
                ..Default::default()
            },
            ItemDef {
                definition_id: "item/shop/blade".into(),
                name: "玄铁刀".into(),
                visual_asset_id: "item-visual/00214348f84c64cb".into(),
                kind: xlqy_core::ItemKind::Weapon,
                ..Default::default()
            },
            ItemDef {
                definition_id: "item/shop/ore".into(),
                name: "铁矿".into(),
                visual_asset_id: "item-visual/004a8858f59c9a8c".into(),
                kind: xlqy_core::ItemKind::Material,
                ..Default::default()
            },
        ]
        .into(),
        shop: Some(ShopSnap {
            shop_id: "normal/杭州城/铁匠".into(),
            kind: xlqy_core::ShopKind::Normal,
            items: vec![
                ShopEntry {
                    item_id: "item/shop/helm".into(),
                    item_name: "暗龙冠".into(),
                    unit_price: 8_000,
                    currency: xlqy_core::ShopCurrency::Gold,
                    hud_x: 7,
                    hud_y: 40,
                    available: true,
                    ..Default::default()
                },
                ShopEntry {
                    item_id: "item/shop/blade".into(),
                    item_name: "玄铁刀".into(),
                    unit_price: 12_500,
                    currency: xlqy_core::ShopCurrency::Gold,
                    hud_x: 44,
                    hud_y: 40,
                    available: true,
                    ..Default::default()
                },
                ShopEntry {
                    item_id: "item/shop/ore".into(),
                    item_name: "铁矿".into(),
                    unit_price: 30,
                    currency: xlqy_core::ShopCurrency::Gold,
                    hud_x: 81,
                    hud_y: 40,
                    available: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
        ..Default::default()
    };

    let cash_world = WorldSnapshot {
        item_gold: 12_800,
        item_defs: vec![
            ItemDef {
                definition_id: "item/cash/pill".into(),
                name: "元神丹".into(),
                visual_asset_id: "item-visual/00ddaa47dcbc9f9e".into(),
                kind: xlqy_core::ItemKind::Obj,
                description: "使用后立刻获得大量元神，助益修仙进阶。".into(),
                ..Default::default()
            },
            ItemDef {
                definition_id: "item/cash/gem".into(),
                name: "强化宝石".into(),
                visual_asset_id: "item-visual/011123b8c9732a9a".into(),
                kind: xlqy_core::ItemKind::Gem,
                ..Default::default()
            },
            ItemDef {
                definition_id: "item/cash/fly".into(),
                name: "一次飞升丹".into(),
                visual_asset_id: "item-visual/01135529c206e66f".into(),
                kind: xlqy_core::ItemKind::Obj,
                ..Default::default()
            },
        ]
        .into(),
        shop: Some(ShopSnap {
            shop_id: "cash/藏珍阁/常用".into(),
            kind: xlqy_core::ShopKind::Cash,
            items: vec![
                ShopEntry {
                    item_id: "item/cash/pill".into(),
                    item_name: "元神丹".into(),
                    unit_price: 100,
                    currency: xlqy_core::ShopCurrency::ItemGold,
                    hud_x: 7,
                    hud_y: 40,
                    available: true,
                    ..Default::default()
                },
                ShopEntry {
                    item_id: "item/cash/gem".into(),
                    item_name: "强化宝石".into(),
                    unit_price: 20,
                    currency: xlqy_core::ShopCurrency::ItemGold,
                    hud_x: 44,
                    hud_y: 40,
                    available: true,
                    ..Default::default()
                },
                ShopEntry {
                    item_id: "item/cash/fly".into(),
                    item_name: "一次飞升丹".into(),
                    unit_price: 1_000,
                    currency: xlqy_core::ShopCurrency::ItemGold,
                    hud_x: 81,
                    hud_y: 40,
                    available: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
        ..Default::default()
    };

    let render_shop_png = |filename: &str, world: &WorldSnapshot, locale: xlqy_core::i18n::Locale| {
        let mut renderer = make_renderer();
        let assets = ScreenAssets::default();
        let shop = xlqy_core::project_shop(&UiModel::default(), world).unwrap();
        let point = egui::pos2(24.0, 75.0);
        let mut fb = Vec::new();
        xlqy_core::i18n::with_ui_locale(locale, || {
            for _ in 0..3 {
                let (frame_buf, _, _) = renderer.render_frame(
                    vec![egui::Event::PointerMoved(point)],
                    Some((point, false)),
                    |ctx, plane, ev, tr| {
                        egui::Area::new("xlqy.shop.snapshot".into())
                            .fixed_pos(plane.origin)
                            .show(ctx, |ui| {
                                ui.set_min_size(plane.rect.size());
                                let mut interactive = Vec::new();
                                let mut frame = ScreenFrame::new(plane, &mut interactive, ev, tr);
                                super::view::draw(ui, &mut frame, &assets, &shop);
                            });
                    },
                );
                fb = frame_buf;
            }
        });
        crate::screen_ui::activity_hub::snapshot_tests::save_png(&out.join(filename), &fb);
    };

    render_shop_png("shop_normal_price_zh.png", &normal_world, xlqy_core::i18n::Locale::ZhCn);
    render_shop_png("shop_cash_price_zh.png", &cash_world, xlqy_core::i18n::Locale::ZhCn);
    render_shop_png("shop_normal_price_en.png", &normal_world, xlqy_core::i18n::Locale::En);
}

fn click_shelf_paper_while_carrying(kind: xlqy_core::ShopKind) -> Vec<xlqy_core::UiEvent> {
    let context = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let world = WorldSnapshot {
        item_defs: vec![ItemDef {
            definition_id: "item/paper".into(),
            ..Default::default()
        }]
        .into(),
        shop: Some(ShopSnap {
            shop_id: "shop/test".into(),
            items: vec![ShopEntry {
                item_id: "item/paper".into(),
                item_name: "答题纸".into(),
                hud_x: 7,
                hud_y: 110,
                available: true,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut shop = xlqy_core::project_shop(&UiModel::default(), &world).unwrap();
    shop.kind = kind;
    shop.carrying_item = true;
    shop.carried_bag_item = Some(xlqy_core::ShopCarriedBagItem {
        bag_slot: 3,
        quantity: 1,
        item_name: "铁剑".into(),
    });
    let point = egui::pos2(24.0, 145.0);
    let mut events = Vec::new();
    for input in [
        vec![egui::Event::PointerMoved(point)],
        vec![egui::Event::PointerButton {
            pos: point,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        }],
        vec![egui::Event::PointerButton {
            pos: point,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
    ] {
        let mut trace = UiRenderTree::default();
        let _ = context.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events: input,
                ..Default::default()
            },
            |ui| {
                let mut interactive = Vec::new();
                let mut frame = ScreenFrame::new(plane, &mut interactive, &mut events, &mut trace);
                super::view::draw(ui, &mut frame, &ScreenAssets::default(), &shop);
            },
        );
    }
    events
}

#[test]
fn clicking_the_cash_shelf_while_carrying_an_item_does_nothing() {
    // Arrange: ItemShop.cpp:124-126 returns while GpEquip has a pick item.
    let kind = xlqy_core::ShopKind::Cash;

    // Act
    let events = click_shelf_paper_while_carrying(kind);

    // Assert
    assert!(events.is_empty());
}

#[test]
fn clicking_the_npc_shelf_while_carrying_a_bag_item_sells_it() {
    // Arrange: Shop.cpp:150-157 sells the pick item.
    let kind = xlqy_core::ShopKind::Normal;

    // Act
    let events = click_shelf_paper_while_carrying(kind);

    // Assert
    assert!(matches!(
        events.as_slice(),
        [xlqy_core::UiEvent::ShopSellRequested { bag_slot: 3, .. }]
    ));
}
