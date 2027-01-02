use super::*;
use crate::ui;
use glam::Vec2;
use godot::builtin::Color;
use xlqy_core::EntityInteraction;
use xlqy_core::MonsterGrade;

#[test]
fn monster_label_includes_wuxing_and_grade_colors_match_web() {
    let mut ent = ui::Entity::default();
    ent.id = "npc/1".into();
    ent.name = "赤血蝶".into();
    ent.kind = "enemy".into();
    ent.hp = 100;
    ent.hp_max = 100;
    ent.wu_xing = 4; // 火
    ent.monster_grade = MonsterGrade::White;
    assert_eq!(entity_label(&ent).as_deref(), Some("赤血蝶[火]"));
    assert_eq!(name_color(&ent), Color::WHITE);

    ent.monster_grade = MonsterGrade::Green;
    assert_eq!(name_color(&ent), rgb8(50, 255, 50));
    ent.monster_grade = MonsterGrade::Blue;
    assert_eq!(name_color(&ent), rgb8(50, 200, 255));
    ent.monster_grade = MonsterGrade::Purple;
    assert_eq!(name_color(&ent), rgb8(250, 100, 255));
    ent.monster_grade = MonsterGrade::Gold;
    assert_eq!(name_color(&ent), rgb8(255, 200, 50));
}

#[test]
fn talk_npc_is_yellow_pet_shows_owner_and_player_shows_pk_suffix() {
    let mut npc = ui::Entity::default();
    npc.name = "欧冶子".into();
    npc.kind = "npc".into();
    npc.interaction = EntityInteraction::Talk;
    assert_eq!(entity_label(&npc).as_deref(), Some("欧冶子"));
    assert_eq!(name_color(&npc), rgb8(255, 255, 0));

    let mut pet = ui::Entity::default();
    pet.name = "雪刃虎".into();
    pet.kind = "pet".into();
    pet.owner_name = "少侠".into();
    pet.monster_grade = MonsterGrade::Gold;
    assert_eq!(entity_label(&pet).as_deref(), Some("雪刃虎[少侠]"));
    assert_eq!(name_color(&pet), rgb8(255, 200, 50));

    let mut p = ui::Entity::default();
    p.name = "狂刀客".into();
    p.kind = "player".into();
    p.pk = 2;
    p.honor = 25;
    assert_eq!(entity_label(&p).as_deref(), Some("狂刀客[仇杀]"));
    assert_eq!(name_color(&p), rgb8(255, 0, 0));
}

#[test]
fn remote_state_machine_maps_walk_mount_and_one_shot_attack() {
    let mut m = ui::Entity::default();
    m.id = "npc/wolf".into();
    m.kind = "enemy".into();
    m.hp = 80;
    m.hp_max = 100;
    m.state = 2; // 跑步 (was previously mis-mapped to 攻01!)
    assert_eq!(remote_action_select(&m), Some("跑步"));

    m.state = 7; // 攻击
    assert_eq!(remote_action_select(&m), Some("攻击"));

    let mut rider = ui::Entity::default();
    rider.kind = "player".into();
    rider.state = 4;
    assert_eq!(remote_action_select(&rider), Some("骑站"));
    rider.state = 5;
    assert_eq!(remote_action_select(&rider), Some("骑行"));

    let (loc_act, _) = local_action(LocalPoseInput {
        dead: false,
        on_sale: false,
        mounted: true,
        moving: true,
        preparation_action: None,
        act: "",
    });
    assert_eq!(loc_act, "骑行");
}

#[test]
fn hurt_state_emits_killing_blow_and_exp_bitmap_glyphs() {
    let mut hs = HurtState::default();
    hs.observe_life(
        "npc/1",
        100,
        HurtOwner::Monster,
        Vec2::new(200.0, 300.0),
        None,
    );
    hs.observe_life(
        "npc/1",
        0,
        HurtOwner::Monster,
        Vec2::new(200.0, 300.0),
        Some(135),
    );
    assert_eq!(hs.floaters.len(), 1);
    assert_eq!(hs.floaters[0].value, 135);
    assert_eq!(hs.floaters[0].kind, ACTOR_DAMAGE);
    let glyphs = hurt_layout(&hs.floaters[0], 0.0);
    assert_eq!(glyphs.len(), 3);
    assert_eq!(
        glyph_path(&glyphs[0]),
        "assets/ui/hurt-numbers/digits-4_f001.png"
    );

    hs.observe_exp(1000, Vec2::new(200.0, 300.0));
    hs.observe_exp(1050, Vec2::new(200.0, 300.0));
    assert_eq!(hs.floaters.len(), 2);
    assert!(!hs.floaters[0].critical);
    let exp_glyphs = hurt_layout(&hs.floaters[1], 0.0);
    assert_eq!(exp_glyphs.len(), 3); // '5', '0', exp-label
    assert_eq!(
        glyph_path(exp_glyphs.last().unwrap()),
        "assets/ui/hurt-numbers/exp-label_f000.png"
    );

    // Critical damage floater is flagged and magnified larger than normal damage.
    hs.observe_life(
        "npc/boss",
        1000,
        HurtOwner::Monster,
        Vec2::new(200.0, 300.0),
        None,
    );
    hs.mark_critical("npc/boss");
    hs.observe_life(
        "npc/boss",
        400,
        HurtOwner::Monster,
        Vec2::new(200.0, 300.0),
        None,
    );
    let crit = hs.floaters.last().unwrap();
    assert!(crit.critical);
    assert_eq!(crit.value, 600);
    assert!(magnify(crit, 0.0).0 > DAMAGE_MAGNIFY);
}

#[test]
fn overlay_frame_top_uses_per_direction_first_frame_offset_and_corpse_fade_expires() {
    let mut sp = ui::Sprite::default();
    sp.cy = 72.0;
    sp.dirs = 8;
    sp.first_frame_offset_y_by_direction = vec![14.0, 12.0, 10.0, 8.0, 6.0, 8.0, 10.0, 12.0];
    let top_south = overlay_frame_top(Vec2::new(400.0, 500.0), Some(&sp), 0, Some("站立"));
    let top_north = overlay_frame_top(Vec2::new(400.0, 500.0), Some(&sp), 4, Some("站立"));
    assert_eq!(top_south, 500.0 - 72.0 + 14.0);
    assert_eq!(top_north, 500.0 - 72.0 + 6.0);

    let mut cf = CorpseFadeTracker::default();
    assert_eq!(
        cf.observe("npc/1", 1, true, 1000),
        CorpsePresentation::Opaque
    );
    assert_eq!(
        cf.observe("npc/1", 8, true, 1200),
        CorpsePresentation::Fading(31.0 / 32.0)
    );
    assert_eq!(
        cf.observe("npc/1", 8, true, 1200 + 30 * 40),
        CorpsePresentation::Removed
    );
}

#[test]
fn one_shot_attack_expires_cleanly_back_to_stand_and_painter_order_layers_effects() {
    let mut sp = ui::Sprite::default();
    sp.frames = 6;
    sp.frame_ms = 80;
    sp.actions.push(ui::SpriteAction {
        name: "攻击".into(),
        frames: 6,
        frame_ms: 80,
        ..Default::default()
    });
    sp.actions.push(ui::SpriteAction {
        name: "站立".into(),
        frames: 4,
        frame_ms: 120,
        ..Default::default()
    });
    let mut m = ui::Entity::default();
    m.id = "npc/wolf".into();
    m.kind = "enemy".into();
    m.hp = 80;
    m.hp_max = 100;
    m.state = 7;
    m.sprite = Some(sp);

    let mut clips = OneShotClips::default();
    let (act0, f0) = remote_pose(&m, 0, &mut clips, 1_000);
    assert_eq!((act0, f0), (Some("攻击"), Some(0)));
    // After 6 * 80 = 480ms, the one-shot attack finishes and returns to idle 站立!
    let (act_after, f_after) = remote_pose(&m, 520, &mut clips, 1_520);
    assert_eq!(act_after, None);
    assert!(f_after.is_some());

    let ordered = source_painter_order([
        WorldDrawable {
            quad: source_quad_at(300, 420),
            kind: DrawableKind::LocalPlayer,
        },
        WorldDrawable {
            quad: source_quad_at(300, 380),
            kind: DrawableKind::RemoteActor(0),
        },
    ]);
    assert_eq!(ordered[0].kind, DrawableKind::RemoteActor(0));
    assert_eq!(ordered[1].kind, DrawableKind::LocalPlayer);

    let layered = layer_effects_into_order(
        ordered,
        [
            (
                source_quad_at(300, 420),
                Some(EffectOwnerLayer {
                    owner: DrawableKind::LocalPlayer,
                    behind: true,
                }),
            ),
            (
                source_quad_at(300, 420),
                Some(EffectOwnerLayer {
                    owner: DrawableKind::LocalPlayer,
                    behind: false,
                }),
            ),
        ],
    );
    assert_eq!(
        layered,
        vec![
            OrderedItem::World(DrawableKind::RemoteActor(0)),
            OrderedItem::Vfx(0),
            OrderedItem::World(DrawableKind::LocalPlayer),
            OrderedItem::Vfx(1),
        ]
    );
}

#[test]
fn transmogged_pet_dual_identity_tag_matches_desktop_rules() {
    let mut pet = ui::Entity {
        kind: "pet".into(),
        name: "齐天大圣".into(),
        owner_name: "少侠".into(),
        pet_species: "齐天大圣".into(),
        transmog_skin: "冬之仙子".into(),
        ..Default::default()
    };
    assert_eq!(entity_label(&pet).as_deref(), Some("齐天大圣[少侠]"));
    assert_eq!(pet_transmog_tag(&pet).as_deref(), Some("[幻·冬之仙子]"));

    pet.name = "小乖乖".into();
    assert_eq!(entity_label(&pet).as_deref(), Some("小乖乖[少侠]"));
    assert_eq!(
        pet_transmog_tag(&pet).as_deref(),
        Some("[本体:齐天大圣 · 幻:冬之仙子]")
    );

    pet.transmog_skin.clear();
    assert_eq!(pet_transmog_tag(&pet), None);
}
