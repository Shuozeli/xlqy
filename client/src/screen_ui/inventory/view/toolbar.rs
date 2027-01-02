//! The category strip and the page, search, sort, repair, filter, recycle and
//! take-apart row.

use super::*;

pub(super) fn draw_filter_strip(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    v3: &mut V3HudState,
    hovered_card: &mut Option<HoverCard>,
) {
    let s = frame.plane.scale;
    // 6. Seamless bottom extension (y=394..460): single-row 8-pill filter strip + compact toolbar.
    let ext_rect = frame.rect(
        layout::EXTENSION.0,
        layout::EXTENSION.1,
        layout::EXTENSION.2,
        layout::EXTENSION.3,
    );
    let ext_cr = CornerRadius {
        nw: 0,
        ne: 0,
        sw: (5.0 * s) as u8,
        se: (5.0 * s) as u8,
    };
    ui.painter().rect_filled(ext_rect, ext_cr, JADE_EXT_BG);
    ui.painter().rect_stroke(
        ext_rect,
        ext_cr,
        Stroke::new(1.0 * s, BRONZE_EDGE),
        StrokeKind::Inside,
    );

    // Row 1: 8-pill filter strip (全部 / 装备 / 材料 / 丹药 / 宝石 / 卷轴 / 宠骑 / 任务) — NO 外观!
    for (idx, cat) in V3ItemCategory::ALL_TABS.into_iter().enumerate() {
        let pill_src = layout::filter_pill(idx);
        if text_button(
            ui,
            frame,
            &format!("inventory.cat.{idx}"),
            pill_src,
            cat.short_label(),
            8.4,
            false,
            v3.item_category == cat,
            true,
            "",
            "",
            hovered_card,
        ) {
            v3.item_category = cat;
            v3.item_bag_page = 0;
        }
    }
}

pub(super) fn draw_toolbar(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    v3: &mut V3HudState,
    total_pages: usize,
    hovered_card: &mut Option<HoverCard>,
) {
    let s = frame.plane.scale;
    // 9. Bottom extension Row 2: Pager + Search + 修理 / 滤装 / 回收 / 分解.
    let active_page = v3.item_bag_page;
    if text_button(
        ui,
        frame,
        "inventory.previous",
        layout::PREV,
        "<",
        9.0,
        false,
        false,
        active_page > 0,
        "",
        "",
        hovered_card,
    ) {
        v3.item_bag_page = active_page.saturating_sub(1);
        frame.events.push(UiEvent::BagPage(
            (v3.item_bag_page as u32).min(xlqy_core::BAG_PAGE_COUNT - 1),
        ));
    }
    let page_txt = format!("{}/{}", active_page + 1, total_pages);
    glass::text(
        ui,
        frame,
        layout::PAGE,
        (&page_txt, 8.8, GOLD_DIM),
        Align2::CENTER_CENTER,
    );
    if text_button(
        ui,
        frame,
        "inventory.next",
        layout::NEXT,
        ">",
        9.0,
        false,
        false,
        active_page + 1 < total_pages,
        "",
        "",
        hovered_card,
    ) {
        v3.item_bag_page = (active_page + 1).min(total_pages.saturating_sub(1));
        frame.events.push(UiEvent::BagPage(
            (v3.item_bag_page as u32).min(xlqy_core::BAG_PAGE_COUNT - 1),
        ));
    }

    let search_rect = frame.rect(
        layout::SEARCH.0,
        layout::SEARCH.1,
        layout::SEARCH.2,
        layout::SEARCH.3,
    );
    ui.painter()
        .rect_filled(search_rect, 3.0 * s, JADE_WELL);
    ui.painter().rect_stroke(
        search_rect,
        3.0 * s,
        Stroke::new(0.8, BRONZE_SOFT),
        StrokeKind::Inside,
    );
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(Rect::from_min_max(
            Pos2::new(search_rect.left() + 4.0 * s, search_rect.top() + 1.0 * s),
            Pos2::new(search_rect.right() - 3.0 * s, search_rect.bottom() - 1.0 * s),
        )),
        |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut v3.item_keyword)
                    .frame(egui::Frame::NONE)
                    .text_color(IVORY_INK)
                    .hint_text(xlqy_core::tr!("搜索")),
            );
        },
    );

    if text_button(
        ui,
        frame,
        "inventory.sort",
        layout::SORT,
        xlqy_core::tr!("排序"),
        8.8,
        false,
        false,
        true,
        xlqy_core::tr!("一键排序"),
        xlqy_core::tr!("按装备(品阶/部位)→卷轴→丹药→宝石→材料→宠骑整理背包"),
        hovered_card,
    ) {
        v3.item_bag_page = 0;
        frame.events.push(UiEvent::ActivityHub(
            xlqy_core::activity_hub::ActivityHubEvent::OpenAmbassadorPage(
                "workshop:sort_bag".to_string(),
            ),
        ));
    }

    if text_button(
        ui,
        frame,
        "inventory.repair",
        layout::REPAIR,
        xlqy_core::tr!("修理"),
        8.8,
        false,
        false,
        true,
        xlqy_core::tr!("修理装备"),
        xlqy_core::tr!("花费金钱修理身上与背包破损装备"),
        hovered_card,
    ) {
        frame
            .events
            .push(UiEvent::V3Action(V3ActionRequest::MaterialRepair(
                "all".to_string(),
            )));
    }

    if text_button(
        ui,
        frame,
        "inventory.equip.filter_toggle",
        layout::FILTER,
        xlqy_core::tr!("滤装"),
        8.8,
        false,
        v3.equip_filter_open,
        true,
        xlqy_core::tr!("滤装规则"),
        xlqy_core::tr!("设置装备保留与自动回收条件"),
        hovered_card,
    ) {
        v3.equip_filter_open = !v3.equip_filter_open;
    }

    if text_button(
        ui,
        frame,
        "inventory.equip.recycle_all",
        layout::RECYCLE,
        xlqy_core::tr!("回收"),
        8.8,
        true,
        false,
        true,
        xlqy_core::tr!("一键回收"),
        xlqy_core::tr!("按滤装规则回收未保留装备"),
        hovered_card,
    ) {
        frame
            .events
            .push(UiEvent::V3Action(V3ActionRequest::OneClickRecycle));
    }

    // Equipment in the ordinary bag (taken off, from tasks, home-made) is
    // recycled or taken apart in the 装备回收 window; 回收 above knows only
    // what 3.0's monsters dropped.
    if text_button(
        ui,
        frame,
        "inventory.recycle",
        layout::DECOMPOSE,
        xlqy_core::tr!("分解"),
        8.8,
        false,
        false,
        true,
        xlqy_core::tr!("装备回收"),
        xlqy_core::tr!("回收或分解换下来的和任务给的装备，也可以设成自动"),
        hovered_card,
    ) {
        frame.events.push(UiEvent::EquipmentRecycle(
            xlqy_core::equipment_recycle::EquipmentRecycleUiEvent::Open,
        ));
    }
}
