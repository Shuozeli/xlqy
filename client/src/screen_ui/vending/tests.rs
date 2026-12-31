use super::*;

#[test]
fn compact_slot_price_formats_chinese_units_cleanly() {
    assert_eq!(compact_slot_price(150_000_000), "1.5亿");
    assert_eq!(compact_slot_price(200_000_000), "2亿");
    assert_eq!(compact_slot_price(500_000), "50万");
    assert_eq!(compact_slot_price(15_000), "1.5万");
    assert_eq!(compact_slot_price(8_000), "8千");
    assert_eq!(compact_slot_price(500), "500");
}

#[test]
fn seller_and_buyer_vending_windows_align_beside_inventory_with_zero_overlap() {
    assert!(
        WINDOW.0 + WINDOW.2 < crate::screen_ui::inventory::layout::WINDOW.0,
        "vending right edge {} must clear inventory left {}",
        WINDOW.0 + WINDOW.2,
        crate::screen_ui::inventory::layout::WINDOW.0
    );
    assert!(
        crate::screen_ui::inventory::layout::WINDOW.0 - (WINDOW.0 + WINDOW.2) >= 150.0,
        "center character viewport must stay clear between vending and inventory"
    );

    let ctx = egui::Context::default();
    let plane = SourcePlane::from_viewport(Rect::from_min_size(
        Pos2::ZERO,
        egui::vec2(800.0, 600.0),
    ));
    let assets = ScreenAssets::default();
    let mut world = xlqy_core::WorldSnapshot::default();
    world.sale.push(xlqy_core::ItemInstance {
        i: 0,
        definition_id: "sword-1".into(),
        name: "金鳞刀".into(),
        qty: 1,
        sale_price: 150_000_000,
        ..Default::default()
    });
    let seller = xlqy_core::VendingSellerView {
        seller_id: "p1".into(),
        advertisement: "精品好货店".into(),
        on_sale: true,
    };
    let mut interactive = Vec::new();
    let mut events = Vec::new();
    let mut trace = UiRenderTree::default();
    let _ = ctx.run_ui(egui::RawInput::default(), |_ui| {
        draw_seller(
            &ctx,
            plane,
            &assets,
            &world,
            &seller,
            &mut interactive,
            &mut events,
            &mut trace,
        );
    });
    for id in [
        "window.VendingSeller",
        "vending.close",
        "vending.slot.0",
        "vending.slot.63",
        "vending.advertisement",
        "vending.message",
        "vending.toggle",
    ] {
        assert!(trace.nodes.iter().any(|n| n.id == id), "missing {id}");
    }
    let btns: Vec<_> = trace
        .nodes
        .iter()
        .filter(|n| n.kind == UiNodeKind::Button && n.rect.is_some())
        .collect();
    for i in 0..btns.len() {
        for j in (i + 1)..btns.len() {
            let a = btns[i].rect.unwrap();
            let b = btns[j].rect.unwrap();
            let overlap = a.x < b.x + b.width
                && a.x + a.width > b.x
                && a.y < b.y + b.height
                && a.y + a.height > b.y;
            assert!(
                !overlap,
                "vending buttons {} and {} overlap: {:?} vs {:?}",
                btns[i].id,
                btns[j].id,
                a,
                b
            );
        }
    }
}
