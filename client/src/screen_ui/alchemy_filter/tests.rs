//! EguiSoftwareRenderer structural + pointer hit-test tests for
//! 「灵气滤鼎 · 丹器工坊」 (Filter / Alchemy / 0-Money Material Repair / Daily Caps).

use bevy_egui::egui::{self, Pos2};
use xlqy_core::v3_ui::{DailyCapUiView, UiStackEntry, V3ActionRequest, V3ItemCategory, V3LiveState};
use xlqy_core::UiEvent;

use crate::screen_ui::activity_hub::snapshot_tests::EguiSoftwareRenderer;
use crate::screen_ui::v3_panels::V3HudState;

fn sample_live_state() -> V3LiveState {
    V3LiveState {
        ok: true,
        message: String::new(),
        items: vec![
            UiStackEntry { item_uid: 1, name: "铁矿石".into(), category: V3ItemCategory::Materials, quantity: 30, mount_affixes: vec![] },
            UiStackEntry { item_uid: 2, name: "滤鼎催化液".into(), category: V3ItemCategory::Materials, quantity: 10, mount_affixes: vec![] },
            UiStackEntry { item_uid: 3, name: "补天修器包".into(), category: V3ItemCategory::Materials, quantity: 2, mount_affixes: vec![] },
            UiStackEntry { item_uid: 4, name: "琥珀".into(), category: V3ItemCategory::Materials, quantity: 10, mount_affixes: vec![] },
            UiStackEntry { item_uid: 5, name: "龙筋".into(), category: V3ItemCategory::Materials, quantity: 10, mount_affixes: vec![] },
            UiStackEntry { item_uid: 6, name: "神阶灵砂".into(), category: V3ItemCategory::Materials, quantity: 10, mount_affixes: vec![] },
        ],
        daily_caps: vec![
            DailyCapUiView { key: "enhance_gem".into(), label: "强化宝石(野外)".into(), used: 3, limit: 8 },
            DailyCapUiView { key: "divine_shard".into(), label: "神器碎片(回收)".into(), used: 5, limit: 12 },
            DailyCapUiView { key: "beast_token".into(), label: "天兽令(常规)".into(), used: 2, limit: 6 },
            DailyCapUiView { key: "enhance_talisman".into(), label: "强化幸运/灵符".into(), used: 1, limit: 4 },
            DailyCapUiView { key: "mount_talisman".into(), label: "坐骑升级/炼神符".into(), used: 0, limit: 3 },
        ],
        ..Default::default()
    }
}

#[test]
fn alchemy_filter_panel_renders_all_three_tabs_and_dispatches_actions() {
    let mut renderer = EguiSoftwareRenderer::new();
    let live = sample_live_state();
    let mut state = V3HudState::default();
    state.alchemy_open = true;
    let mut rects = Vec::new();

    // 1. Tab 0 (灵气滤鼎): render and click 提纯×1 on ore_1_2
    let (_, tree0, _) = renderer.render_frame(vec![], None, |ctx, plane, ev, tr| {
        super::draw(ctx, plane, Some(&live), 5_000_000, None, &mut state, &mut rects, ev, tr);
    });
    let btn_f = tree0.nodes.iter().find(|n| n.id == "v3.filter.run1.ore_1_2").expect("filter btn");
    let rf = btn_f.rect.expect("rect");
    let pf = Pos2::new((rf.x + rf.width / 2) as f32 / 100.0, (rf.y + rf.height / 2) as f32 / 100.0);
    let _ = renderer.render_frame(vec![egui::Event::PointerMoved(pf)], None, |ctx, plane, ev, tr| {
        super::draw(ctx, plane, Some(&live), 5_000_000, None, &mut state, &mut rects, ev, tr);
    });
    let mut ev_f = Vec::new();
    for pressed in [true, false] {
        let (_, _, ev) = renderer.render_frame(
            vec![egui::Event::PointerButton { pos: pf, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }],
            None,
            |ctx, plane, ev, tr| {
                super::draw(ctx, plane, Some(&live), 5_000_000, None, &mut state, &mut rects, ev, tr);
            },
        );
        ev_f.extend(ev);
    }
    assert!(ev_f.iter().any(|e| matches!(e, UiEvent::V3Action(V3ActionRequest::FilterPurify { recipe_id, batches: 1 }) if recipe_id == "ore_1_2")));

    // 1b. Tab 0 family 3 (灵砂凝炼 5合1): verify sand_1_2..sand_4_5 render cleanly
    state.alchemy_family = 3;
    let (_, tree_sand, _) = renderer.render_frame(vec![], None, |ctx, plane, ev, tr| {
        super::draw(ctx, plane, Some(&live), 5_000_000, None, &mut state, &mut rects, ev, tr);
    });
    assert!(tree_sand.nodes.iter().any(|n| n.id == "v3.filter.run1.sand_1_2"));
    assert!(tree_sand.nodes.iter().any(|n| n.id == "v3.filter.run1.sand_4_5"));

    // 2. Tab 1 (炼丹合成 · 修器包 track 5): render & verify repair_kit_t5 button exists
    state.alchemy_tab = 1;
    state.alchemy_track = 5;
    let (_, tree1, _) = renderer.render_frame(vec![], None, |ctx, plane, ev, tr| {
        super::draw(ctx, plane, Some(&live), 5_000_000, None, &mut state, &mut rects, ev, tr);
    });
    assert!(tree1.nodes.iter().any(|n| n.id == "v3.alchemy.craft1.repair_kit_t5"));

    // 3. Tab 2 (0钱材料精修 & 每日限额): render & verify repair-all button + 5 tiers
    state.alchemy_tab = 2;
    let (_, tree2, _) = renderer.render_frame(vec![], None, |ctx, plane, ev, tr| {
        super::draw(ctx, plane, Some(&live), 5_000_000, None, &mut state, &mut rects, ev, tr);
    });
    assert!(tree2.nodes.iter().any(|n| n.id == "v3.repair.all"));
    for t in 0..5 {
        assert!(tree2.nodes.iter().any(|n| n.id == format!("v3.repair.tier.{t}")));
    }
}

#[test]
fn unified_workshop_cast_bar_auto_enhance_and_bagged_pet_mount_selector_work() {
    use xlqy_core::activity_hub::ActivityHubEvent;
    use xlqy_core::world::{ItemInstance, WorldSnapshot};
    use xlqy_core::UiEvent;

    let mut world = WorldSnapshot::default();
    world.char.gold = 2_000_000;
    world.char.numen = 50_000;
    // A piece without a level cannot be enhanced.
    let mut sword = xlqy_core::item_catalogue::ItemDef { name: "仙灵剑".into(), ..Default::default() };
    sword.req.level = 60;
    world.item_defs = vec![sword].into();
    world.equip.push(ItemInstance {
        i: 0,
        name: "仙灵剑".into(),
        item_class: 3,
        enchant: 2,
        equippable: true,
        equip_slot: 0,
        ..Default::default()
    });
    world.equip.push(ItemInstance {
        i: 9,
        name: "雪刃虎".into(),
        pet_name: "出战虎".into(),
        pet_level: 40,
        pet_life: 5000,
        item_class: 3,
        enchant: 1,
        equippable: true,
        equip_slot: 8,
        ..Default::default()
    });
    world.bag.push(ItemInstance {
        i: 3,
        name: "齐天大圣".into(),
        pet_name: "背包大圣".into(),
        pet_level: 50,
        pet_life: 8000,
        item_class: 4,
        enchant: 3,
        equippable: true,
        equip_slot: 8,
        ..Default::default()
    });
    world.bag.push(ItemInstance {
        i: 4,
        name: "耀仙".into(),
        item_class: 3,
        mount_tier: 2,
        equippable: true,
        equip_slot: 7,
        ..Default::default()
    });
    for (slot, name, qty) in [(10, "强化宝石", 20), (11, "兽魂石", 10), (12, "灵泉露", 2), (13, "坐骑灵羽", 20)] {
        world.bag.push(ItemInstance {
            i: slot,
            name: name.into(),
            qty,
            ..Default::default()
        });
    }

    let mut renderer = EguiSoftwareRenderer::new();
    let mut state = V3HudState::default();
    state.open_workshop(3);
    let mut rects = Vec::new();

    // 1. Equip tab renders cast-bar enhance & auto-enhance controls (zero 锻造神器).
    let (_, tree_eq, _) = renderer.render_frame(vec![], None, |ctx, plane, ev, tr| {
        super::draw_with_world(ctx, plane, Some(&world), None, 2_000_000, None, 1.0, &mut state, &mut rects, ev, tr);
    });
    let enh_node = tree_eq
        .nodes
        .iter()
        .find(|n| n.id == "v3.workshop.equip.enhance_once")
        .expect("enhance_once button");
    let r = enh_node.rect.expect("rect");
    let click_pos = egui::pos2((r.x as f32 + r.width as f32 * 0.5) / 100.0, (r.y as f32 + r.height as f32 * 0.5) / 100.0);
    for step in [None, Some(true), Some(false)] {
        let mut evs = vec![egui::Event::PointerMoved(click_pos)];
        if let Some(pressed) = step {
            evs.push(egui::Event::PointerButton {
                pos: click_pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        let _ = renderer.render_frame(evs, None, |ctx, plane, ev, tr| {
            super::draw_with_world(ctx, plane, Some(&world), None, 2_000_000, None, 1.0, &mut state, &mut rects, ev, tr);
        });
    }
    assert!(state.forge.cast.is_some(), "clicking 读条强化一次 must start forge cast bar");

    // Advance time past 0.75s cast bar -> dispatches authentic workshop:enhance:equip:0!
    let (_, _, fired) = renderer.render_frame(vec![], None, |ctx, plane, ev, tr| {
        super::draw_with_world(ctx, plane, Some(&world), None, 2_000_000, None, 1.80, &mut state, &mut rects, ev, tr);
    });
    assert!(
        fired.iter().any(|e| matches!(
            e,
            UiEvent::ActivityHub(ActivityHubEvent::OpenAmbassadorPage(cmd)) if cmd == "workshop:enhance:equip:0:2:仙灵剑"
        )),
        "cast bar completion must dispatch workshop:enhance:equip:0"
    );

    // 2. Pet & Mount tab selects BAGGED pet (bag:3) & dispatches pet_aptitude:bag:3 and pet_spring:dew:bag:3!
    state.open_workshop_pet_mount(crate::screen_ui::v3_panels::WorkshopTarget::Bag(3));
    let (_, tree_pet, _) = renderer.render_frame(vec![], None, |ctx, plane, ev, tr| {
        super::draw_with_world(ctx, plane, Some(&world), None, 2_000_000, None, 2.0, &mut state, &mut rects, ev, tr);
    });
    let apt_node = tree_pet
        .nodes
        .iter()
        .find(|n| n.id == "v3.workshop.pet.aptitude")
        .expect("pet aptitude button");
    let ar = apt_node.rect.expect("rect");
    let apt_pos = egui::pos2((ar.x as f32 + ar.width as f32 * 0.5) / 100.0, (ar.y as f32 + ar.height as f32 * 0.5) / 100.0);
    let mut pet_evs = Vec::new();
    for step in [None, Some(true), Some(false)] {
        let mut evs = vec![egui::Event::PointerMoved(apt_pos)];
        if let Some(pressed) = step {
            evs.push(egui::Event::PointerButton {
                pos: apt_pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        let (_, _, out) = renderer.render_frame(evs, None, |ctx, plane, ev, tr| {
            super::draw_with_world(ctx, plane, Some(&world), None, 2_000_000, None, 2.0, &mut state, &mut rects, ev, tr);
        });
        pet_evs.extend(out);
    }
    assert!(
        pet_evs.iter().any(|e| matches!(
            e,
            UiEvent::ActivityHub(ActivityHubEvent::OpenAmbassadorPage(cmd)) if cmd == "workshop:pet_aptitude:bag:3"
        )),
        "pet aptitude on bagged pet must target bag:3, not equipped slot"
    );

    // 3. Selecting BAGGED mount (bag:4) dispatches mount_tier:bag:4!
    state.open_workshop_pet_mount(crate::screen_ui::v3_panels::WorkshopTarget::Bag(4));
    let (_, tree_m, _) = renderer.render_frame(vec![], None, |ctx, plane, ev, tr| {
        super::draw_with_world(ctx, plane, Some(&world), None, 2_000_000, None, 2.5, &mut state, &mut rects, ev, tr);
    });
    let mt_node = tree_m
        .nodes
        .iter()
        .find(|n| n.id == "v3.workshop.mount.tier_up")
        .expect("mount tier button");
    let mr = mt_node.rect.expect("rect");
    let mt_pos = egui::pos2((mr.x as f32 + mr.width as f32 * 0.5) / 100.0, (mr.y as f32 + mr.height as f32 * 0.5) / 100.0);
    let mut mount_evs = Vec::new();
    for step in [None, Some(true), Some(false)] {
        let mut evs = vec![egui::Event::PointerMoved(mt_pos)];
        if let Some(pressed) = step {
            evs.push(egui::Event::PointerButton {
                pos: mt_pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        let (_, _, out) = renderer.render_frame(evs, None, |ctx, plane, ev, tr| {
            super::draw_with_world(ctx, plane, Some(&world), None, 2_000_000, None, 2.5, &mut state, &mut rects, ev, tr);
        });
        mount_evs.extend(out);
    }
    assert!(
        mount_evs.iter().any(|e| matches!(
            e,
            UiEvent::ActivityHub(ActivityHubEvent::OpenAmbassadorPage(cmd)) if cmd == "workshop:mount_tier:bag:4"
        )),
        "mount tier on bagged mount must target bag:4, not equipped slot"
    );
}

/// Only 8 gems had a place, and 7 of the 19 were not in the list at all.
#[test]
fn every_gem_has_a_button_inside_the_workshop() {
    use xlqy_core::world::{ItemInstance, WorldSnapshot};

    // Arrange: a worn piece and one of each gem.
    let mut world = WorldSnapshot::default();
    world.equip.push(ItemInstance {
        i: 0,
        name: "仙灵剑".into(),
        item_class: 3,
        equippable: true,
        ..Default::default()
    });
    let gems: Vec<_> = xlqy_core::v3_ui::inlay_gems().collect();
    world.bag = (10..)
        .zip(&gems)
        .map(|(i, gem)| ItemInstance { i, name: gem.name.into(), qty: 1, ..Default::default() })
        .collect();
    let mut state = V3HudState::default();
    state.open_workshop(3);
    state.workshop_equip_subtab = 1;
    let mut rects = Vec::new();

    // Act
    let (_, tree, _) = EguiSoftwareRenderer::new().render_frame(vec![], None, |ctx, plane, ev, tr| {
        super::draw_with_world(ctx, plane, Some(&world), None, 0, None, 1.0, &mut state, &mut rects, ev, tr);
    });

    // Assert
    let place = |id: &str| {
        let node = tree.nodes.iter().find(|node| node.id == id);
        node.and_then(|node| node.rect).unwrap_or_else(|| panic!("{id} is not shown"))
    };
    let window = place(super::PARENT);
    assert_eq!(gems.len(), 19);
    for gem in gems {
        let button = place(&format!("v3.workshop.inlay.apply.{}", gem.stat));
        assert!(button.y + button.height < window.y + window.height, "{} hangs out", gem.name);
    }
}
