//! What the owner wants a companion for (2026-12-25): it goes for the monster
//! its owner attacks, takes the monster's blows and stays on it, whatever the
//! owner does meanwhile. World frames only, driven by a clock that stands
//! still between them.
use super::test_scene;
use crate::world::{
    decision_tick_in, tick_npc_movement_in, CombatSessionEvent, NpcAggroHit, NpcAttackKind, World,
};
use std::time::Duration;
use xlqy3_shared::models::{EntityState, NpcInstance, NpcTargetKind, PlayerState};

const FRAME: Duration = Duration::from_millis(40);

struct Fight {
    world: World,
    owner: PlayerState,
    monster: String,
    strikes: tokio::sync::mpsc::Receiver<CombatSessionEvent>,
    frames: u32,
}

impl Fight {
    /// The owner, his idle pet and summon, and a monster 192 pixels away.
    fn new() -> Self {
        let (mut world, owner, monster) = test_scene();
        world.simulation_clock = engine_clock::controlled_clock_start_paused(Some(1_000_000));
        let strikes = world.mailboxes.combat.open_owned(&owner.name);
        world.online.insert(owner.name.clone(), owner.clone());
        let map = world.maps.get_mut("test").unwrap();
        map.retain_npcs(|npc| !["other-pet", "dead-pet", "dying-pet"].contains(&npc.id.as_str()));
        let mut fight = Self {
            world,
            owner,
            monster,
            strikes,
            frames: 0,
        };
        for id in ["pet", "summon"] {
            fight.npc(id).owned_target_id.clear();
        }
        fight
    }

    /// Without the summon, where only the pet matters.
    fn pet_only() -> Self {
        let mut fight = Self::new();
        fight
            .world
            .maps
            .get_mut("test")
            .unwrap()
            .retain_npcs(|npc| npc.id != "summon");
        fight
    }

    fn npc(&mut self, id: &str) -> &mut NpcInstance {
        self.world
            .maps
            .get_mut("test")
            .unwrap()
            .find_npc_mut(id)
            .unwrap()
    }

    fn target_of(&mut self, id: &str) -> String {
        self.npc(id).owned_target_id.clone()
    }

    /// A monster that already fights the owner or one of his companions.
    fn attacker(&mut self, id: &str, x: u16, y: u16, target: NpcTargetKind) {
        let monster = self.monster.clone();
        let mut npc = self.npc(&monster).clone();
        npc.id = id.into();
        npc.x = x;
        npc.y = y;
        npc.template_mut().speed = 0;
        npc.target_player = "owner".into();
        npc.target_kind = target;
        npc.active_ai = true;
        self.world.maps.get_mut("test").unwrap().push_npc(npc);
    }

    fn click(&mut self, id: &str) {
        self.world.set_combat_object(&mut self.owner, "test", id);
    }

    fn owner_walks_to(&mut self, x: u16, y: u16) {
        (self.owner.x, self.owner.y) = (x, y);
        let online = self.world.online.get_mut("owner").unwrap();
        (online.x, online.y) = (x, y);
    }

    /// Movement frames alone, without the decisions made once a second.
    fn frames(&mut self, count: u32) {
        for _ in 0..count {
            self.world.simulation_clock.advance(FRAME).unwrap();
            self.frames += 1;
            tick_npc_movement_in(&mut self.world);
        }
    }

    /// Frames as the server runs them, with a decision every 25th.
    fn seconds(&mut self, count: u32) {
        for _ in 0..count * 25 {
            self.frames(1);
            if self.frames % 25 == 0 {
                decision_tick_in(&mut self.world);
            }
        }
    }

    /// The targets struck by the companions since the last call.
    fn strikes(&mut self) -> Vec<String> {
        std::iter::from_fn(|| self.strikes.try_recv().ok())
            .filter_map(|event| match event {
                CombatSessionEvent::OwnedSummonAttack(attack) => Some(attack.target_id),
                _ => None,
            })
            .collect()
    }
}

#[test]
fn a_clicked_monster_is_struck_as_soon_as_the_pet_reaches_it() {
    // Arrange
    let mut fight = Fight::pet_only();
    let monster = fight.monster.clone();
    fight.click(&monster);
    // Act: the pet walks 4 pixels a frame and has 112 to go.
    fight.frames(40);
    // Assert
    assert_eq!(fight.strikes(), [monster]);
}

#[test]
fn the_pet_strikes_at_most_once_a_second() {
    // Arrange
    let mut fight = Fight::pet_only();
    let monster = fight.monster.clone();
    fight.npc("pet").x = 300;
    fight.click(&monster);
    // Act
    fight.seconds(5);
    // Assert
    assert_eq!(fight.strikes().len(), 5);
}

#[test]
fn the_pet_stays_on_its_monster_when_the_owner_walks_away() {
    // Arrange
    let mut fight = Fight::pet_only();
    let monster = fight.monster.clone();
    fight.click(&monster);
    fight.seconds(2);
    fight.strikes();
    // Act: a click on the ground two screens away.
    fight.click("");
    fight.owner_walks_to(1_900, 1_100);
    fight.seconds(5);
    // Assert
    assert_eq!(fight.target_of("pet"), monster);
    assert_eq!(fight.strikes().len(), 5);
    assert!(fight.npc("pet").x.abs_diff(352) <= 80);
}

#[test]
fn the_pet_returns_when_the_owner_is_beyond_the_fighting_leash() {
    // Arrange
    let mut fight = Fight::pet_only();
    let monster = fight.monster.clone();
    fight.click(&monster);
    fight.seconds(2);
    // Act: a teleport on the same map.
    fight.click("");
    fight.owner_walks_to(3_000, 80);
    fight.seconds(1);
    // Assert
    assert_eq!(fight.target_of("pet"), "");
    assert!(fight.npc("pet").x.abs_diff(3_000) <= 128);
}

#[test]
fn the_pet_returns_to_an_owner_who_walked_away_once_the_monster_is_dead() {
    // Arrange
    let mut fight = Fight::pet_only();
    let monster = fight.monster.clone();
    fight.click(&monster);
    fight.seconds(2);
    fight.click("");
    fight.owner_walks_to(1_400, 80);
    fight.seconds(1);
    // Act
    let dead = fight.npc(&monster);
    dead.hp = 0;
    dead.state = EntityState::Dead;
    fight.seconds(2);
    // Assert
    assert_eq!(fight.target_of("pet"), "");
    assert!(fight.npc("pet").x.abs_diff(1_400) <= 128);
}

#[test]
fn after_a_kill_the_pet_takes_the_next_attacker_without_waiting_for_the_second() {
    // Arrange
    let mut fight = Fight::pet_only();
    let monster = fight.monster.clone();
    fight.npc("pet").owned_target_id = monster.clone();
    fight.attacker("npc/next", 224, 80, NpcTargetKind::Player);
    fight.frames(1);
    let dead = fight.npc(&monster);
    dead.hp = 0;
    dead.state = EntityState::Dead;
    // Act
    fight.frames(1);
    // Assert
    assert_eq!(fight.target_of("pet"), "npc/next");
}

#[test]
fn far_from_its_owner_the_pet_still_fights_what_attacks_it() {
    // Arrange
    let mut fight = Fight::pet_only();
    let monster = fight.monster.clone();
    fight.click(&monster);
    fight.seconds(2);
    fight.click("");
    fight.attacker("npc/next", 352, 96, NpcTargetKind::Pet);
    fight.owner_walks_to(1_400, 80);
    let dead = fight.npc(&monster);
    dead.hp = 0;
    dead.state = EntityState::Dead;
    fight.strikes();
    // Act
    fight.seconds(3);
    // Assert
    assert_eq!(fight.target_of("pet"), "npc/next");
    assert!(fight.strikes().len() >= 2);
}

#[test]
fn a_click_on_another_monster_sends_a_fighting_pet_there() {
    // Arrange
    let mut fight = Fight::pet_only();
    let monster = fight.monster.clone();
    fight.click(&monster);
    fight.seconds(1);
    fight.attacker("npc/other", 160, 200, NpcTargetKind::Pet);
    // Act
    fight.click("npc/other");
    // Assert
    assert_eq!(fight.target_of("pet"), "npc/other");
}

#[test]
fn a_dead_clicked_monster_does_not_hide_the_one_the_owner_strikes_now() {
    // Arrange
    let mut fight = Fight::pet_only();
    let monster = fight.monster.clone();
    fight.click(&monster);
    fight.attacker("npc/next", 224, 80, NpcTargetKind::Player);
    fight.npc("npc/next").target_player.clear();
    let dead = fight.npc(&monster);
    dead.hp = 0;
    dead.state = EntityState::Dead;
    fight.npc("pet").owned_target_id.clear();
    fight
        .world
        .online
        .get_mut("owner")
        .unwrap()
        .basic_attack_target = "npc/next".into();
    // Act
    fight.seconds(1);
    // Assert
    assert_eq!(fight.target_of("pet"), "npc/next");
    assert_eq!(fight.world.online["owner"].combat_object, "");
}

#[test]
fn a_monster_the_pet_cannot_reach_is_given_up_after_ten_seconds() {
    // Arrange: walls all around the monster.
    let mut fight = Fight::pet_only();
    let monster = fight.monster.clone();
    let mut cells = vec![0; 64 * 64];
    for (column, row) in (3..=8).flat_map(|column| (0..=5).map(move |row| (column, row))) {
        if column == 3 || column == 8 || row == 5 {
            cells[row * 64 + column] = crate::passability::MAP_OBST;
        }
    }
    fight
        .world
        .data_mut()
        .passability
        .insert_test_map("test", 64, 64, cells);
    fight.owner_walks_to(96, 80);
    fight.npc("pet").x = 96;
    fight.click(&monster);
    fight.click("");
    // Act
    fight.seconds(12);
    // Assert
    assert_eq!(fight.target_of("pet"), "");
    assert!(fight.strikes().is_empty());
}

#[test]
fn an_ordered_retreat_is_not_broken_off_by_the_monsters() {
    // Arrange
    let mut fight = Fight::pet_only();
    fight.attacker("npc/next", 224, 80, NpcTargetKind::Pet);
    fight.seconds(1);
    let owner = fight.owner.clone();
    // Act: Shift and a click on the ground.
    fight
        .world
        .control_companions(&owner, "test", super::Order::Move(160, 336))
        .unwrap();
    fight.seconds(1);
    // Assert
    assert_eq!(fight.target_of("pet"), "");
    assert!(fight.npc("pet").y > 80);
}

#[test]
fn both_companions_answer_a_monster_that_strikes_one_of_them() {
    for (struck, kind) in [
        ("pet", NpcTargetKind::Pet),
        ("summon", NpcTargetKind::Summon),
    ] {
        // Arrange
        let mut fight = Fight::new();
        fight.attacker("npc/biter", 180, 80, kind);
        let (x, y) = (fight.npc(struck).x, fight.npc(struck).y);
        let hit = NpcAggroHit {
            map_id: "test".into(),
            npc_id: "npc/biter".into(),
            npc_name: "enemy".into(),
            target_player: "owner".into(),
            target_kind: kind,
            target_entity_id: struck.into(),
            attack_kind: NpcAttackKind::Physical,
            ability: "普通攻击".into(),
            target_origin_x: x,
            target_origin_y: y,
        };
        let skills = crate::skills::SkillCatalogue::default();
        let mut rng = rand::rngs::mock::StepRng::new(0, 0);
        let map = fight.world.maps.get_mut("test").unwrap();
        // Act
        if kind == NpcTargetKind::Pet {
            let plan = map.prepare_owned_pet_hit(&hit, &skills, &mut rng).unwrap();
            assert!(map.commit_owned_pet_hit(plan));
        } else {
            assert!(map.apply_owned_entity_hit(&hit, &skills, &mut rng));
        }
        // Assert
        for id in ["pet", "summon"] {
            assert_eq!(fight.target_of(id), "npc/biter", "{struck} struck, {id}");
        }
    }
}

#[test]
fn a_monster_the_assistant_wants_to_catch_is_let_go() {
    // Arrange: it attacks the owner and stands beside the pet.
    let mut fight = Fight::pet_only();
    fight.attacker("npc/prey", 224, 80, NpcTargetKind::Player);
    fight.frames(1);
    let map = fight.world.maps.get_mut("test").unwrap();
    map.companions_notice("owner", "npc/prey");
    // Act
    let let_go = map.companions_let_go("owner", "npc/prey");
    fight.seconds(2);
    // Assert
    assert_eq!(let_go, 1);
    assert!(fight.strikes().is_empty());
}

/// A monster at 192, 80 that hates the pet, which is gone at the next second.
fn a_wounded_monster_whose_pet_fell(owner_x: u16) -> Fight {
    let mut fight = Fight::pet_only();
    fight.attacker("npc/boss", 192, 80, NpcTargetKind::Pet);
    let boss = fight.npc("npc/boss");
    boss.template_mut().life_max = 90_000;
    boss.hp = 30_000;
    fight.owner_walks_to(owner_x, 80);
    let pet = fight.npc("pet");
    pet.hp = 0;
    pet.state = EntityState::Dead;
    fight
}

#[test]
fn a_monster_turns_to_the_owner_when_the_pet_that_held_it_falls() {
    // Arrange
    let mut fight = a_wounded_monster_whose_pet_fell(400);
    // Act: longer than the ten seconds between two rests of idle monsters.
    fight.seconds(12);
    // Assert
    let boss = fight.npc("npc/boss");
    assert_eq!(boss.target_player, "owner");
    assert_eq!(boss.target_kind, NpcTargetKind::Player);
    assert_eq!(boss.hp, 30_000);
}

#[test]
fn a_monster_lets_go_when_the_pet_falls_and_its_owner_is_far_away() {
    // Arrange
    let mut fight = a_wounded_monster_whose_pet_fell(1_000);
    // Act
    fight.seconds(2);
    // Assert
    assert_eq!(fight.npc("npc/boss").target_player, "");
}
