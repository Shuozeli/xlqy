use super::*;
use crate::screen_ui::activity_hub::snapshot_tests::EguiSoftwareRenderer;
use xlqy_core::v3_ui::{UiAffixLine, V3FeatureVisibility};

fn sample_sky_board() -> SkyBoardUiView {
    SkyBoardUiView {
        period_label: "双休日狂欢（1.35x 掉率 / 1.4x 金词条）".into(),
        equip_drop_mult: 1.35,
        gold_affix_mult: 1.40,
        rare_drop_mult: 1.50,
        tide_maps: vec![
            ("武当山".into(), [1280, 960]),
            ("衡山".into(), [1400, 880]),
        ],
        next_rotation_secs: 3_420,
    }
}

fn sample_realm_options(money: u64) -> Vec<SecretRealmOptionView> {
    vec![
        SecretRealmOptionView { id: "qixing_2f".into(), label: "七星洞二层（挂机宝洞）".into(), map_name: "七星洞二层".into(), entry_fee: 20_000, entry_fee_zh: "2万".into(), affordable: money >= 20_000 },
        SecretRealmOptionView { id: "huayu_2f".into(), label: "花雨洞二层（挂机宝洞）".into(), map_name: "花雨洞二层".into(), entry_fee: 20_000, entry_fee_zh: "2万".into(), affordable: money >= 20_000 },
        SecretRealmOptionView { id: "trial_illusion".into(), label: "试炼幻境（试炼挂机）".into(), map_name: "试炼幻境".into(), entry_fee: 30_000, entry_fee_zh: "3万".into(), affordable: money >= 30_000 },
        SecretRealmOptionView { id: "beast_valley".into(), label: "灵兽谷（宠物副本）".into(), map_name: "灵兽谷".into(), entry_fee: 40_000, entry_fee_zh: "4万".into(), affordable: money >= 40_000 },
        SecretRealmOptionView { id: "wind_terrace".into(), label: "御风台（坐骑副本）".into(), map_name: "御风台".into(), entry_fee: 40_000, entry_fee_zh: "4万".into(), affordable: money >= 40_000 },
        SecretRealmOptionView { id: "sky_tower".into(), label: "通天塔（30层周榜）".into(), map_name: "通天塔".into(), entry_fee: 50_000, entry_fee_zh: "5万".into(), affordable: money >= 50_000 },
        SecretRealmOptionView { id: "wuxing_3f".into(), label: "五行山山洞三（四飞及以上）".into(), map_name: "五行山山洞三".into(), entry_fee: 20_000, entry_fee_zh: "2万".into(), affordable: money >= 20_000 },
    ]
}

#[test]
fn secret_realm_keeps_the_tower_after_the_new_training_map() {
    let options = sample_realm_options(20_000);
    let rows = xlqy_core::v3_ui::ordered_realms(&options);
    assert_eq!(rows[3].id, "wuxing_3f");
    assert_eq!(rows[6].id, "sky_tower");
    let original = xlqy_core::v3_ui::ordered_realms(&options[..6]);
    assert_eq!(original[3].id, "beast_valley");
    assert_eq!(original[5].id, "sky_tower");
}

fn sample_equips() -> Vec<UiEquipEntry> {
    vec![
        UiEquipEntry {
            item_uid: 1001,
            name: "太古天雷剑".into(),
            slot_kind: 1,
            tier: 4,
            level: 80,
            enhance_stars: 0,
            affixes: vec![
                UiAffixLine { id: "lifesteal".into(), label: "攻击吸血".into(), value: 6, unit: "%".into(), is_gold: true },
                UiAffixLine { id: "attack_pct".into(), label: "攻击百分比".into(), value: 12, unit: "%".into(), is_gold: true },
            ],
            enchant_label: Some("破军 +16%".into()),
            enchant_remaining_secs: 82_800,
        },
        UiEquipEntry {
            item_uid: 1002,
            name: "青云凡木剑".into(),
            slot_kind: 1,
            tier: 0,
            level: 50,
            enhance_stars: 0,
            affixes: vec![UiAffixLine { id: "hp_regen".into(), label: "每秒回血".into(), value: 120, unit: "".into(), is_gold: true }],
            enchant_label: None,
            enchant_remaining_secs: 0,
        },
    ]
}

fn sample_items() -> Vec<UiStackEntry> {
    vec![
        UiStackEntry { item_uid: 2001, name: "神器碎片".into(), category: V3ItemCategory::GemsTalismans, quantity: 18, mount_affixes: vec![] },
        UiStackEntry { item_uid: 2002, name: "天兽令".into(), category: V3ItemCategory::ScrollsTokens, quantity: 12, mount_affixes: vec![] },
        UiStackEntry { item_uid: 2003, name: "齐天大圣（单宠灵泉）".into(), category: V3ItemCategory::PetsMounts, quantity: 1, mount_affixes: vec![] },
    ]
}

fn sample_ranking() -> Vec<TowerRankRowUiView> {
    vec![
        TowerRankRowUiView { rank: 1, player_name: "剑尊无极".into(), profession: "道家".into(), highest_floor: 30, clear_time_secs: 74, weekly_reward_preview: "天兽令×5 + 神器碎片×5 + 150万钱".into() },
        TowerRankRowUiView { rank: 2, player_name: "清风仙子".into(), profession: "儒家".into(), highest_floor: 28, clear_time_secs: 92, weekly_reward_preview: "天兽令×3 + 神器碎片×3 + 80万钱".into() },
    ]
}

fn non_blank_pixel_ratio(rgba: &[u8]) -> f64 {
    let lit = rgba.chunks_exact(4).filter(|px| px[0] > 18 || px[1] > 18 || px[2] > 18).count();
    lit as f64 / (rgba.len() / 4) as f64
}

#[test]
fn v3_glass_sheets_and_right_widget_snapshot_and_layout_invariants() {
    let _guard = crate::runtime::inbox::v3::test_lock();
    let mut renderer = EguiSoftwareRenderer::new();
    let vis = V3FeatureVisibility::default();
    assert!(vis.show_cash_shop && !vis.show_yuanbao && !vis.show_offline_afk);

    let mut world = xlqy_core::WorldSnapshot::default();
    world.char.gold = 152_480_000;
    world.char.map = "武当山".into();
    world.on_sale = true;

    let mut items = sample_items();
    for i in 0..1_200 {
        items.push(UiStackEntry {
            item_uid: 10_000 + i as u64,
            name: format!("华东玄铁矿_{i}"),
            category: V3ItemCategory::Materials,
            quantity: 99,
            mount_affixes: vec![],
        });
    }
    assert!(filter_stack_entries(&items, V3ItemCategory::Materials, "玄铁矿").len() >= 1_200);
    assert_eq!(filter_equip_entries(&sample_equips(), &UiEquipFilterState::default()).len(), 2);

    crate::runtime::inbox::v3::set_for_test(xlqy_core::v3_ui::V3LiveState {
        ok: true,
        message: "通天塔第 1 层通关！获得 1万5千 钱与神器碎片×1".into(),
        sky_board: Some(sample_sky_board()),
        realm_options: sample_realm_options(world.char.gold as u64),
        gacha: Some(GachaWheelUiView {
            token_count: 5,
            mythic_pity: 32,
            mythic_hard_pity: 120,
            rare_pity: 11,
            rare_hard_pity: 25,
            last_reward: Some("珍稀灵兽「玄武幼崽」".into()),
            pull_seq: 0,
            last_batch: Vec::new(),
        }),
        equips: sample_equips(),
        items,
        tower_ranks: sample_ranking(),
        filter_min_tier: 2,
        filter_min_affixes: 2,
        filter_min_gold_affixes: 1,
        titles: vec![
            xlqy_core::v3_ui::UiTitleEntry {
                id: "tower_weekly_rank1".into(),
                name: "通天剑圣".into(),
                category: 2,
                tier: 4,
                description: "本周通天塔全服榜首，剑指凌霄。".into(),
                condition_text: "通天塔周结算第 1 名（有效期 7 天）".into(),
                bonus_summary: "攻击+2% · 防御+2% · 气血+2%".into(),
                owned: true,
                equipped: true,
                timed: true,
                expires_remaining_secs: 604_800,
            },
            xlqy_core::v3_ui::UiTitleEntry {
                id: "starter_welcome".into(),
                name: "初入仙途".into(),
                category: 5,
                tier: 0,
                description: "开启新手大礼包，踏入仙侣三界。".into(),
                condition_text: "开启新手大礼包".into(),
                bonus_summary: "气血+100".into(),
                owned: true,
                equipped: false,
                timed: false,
                expires_remaining_secs: 0,
            },
        ],
        title_milestones: vec![
            xlqy_core::v3_ui::UiTitleMilestone {
                required_count: 3,
                label: "初涉图鉴".into(),
                bonus_summary: "气血+200 · 防御+1%".into(),
                reached: false,
            },
            xlqy_core::v3_ui::UiTitleMilestone {
                required_count: 6,
                label: "名动一方".into(),
                bonus_summary: "攻击+1% · 防御+1%".into(),
                reached: false,
            },
        ],
        equipped_title_id: "tower_weekly_rank1".into(),
        equipped_title_name: "通天剑圣".into(),
        equipped_title_tier: 4,
        title_owned_count: 2,
        title_total_bonus_summary: "攻击+2% · 防御+2% · 气血+2% · 气血+100".into(),
        daily_caps: Vec::new(),
        combat_power: None,
        map_recommendations: Vec::new(),
        ..Default::default()
    });

    let mut state = V3HudState {
        sky_board_open: true,
        secret_realm_open: true,
        gacha_open: true,
        tower_ranking_open: true,
        titles_open: true,
        ..V3HudState::default()
    };
    let mut rects = Vec::new();
    let (rgba, tree, events) = renderer.render_frame(vec![], None, |ctx, plane, ev, trace| {
        draw_v3_hud_overlay(ctx, plane, &world, &mut state, &mut rects, ev, trace);
    });
    assert!(non_blank_pixel_ratio(&rgba) > 0.25, "v3 glass sheets rendered blank");
    assert!(events.iter().any(|e| matches!(e, UiEvent::V3Action(V3ActionRequest::Status))));
    // Verify ZERO floating right-side shortcut box (`v3.widget` / duplicate `藏珍阁`) exists!
    assert!(
        !tree.nodes.iter().any(|n| n.id.starts_with("v3.widget")),
        "retired right-side v3.widget box must not render"
    );
    assert!(tree.nodes.iter().any(|n| n.id == "window.V3SkyBoard"));
    assert!(tree.nodes.iter().any(|n| n.id == "window.V3SecretRealm"));
    assert!(tree.nodes.iter().any(|n| n.id == "v3.secret_realm.enter.6"));
    assert!(tree.nodes.iter().any(|n| n.id == "window.V3Gacha"));
    assert!(tree.nodes.iter().any(|n| n.id == "window.V3Tower"));
    assert!(tree.nodes.iter().any(|n| n.id == "window.V3Titles"));
    assert!(tree.nodes.iter().any(|n| n.id == "v3.titles.equip.tower_weekly_rank1"));
    assert!(tree.nodes.iter().any(|n| n.id == "v3.titles.equip.starter_welcome"));

    // Verify ESC close stack closes every open 3.0 modal one by one until none remain.
    state.equip_filter_open = true;
    state.map_guide_open = true;
    state.alchemy_open = true;
    let mut closed = 0usize;
    while state.close_topmost_modal() {
        closed += 1;
    }
    assert_eq!(closed, 8);
    assert!(!state.any_modal_open());
}

#[test]
fn title_gallery_sheet_renders_cleanly_and_emits_equip_and_unequip_actions() {
    let _guard = crate::runtime::inbox::v3::test_lock();
    let mut renderer = EguiSoftwareRenderer::new();
    let mut world = xlqy_core::WorldSnapshot::default();
    world.char.gold = 250_000_000;
    world.char.map = "杭州城".into();
    world.char.active_title = "通天剑圣".into();
    world.char.active_title_tier = 4;

    crate::runtime::inbox::v3::set_for_test(xlqy_core::v3_ui::V3LiveState {
        ok: true,
        message: "已佩戴称号【通天剑圣】".into(),
        sky_board: Some(sample_sky_board()),
        realm_options: sample_realm_options(250_000_000),
        gacha: None,
        equips: vec![],
        items: vec![],
        tower_ranks: vec![],
        filter_min_tier: 0,
        filter_min_affixes: 0,
        filter_min_gold_affixes: 0,
        titles: vec![
            xlqy_core::v3_ui::UiTitleEntry {
                id: "tower_weekly_rank1".into(),
                name: "通天剑圣".into(),
                category: 2,
                tier: 4,
                description: "本周通天塔全服榜首，剑指凌霄。".into(),
                condition_text: "通天塔周结算第 1 名（有效期 7 天）".into(),
                bonus_summary: "攻击+2% · 防御+2% · 气血+2%".into(),
                owned: true,
                equipped: true,
                timed: true,
                expires_remaining_secs: 518_400,
            },
            xlqy_core::v3_ui::UiTitleEntry {
                id: "boss_slayer_rare".into(),
                name: "五神镇压者".into(),
                category: 1,
                tier: 4,
                description: "于五神大Boss争夺战中斩获最高伤害归属。".into(),
                condition_text: "独享稀有世界Boss归属（有效期 7 天）".into(),
                bonus_summary: "攻击+2% · 爆率+1%".into(),
                owned: true,
                equipped: false,
                timed: true,
                expires_remaining_secs: 432_000,
            },
            xlqy_core::v3_ui::UiTitleEntry {
                id: "starter_welcome".into(),
                name: "初入仙途".into(),
                category: 5,
                tier: 0,
                description: "开启新手大礼包，踏入仙侣三界。".into(),
                condition_text: "开启新手大礼包".into(),
                bonus_summary: "气血+100".into(),
                owned: true,
                equipped: false,
                timed: false,
                expires_remaining_secs: 0,
            },
            xlqy_core::v3_ui::UiTitleEntry {
                id: "all_six_mythic_pets".into(),
                name: "六圣御主".into(),
                category: 3,
                tier: 4,
                description: "集齐冬之仙子、启娴仙子、雪刃虎、金猪、齐天大圣、高乐。".into(),
                condition_text: "集齐全部 6 只传世神兽".into(),
                bonus_summary: "攻击+3% · 防御+3% · 气血+3% · 移速+2%".into(),
                owned: false,
                equipped: false,
                timed: false,
                expires_remaining_secs: 0,
            },
        ],
        title_milestones: vec![
            xlqy_core::v3_ui::UiTitleMilestone {
                required_count: 3,
                label: "初涉图鉴".into(),
                bonus_summary: "气血+200 · 防御+1%".into(),
                reached: true,
            },
            xlqy_core::v3_ui::UiTitleMilestone {
                required_count: 6,
                label: "名动一方".into(),
                bonus_summary: "攻击+1% · 防御+1%".into(),
                reached: false,
            },
            xlqy_core::v3_ui::UiTitleMilestone {
                required_count: 10,
                label: "九州闻达".into(),
                bonus_summary: "气血+400 · 移速+2%".into(),
                reached: false,
            },
            xlqy_core::v3_ui::UiTitleMilestone {
                required_count: 15,
                label: "绝代风华".into(),
                bonus_summary: "攻击+2% · 爆率+1%".into(),
                reached: false,
            },
            xlqy_core::v3_ui::UiTitleMilestone {
                required_count: 20,
                label: "万古留名".into(),
                bonus_summary: "全攻防血+2% · 爆率+1%".into(),
                reached: false,
            },
        ],
        equipped_title_id: "tower_weekly_rank1".into(),
        equipped_title_name: "通天剑圣".into(),
        equipped_title_tier: 4,
        title_owned_count: 3,
        title_total_bonus_summary: "攻击+4% · 防御+3% · 气血+2% · 气血+300 · 爆率+1%".into(),
        daily_caps: Vec::new(),
        combat_power: None,
        map_recommendations: Vec::new(),
        ..Default::default()
    });

    let mut state = V3HudState {
        titles_open: true,
        status_requested: true,
        ..V3HudState::default()
    };
    let mut rects = Vec::new();
    // Frame 1: warm up egui::Area hit-test layers and font atlas textures.
    let _ = renderer.render_frame(vec![], None, |ctx, plane, ev, trace| {
        draw_v3_hud_overlay(ctx, plane, &world, &mut state, &mut rects, ev, trace);
    });
    rects.clear();
    // Frame 2: settled crisp glass render + semantic UiRenderTree.
    let (rgba, tree, _events) = renderer.render_frame(vec![], None, |ctx, plane, ev, trace| {
        draw_v3_hud_overlay(ctx, plane, &world, &mut state, &mut rects, ev, trace);
    });
    assert!(non_blank_pixel_ratio(&rgba) > 0.15, "title gallery rendered blank");
    if let Ok(path) = std::env::var("XLQY_DUMP_TITLES_PNG") {
        let img = image::RgbaImage::from_raw(800, 600, rgba.clone()).expect("800x600 rgba");
        img.save(&path).expect("save titles preview png");
    }

    // Verify zero overlap among all interactive buttons inside window.V3Titles!
    let btns: Vec<_> = tree
        .nodes
        .iter()
        .filter(|n| n.id.starts_with("v3.titles.") && n.kind == UiNodeKind::Button)
        .collect();
    assert!(btns.len() >= 12, "expected tabs, equip pills, unequip, pagination, and close buttons");
    for i in 0..btns.len() {
        for j in (i + 1)..btns.len() {
            let a = btns[i].rect.unwrap();
            let b = btns[j].rect.unwrap();
            let overlap = a.x < b.x + b.width
                && a.x + a.width > b.x
                && a.y < b.y + b.height
                && a.y + a.height > b.y;
            assert!(!overlap, "buttons {} and {} overlap: {:?} vs {:?}", btns[i].id, btns[j].id, a, b);
        }
    }

    // Helper: realistic 2-frame egui click (move+press -> release).
    let mut click_at = |pos: egui::Pos2| -> Vec<UiEvent> {
        let mut out = Vec::new();
        rects.clear();
        let (_, _, ev_down) = renderer.render_frame(
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            None,
            |ctx, plane, ev, trace| {
                draw_v3_hud_overlay(ctx, plane, &world, &mut state, &mut rects, ev, trace);
            },
        );
        out.extend(ev_down);
        rects.clear();
        let (_, _, ev_up) = renderer.render_frame(
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
            None,
            |ctx, plane, ev, trace| {
                draw_v3_hud_overlay(ctx, plane, &world, &mut state, &mut rects, ev, trace);
            },
        );
        out.extend(ev_up);
        out
    };

    // Click 佩戴 on boss_slayer_rare -> must emit EquipTitle("boss_slayer_rare")!
    let equip_node = tree
        .nodes
        .iter()
        .find(|n| n.id == "v3.titles.equip.boss_slayer_rare")
        .expect("equip button for boss_slayer_rare");
    let r = equip_node.rect.unwrap();
    let pos = egui::pos2(
        (r.x + r.width / 2) as f32 / 100.0,
        (r.y + r.height / 2) as f32 / 100.0,
    );
    let ev2 = click_at(pos);
    assert!(
        ev2.iter().any(|e| matches!(
            e,
            UiEvent::V3Action(V3ActionRequest::EquipTitle(id)) if id == "boss_slayer_rare"
        )),
        "clicking 佩戴 must emit EquipTitle(boss_slayer_rare), got {} events",
        ev2.len()
    );

    // Click 隐藏头顶 -> must emit EquipTitle("")!
    let unequip_node = tree
        .nodes
        .iter()
        .find(|n| n.id == "v3.titles.unequip")
        .expect("unequip button");
    let ur = unequip_node.rect.unwrap();
    let upos = egui::pos2(
        (ur.x + ur.width / 2) as f32 / 100.0,
        (ur.y + ur.height / 2) as f32 / 100.0,
    );
    let ev3 = click_at(upos);
    assert!(
        ev3.iter().any(|e| matches!(
            e,
            UiEvent::V3Action(V3ActionRequest::EquipTitle(id)) if id.is_empty()
        )),
        "clicking 隐藏头顶 must emit EquipTitle(\"\"), got {} events",
        ev3.len()
    );
}

#[test]
fn closing_the_workshop_ends_a_run_of_enhancements() {
    // Arrange
    let _guard = crate::runtime::inbox::v3::test_lock();
    let mut renderer = EguiSoftwareRenderer::new();
    let world = xlqy_core::WorldSnapshot::default();
    let mut state = V3HudState::default();
    let pet = xlqy_core::world::ItemInstance { i: 8, name: "雪刃虎".into(), ..Default::default() };
    state.open_workshop_pet_mount(super::WorkshopTarget::Equip(8));
    state.forge.start(super::WorkshopTarget::Equip(8), &pet, true, 0.0);
    let mut rects = Vec::new();

    // Act
    state.alchemy_open = false;
    let _ = renderer.render_frame(vec![], None, |ctx, plane, events, trace| {
        draw_v3_hud_overlay(ctx, plane, &world, &mut state, &mut rects, events, trace);
    });

    // Assert
    assert!(!state.forge.running && state.forge.cast.is_none());
}
