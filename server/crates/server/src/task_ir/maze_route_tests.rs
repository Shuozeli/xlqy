//! 黄鹤楼地宫 end to end through the compiled source scripts: `talk\杭州城\
//! 詹天师.txt` -> `task\活动\詹天师奖励.txt` (sets `$迷宫时间`, drops the player
//! in 地离 or 天乾), then every door `trap\华中\江陵府\<room>\<room><五行>.txt`
//! sets `$迷宫传送` and `RunTask`s `task\活动\迷宫活动.txt`, whose `mgcs`
//! routes on the global `$迷宫走法` set by the minute script's `MiGong`.
//! Door quads are the production `data/maps/interactions/catalogue.json`
//! regions, so `SpcInTrap` sees the same geometry as the live server.

use super::*;
use chrono::TimeZone;
use xlqy3_shared::models::AscClass;

const PLAYER: &str = "迷宫测试者";
const MAZE_STAND: (u16, u16) = (1878, 1015);
const ENTRY_STAND: (u16, u16) = (2103, 454);
const HALL_STAND: (u16, u16) = (1461, 1202);
const HANGZHOU_STAND: (u16, u16) = (7094, 7366);

/// `mgcs` with `$迷宫走法 == 2` (地福日): the only door out of each room
/// that advances, from each of the two 詹天师 entry rooms to 伏羲殿.
const ROUTE_2_FROM_TIAN_QIAN: [(&str, &str, &str); 9] = [
    ("天乾", "木", "天坤"),
    ("天坤", "水", "天震"),
    ("天震", "土", "天巽"),
    ("天巽", "土", "天离"),
    ("天离", "金", "天坎"),
    ("天坎", "火", "天艮"),
    ("天艮", "水", "天兑"),
    ("天兑", "木", "伏羲殿"),
    ("", "", ""),
];
const ROUTE_2_FROM_DI_LI: [(&str, &str, &str); 9] = [
    ("地离", "金", "地坎"),
    ("地坎", "火", "地震"),
    ("地震", "土", "地兑"),
    ("地兑", "木", "地乾"),
    ("地乾", "木", "地巽"),
    ("地巽", "土", "地坤"),
    ("地坤", "水", "地艮"),
    ("地艮", "水", "伏羲殿"),
    ("", "", ""),
];

struct Maze {
    world: crate::world::World,
    ir: TaskIrCatalogue,
    objectives: crate::task_objectives::TaskObjectiveCatalogue,
    items: crate::items::ItemCatalogue,
    skills: crate::skills::SkillCatalogue,
    portals: crate::teleport::SourcePortalCatalogue,
    door_quads: HashMap<String, Vec<(i64, i64)>>,
    now_ms: u64,
}

fn data_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

/// Production data; the global `m_VarList` holds `$迷宫走法 = route`, and the
/// server clock is Sunday 2026-11-22 10:30 local.
fn maze(route: i32) -> Maze {
    let data = data_dir();
    let mut world = crate::world::World::new(
        crate::world::load_npc_templates(&data).expect("NPC templates"),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::load(&data),
        crate::mounts::MountCatalogue::default(),
    );
    crate::world::load_and_spawn_all_maps(&mut world, &data).expect("spawn source maps");
    world.source_death_scripts =
        crate::death_scripts::SourceDeathScriptCatalogue::load(&data).expect("death scripts");
    world
        .source_death_scripts
        .source_variables_mut()
        .insert("迷宫走法".into(), route.to_string());
    let catalogue: serde_json::Value = serde_json::from_slice(
        &std::fs::read(data.join("maps/interactions/catalogue.json")).expect("interactions"),
    )
    .expect("interaction JSON");
    let door_quads = catalogue["regions"]
        .as_array()
        .expect("regions")
        .iter()
        .map(|region| {
            let script = region["script"].as_str().expect("script").to_string();
            let quad = region["quad"]
                .as_array()
                .expect("quad")
                .iter()
                .map(|point| (point[0].as_i64().expect("x"), point[1].as_i64().expect("y")))
                .collect();
            (script, quad)
        })
        .collect();
    let sunday = chrono::Local
        .with_ymd_and_hms(2026, 11, 22, 10, 30, 0)
        .single()
        .expect("unambiguous Sunday");
    Maze {
        world,
        ir: TaskIrCatalogue::load(&data).expect("task IR"),
        objectives: crate::task_objectives::TaskObjectiveCatalogue::load(&data)
            .expect("objectives"),
        items: crate::items::ItemCatalogue::load(&data).expect("items"),
        skills: crate::skills::SkillCatalogue::load(&data),
        portals: crate::teleport::SourcePortalCatalogue::load(&data).expect("portals"),
        door_quads,
        now_ms: u64::try_from(sunday.timestamp_millis()).expect("positive time"),
    }
}

fn player() -> PlayerState {
    PlayerState {
        name: PLAYER.into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "杭州城".into(),
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 90,
            ..Default::default()
        },
        profile: xlqy3_shared::models::PlayerProfile {
            asc_class: AscClass::Third,
            ..Default::default()
        },
        ..PlayerState::default()
    }
}

#[derive(Default)]
struct Outcome {
    world_actions: Vec<TaskWorldAction>,
    system_messages: Vec<String>,
}

impl Outcome {
    fn world_messages(&self) -> Vec<&str> {
        self.world_actions
            .iter()
            .filter_map(|action| match action {
                TaskWorldAction::WorldMessage { text } => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }

    fn spawned(&self) -> Vec<(&str, &str)> {
        self.world_actions
            .iter()
            .filter_map(|action| match action {
                TaskWorldAction::Spawn(intent) => match &intent.location {
                    crate::death_scripts::SourceSpawnLocation::RandomMap { map_id } => {
                        Some((map_id.as_str(), intent.npc_name.as_str()))
                    }
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }
}

impl Maze {
    /// Run one source script to completion, choosing `label` at any menu,
    /// then publish its world actions like the session does.
    fn run(
        &mut self,
        script_id: &str,
        npc_id: String,
        player: &mut PlayerState,
        label: &str,
    ) -> Outcome {
        let script = self
            .ir
            .script(script_id)
            .unwrap_or_else(|| panic!("missing {script_id}"))
            .clone();
        let mut session = TaskDialogueSession::new(&script, npc_id, player).expect("session");
        session.apply_source_unix_ms(self.now_ms);
        let mut outcome = Outcome::default();
        let mut advance = {
            let runtime = TaskRuntime {
                objectives: Some(&self.objectives),
                items: Some(&self.items),
                skills: Some(&self.skills),
                ir: Some(&self.ir),
                maps: Some(&self.world.maps),
                portals: Some(&self.portals),
                rewards: Some(&mut self.world.source_death_scripts),
                ..TaskRuntime::default()
            };
            session.start_inner(player, runtime).expect("start script")
        };
        for _ in 0..16 {
            outcome
                .world_actions
                .extend(std::mem::take(&mut advance.world_actions));
            outcome
                .system_messages
                .extend(std::mem::take(&mut advance.effects.system_messages));
            if advance.complete {
                break;
            }
            let Some(S2cMsg::DialogueNode {
                interaction_id,
                node_id,
                kind,
                choices,
                ..
            }) = advance.message.as_ref()
            else {
                panic!("unexpected step: {:#?}", advance.message);
            };
            let (response, choice) = match kind {
                DialogueNodeKind::Choice | DialogueNodeKind::ChoiceTable => {
                    let choice = choices
                        .iter()
                        .find(|choice| choice.label == label)
                        .unwrap_or_else(|| panic!("no '{label}' in {choices:#?}"));
                    (DialogueResponseKind::Choose, choice.id.clone())
                }
                _ => (DialogueResponseKind::Continue, String::new()),
            };
            let (interaction_id, node_id) = (interaction_id.clone(), node_id.clone());
            let runtime = TaskRuntime {
                objectives: Some(&self.objectives),
                items: Some(&self.items),
                skills: Some(&self.skills),
                ir: Some(&self.ir),
                maps: Some(&self.world.maps),
                portals: Some(&self.portals),
                rewards: Some(&mut self.world.source_death_scripts),
                ..TaskRuntime::default()
            };
            advance = session
                .respond_inner(
                    &interaction_id,
                    &node_id,
                    response,
                    &choice,
                    "",
                    player,
                    runtime,
                )
                .expect("advance script");
        }
        assert!(advance.complete, "{script_id} did not finish");
        self.world
            .publish_task_world_actions(outcome.world_actions.clone());
        outcome
    }

    /// Talk to 杭州城 詹天师 and accept ("正是，你是？").
    fn enter(&mut self, player: &mut PlayerState) -> Outcome {
        let master = self.world.maps["杭州城"]
            .npcs
            .iter()
            .find(|npc| npc.template.name == "詹天师")
            .expect("詹天师 is placed in 杭州城")
            .clone();
        player.location.x = master.x + 40;
        player.location.y = master.y + 20;
        self.run(r"talk\杭州城\詹天师.txt", master.id, player, "正是，你是？")
    }

    /// Stand inside `<room><element>`'s door quad on `room` and trigger it.
    fn door(&mut self, player: &mut PlayerState, room: &str, door: &str) -> Outcome {
        let script = format!(r"\trap\华中\江陵府\{room}\{door}.txt");
        let quad = &self.door_quads[&script];
        player.location.map = room.into();
        player.location.x =
            u16::try_from(quad.iter().map(|point| point.0).sum::<i64>() / 4).unwrap();
        player.location.y =
            u16::try_from(quad.iter().map(|point| point.1).sum::<i64>() / 4).unwrap();
        let id = script.trim_start_matches('\\').to_string();
        self.run(&id, format!("client-trap/{room}/{door}"), player, "")
    }

    fn global(&self, name: &str) -> i32 {
        self.world
            .source_death_scripts
            .source_variables()
            .get(name)
            .and_then(|value| value.parse().ok())
            .unwrap_or(0)
    }

    fn count(&self, map: &str, npc: &str) -> usize {
        self.world.maps[map]
            .npcs
            .iter()
            .filter(|candidate| candidate.template.name == npc)
            .count()
    }
}

fn at(player: &PlayerState) -> (&str, u16, u16) {
    (
        player.location.map.as_str(),
        player.location.x,
        player.location.y,
    )
}

/// Enter through 詹天师 and walk the route-2 doors down to 伏羲殿.
fn walk_to_fuxi_hall(maze: &mut Maze, player: &mut PlayerState) -> Vec<Outcome> {
    maze.enter(player);
    let route = match player.location.map.as_str() {
        "天乾" => ROUTE_2_FROM_TIAN_QIAN,
        "地离" => ROUTE_2_FROM_DI_LI,
        other => panic!("詹天师 sent the player to {other}"),
    };
    let mut outcomes = Vec::new();
    for (room, element, next) in route.into_iter().filter(|step| !step.0.is_empty()) {
        assert_eq!(player.location.map, room);
        outcomes.push(maze.door(player, room, &format!("{room}{element}")));
        assert_eq!(player.location.map, next, "door {room}{element}");
    }
    outcomes
}

#[test]
fn zhan_tianshi_announces_the_route_and_drops_the_player_in_an_entry_room() {
    // Arrange
    let mut maze = maze(2);
    let mut player = player();

    // Act
    let outcome = maze.enter(&mut player);

    // Assert
    assert!(
        matches!(player.location.map.as_str(), "天乾" | "地离"),
        "{}",
        player.location.map
    );
    assert_eq!((player.location.x, player.location.y), ENTRY_STAND);
    assert_eq!(outcome.system_messages, ["今天是地福日！"]);
    assert_eq!(crate::task_state::source_log(&player, "迷宫时间"), 2);
}

#[test]
fn correct_route_two_doors_reach_fuxi_hall_and_spawn_the_abyss_ghost() {
    // Arrange
    let mut maze = maze(2);
    let mut player = player();

    // Act
    let outcomes = walk_to_fuxi_hall(&mut maze, &mut player);

    // Assert
    assert_eq!(at(&player), ("伏羲殿", HALL_STAND.0, HALL_STAND.1));
    let last = outcomes.last().expect("eight doors");
    assert_eq!(last.spawned(), [("伏羲殿", "深渊鬼魅")]);
    assert_eq!(
        last.world_messages(),
        ["『迷宫测试者』第一个进入伏羲殿，伏羲殿出现深渊鬼魅。"]
    );
    assert_eq!(maze.count("伏羲殿", "深渊鬼魅"), 1);
    assert_eq!(maze.global("迷宫出怪"), 1);
}

#[test]
fn fuxi_hall_doors_stay_shut_while_the_abyss_ghost_lives() {
    // Arrange
    let mut maze = maze(2);
    let mut player = player();
    walk_to_fuxi_hall(&mut maze, &mut player);

    // Act
    let outcome = maze.door(&mut player, "伏羲殿", "伏羲左");

    // Assert
    assert_eq!(outcome.system_messages, ["殿中还有深渊鬼魅没被杀死！"]);
    assert_eq!(player.location.map, "伏羲殿");
    assert_eq!(maze.global("迷宫出怪"), 1);
}

#[test]
fn fuxi_hall_door_after_the_kill_reaches_king_wen_hall_and_spawns_the_chests() {
    // Arrange: the dead script NPC leaves the map (MapInstance relive pass).
    let mut maze = maze(2);
    let mut player = player();
    walk_to_fuxi_hall(&mut maze, &mut player);
    maze.world
        .maps
        .get_mut("伏羲殿")
        .expect("伏羲殿")
        .npcs
        .retain(|npc| npc.template.name != "深渊鬼魅");

    // Act: mg20 is Random($r,3); 1 and 2 throw the player back to 天艮 or 地乾
    // at the entry stand, 3 opens 文王殿. Retry from the hall like a player.
    let mut bounced = Vec::new();
    let mut outcome = Outcome::default();
    for attempt in 0..200 {
        let door = if attempt % 2 == 0 {
            "伏羲左"
        } else {
            "伏羲右"
        };
        outcome = maze.door(&mut player, "伏羲殿", door);
        if player.location.map == "文王殿" {
            break;
        }
        bounced.push((
            player.location.map.clone(),
            player.location.x,
            player.location.y,
        ));
    }

    // Assert
    assert_eq!(at(&player), ("文王殿", HALL_STAND.0, HALL_STAND.1));
    assert!(bounced
        .iter()
        .all(|(map, x, y)| matches!(map.as_str(), "天艮" | "地乾") && (*x, *y) == ENTRY_STAND));
    assert_eq!(
        outcome.spawned(),
        [
            ("文王殿", "迷宫金宝箱"),
            ("文王殿", "迷宫银宝箱"),
            ("文王殿", "迷宫铜宝箱"),
        ]
    );
    assert_eq!(
        outcome.world_messages(),
        ["『迷宫测试者』第一个进入文王殿，伏羲殿出现迷宫金宝箱、银宝箱及铜宝箱。"]
    );
    assert_eq!(maze.global("迷宫出怪"), 2);
    for chest in ["迷宫金宝箱", "迷宫银宝箱", "迷宫铜宝箱"] {
        assert_eq!(maze.count("文王殿", chest), 1, "{chest}");
    }
}

#[test]
fn wrong_route_two_door_in_tian_kun_sends_the_player_back_to_tian_qian() {
    // Arrange: 天坤火 is `$迷宫传送 == 24`; 地福日 calls mg1 (天乾).
    let mut maze = maze(2);
    let mut player = player();
    maze.enter(&mut player);

    // Act
    maze.door(&mut player, "天坤", "天坤火");

    // Assert
    assert_eq!(at(&player), ("天乾", MAZE_STAND.0, MAZE_STAND.1));
    assert_eq!(crate::task_state::source_log(&player, "迷宫传送"), 0);
}

#[test]
fn wrong_route_two_door_in_tian_qian_drops_the_player_to_di_li() {
    // Arrange: 天乾金 is `$迷宫传送 == 11`; every route calls mg11 (地离).
    let mut maze = maze(2);
    let mut player = player();
    maze.enter(&mut player);

    // Act
    maze.door(&mut player, "天乾", "天乾金");

    // Assert
    assert_eq!(at(&player), ("地离", MAZE_STAND.0, MAZE_STAND.1));
}

#[test]
fn doors_do_nothing_before_the_minute_script_picks_a_route() {
    // Arrange: `$迷宫走法 == 0` falls through every `mgcs` branch.
    let mut maze = maze(0);
    let mut player = player();
    maze.enter(&mut player);

    // Act
    maze.door(&mut player, "天乾", "天乾木");

    // Assert
    assert_eq!(player.location.map, "天乾");
}

#[test]
fn first_door_without_zhan_tianshi_returns_the_player_to_hangzhou() {
    // Arrange: `mgrq` has no `$迷宫时间 == 2` for today yet.
    let mut maze = maze(2);
    let mut player = player();

    // Act
    maze.door(&mut player, "天乾", "天乾木");

    // Assert
    assert_eq!(at(&player), ("杭州城", HANGZHOU_STAND.0, HANGZHOU_STAND.1));
    assert_eq!(crate::task_state::source_log(&player, "迷宫时间"), 2);
}
