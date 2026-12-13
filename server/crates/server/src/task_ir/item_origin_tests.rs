//! Quick-bar teleport items reach their `\Task\特殊道具` follow-up (item_origin.rs).

use super::*;

struct Catalogues {
    ir: TaskIrCatalogue,
    objectives: crate::task_objectives::TaskObjectiveCatalogue,
    items: crate::items::ItemCatalogue,
    skills: crate::skills::SkillCatalogue,
    portals: crate::teleport::SourcePortalCatalogue,
    maps: HashMap<String, crate::world::MapInstance>,
}

impl Catalogues {
    fn load() -> Self {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        Self {
            ir: TaskIrCatalogue::load(&data).expect("task IR"),
            objectives: crate::task_objectives::TaskObjectiveCatalogue::load(&data)
                .expect("objectives"),
            items: crate::items::ItemCatalogue::load(&data).expect("items"),
            skills: crate::skills::SkillCatalogue::load(&data),
            portals: crate::teleport::SourcePortalCatalogue::load(&data).expect("portals"),
            maps: HashMap::new(),
        }
    }

    fn runtime(&self) -> TaskRuntime<'_> {
        TaskRuntime {
            objectives: Some(&self.objectives),
            items: Some(&self.items),
            crafting: None,
            skills: Some(&self.skills),
            ir: Some(&self.ir),
            online_players: None,
            maps: Some(&self.maps),
            portals: Some(&self.portals),
            passability: None,
            drops: None,
            flowers: None,
            rewards: None,
        }
    }
}

struct QuickUseOutcome {
    player: PlayerState,
    consumed_by_outer_use: Option<bool>,
    system_messages: Vec<String>,
}

/// Use `item` from quick slot 0 and answer each source choice with the
/// first label in `answers` that it offers, until the session completes.
fn use_from_quick_bar(item: &str, answers: &[&str]) -> QuickUseOutcome {
    use_quick_item(item, answers, |_| {})
}

fn use_quick_item(
    item: &str,
    answers: &[&str],
    prepare: impl FnOnce(&mut ItemSlot),
) -> QuickUseOutcome {
    let cats = Catalogues::load();
    let script = cats
        .ir
        .script(&format!(r"task\物品\{item}.txt"))
        .expect("selected item script");
    let mut selected_item = cats.items.new_slot(item, 1).expect("selected item");
    prepare(&mut selected_item);
    let mut player = PlayerState::default();
    player.inventory.quick[0] = Some(selected_item.clone());
    let intent = crate::inventory::ItemScriptUse {
        container: ItemContainer::Quick,
        slot: 0,
        selected_item,
        script_file: script.virtual_path.clone(),
        delay_ticks: 0,
    };
    let mut session =
        TaskDialogueSession::new_item_script(script, &player, &intent).expect("item session");
    let mut system_messages = Vec::new();
    let mut advance = session
        .start_inner(&mut player, cats.runtime())
        .expect("start item script");
    for _ in 0..16 {
        system_messages.extend(advance.effects.system_messages.iter().cloned());
        if advance.complete {
            break;
        }
        advance = match advance.message.as_ref() {
            Some(S2cMsg::ScreenFade { .. }) => {
                let now = Instant::now();
                let pending = session.pending_screen_fade.as_mut().expect("fade");
                pending.deadline = now;
                let (interaction, fade) = (pending.interaction_id.clone(), pending.fade_id.clone());
                match session
                    .acknowledge_screen_fade_inner(
                        &interaction,
                        &fade,
                        &mut player,
                        cats.runtime(),
                        now,
                    )
                    .expect("finish fade")
                {
                    ScreenFadeCompletion::Advanced(next) => next,
                    other => panic!("fade did not advance: {other:#?}"),
                }
            }
            Some(S2cMsg::DialogueNode {
                interaction_id,
                node_id,
                kind,
                choices,
                ..
            }) => {
                let (response, choice) = match kind {
                    DialogueNodeKind::Choice | DialogueNodeKind::ChoiceTable => {
                        let choice = choices
                            .iter()
                            .find(|choice| answers.contains(&choice.label.as_str()))
                            .unwrap_or_else(|| panic!("no scripted answer in {choices:#?}"));
                        (DialogueResponseKind::Choose, choice.id.clone())
                    }
                    _ => (DialogueResponseKind::Continue, String::new()),
                };
                session
                    .respond_inner(
                        interaction_id,
                        node_id,
                        response,
                        &choice,
                        "",
                        &mut player,
                        cats.runtime(),
                    )
                    .expect("answer item dialogue")
            }
            other => panic!("unexpected item dialogue step: {other:#?}"),
        };
    }
    assert!(advance.complete, "item session did not finish");
    QuickUseOutcome {
        player,
        consumed_by_outer_use: session.item_was_consumed(),
        system_messages,
    }
}

fn hangzhou(cats_portals: &crate::teleport::SourcePortalCatalogue) -> String {
    cats_portals
        .resolve_script_map(r"\map\华东\杭州城.map")
        .expect("selected Hangzhou map")
        .to_string()
}

#[test]
fn quick_bar_earth_scroll_teleports_and_keeps_the_reusable_scroll() {
    // Arrange
    let portals = Catalogues::load().portals;

    // Act
    let outcome = use_from_quick_bar("土地卷轴", &["我要去华东", "杭州城"]);

    // Assert
    assert!(
        !outcome.system_messages.iter().any(|m| m.contains("没有")),
        "quick-bar 土地卷轴 must not report a missing item: {:?}",
        outcome.system_messages
    );
    assert_eq!(outcome.player.map, hangzhou(&portals));
    assert_eq!((outcome.player.x, outcome.player.y), (8_350, 11_517));
    assert_eq!(outcome.consumed_by_outer_use, Some(false));
    assert_eq!(
        outcome.player.inventory.quick[0]
            .as_ref()
            .map(|item| (item.name.as_str(), item.quantity)),
        Some(("土地卷轴", 1)),
        "UseItem(0) without TakeItem keeps the reusable scroll"
    );
}

#[test]
fn quick_bar_earth_charm_teleports_and_consumes_the_used_quick_stack() {
    // Arrange
    let portals = Catalogues::load().portals;

    // Act
    let outcome = use_from_quick_bar("土地符", &["杭州城"]);

    // Assert
    assert!(
        !outcome.system_messages.iter().any(|m| m.contains("没有")),
        "quick-bar 土地符 must not report a missing item: {:?}",
        outcome.system_messages
    );
    assert_eq!(outcome.player.map, hangzhou(&portals));
    assert_eq!((outcome.player.x, outcome.player.y), (8_350, 11_517));
    assert!(
        outcome.player.inventory.quick[0].is_none(),
        "the follow-up TakeItem consumes the exact quick-bar stack"
    );
}

#[test]
fn a_package_bought_in_the_cash_shop_gives_bound_contents() {
    for bought in [true, false] {
        // Act
        let outcome = use_quick_item("强化礼包", &[], |item| {
            item.cash_shop = true;
            item.bound = bought;
            // A delivered item has its id; receiving the contents numbers
            // only the ones still without.
            item.source_instance_id = 1;
        });

        // Assert
        let contents: Vec<_> = outcome.player.inventory.bag.iter().flatten().collect();
        assert_eq!(contents.len(), 3, "强化宝石, 强化灵符, 强化幸运符");
        assert!(
            contents.iter().all(|item| item.bound == bought),
            "bought={bought}: {:?}",
            contents
                .iter()
                .map(|item| (&item.name, item.bound))
                .collect::<Vec<_>>()
        );
    }
}
