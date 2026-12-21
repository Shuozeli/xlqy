//! HUD 活动 shortcuts: `WelfareAction::OpenAmbassador` opens the 活动大使
//! menu at a page without the NPC; answers skip the presence check only for
//! such a remote conversation and keep every other validation.

use super::welfare_tests::{choose, dialogue_nodes, scene, send, statuses, Frame, Scene};
use super::*;
use xlqy3_shared::models::DialogueNodeKind;
use xlqy3_shared::welfare::{WelfareAction, WelfareResult};

/// Far outside the 活动大使's talk rectangle (it stands at 1000,1000).
const FAR: (u16, u16) = (6_000, 6_000);

fn open(page: &str) -> C2sMsg {
    C2sMsg::WelfareRequest {
        action: WelfareAction::OpenAmbassador,
        tier: 0,
        key: page.into(),
    }
}

async fn far_scene(points: u16) -> Scene {
    let mut scene = scene(points).await;
    (scene.player.x, scene.player.y) = FAR;
    scene
}

async fn open_dialogue(scene: &Scene) -> Option<String> {
    scene
        .world
        .lease()
        .await
        .ambassador_dialogues
        .get(&scene.player.name)
        .map(|dialogue| dialogue.interaction_id.clone())
}

#[tokio::test]
async fn the_main_shortcut_opens_the_full_menu_far_from_the_npc() {
    // Arrange
    let mut scene = far_scene(0).await;

    // Act
    let frames = send(&mut scene, open("main")).await;

    // Assert
    let nodes = dialogue_nodes(&frames);
    assert_eq!(nodes.len(), 1);
    let (_, node_id, kind, choices) = &nodes[0];
    assert_eq!(node_id, "ambassador/main");
    assert_eq!(*kind, DialogueNodeKind::ChoiceTable);
    let ids: Vec<_> = choices.iter().map(|choice| choice.id.as_str()).collect();
    assert_eq!(
        ids,
        ["daily", "afk", "weekly", "welfare", "goals", "tower", "calendar", "leave"]
    );
    assert!(statuses(&frames).is_empty());
}

#[tokio::test]
async fn the_welfare_shortcut_opens_that_page_directly() {
    // Arrange
    let mut scene = far_scene(40).await;

    // Act
    let frames = send(&mut scene, open("welfare")).await;

    // Assert
    let nodes = dialogue_nodes(&frames);
    assert_eq!(nodes.len(), 1);
    assert_eq!(nodes[0].1, "ambassador/welfare");
    let ids: Vec<_> = nodes[0].3.iter().map(|choice| choice.id.as_str()).collect();
    assert_eq!(ids, ["chest:0", "chest:1", "sign", "back"]);
}

#[tokio::test]
async fn a_remote_menu_claims_a_chest_without_walking_to_the_npc() {
    // Arrange
    let mut scene = far_scene(40).await;
    let opened = send(&mut scene, open("welfare")).await;
    let interaction = dialogue_nodes(&opened)[0].0.clone();

    // Act
    let claimed = send(
        &mut scene,
        choose(&interaction, "ambassador/welfare", "chest:1"),
    )
    .await;

    // Assert
    let status = statuses(&claimed);
    assert_eq!(status.len(), 1);
    assert_eq!(status[0].result, WelfareResult::Claimed);
    assert!(status[0].chests[1].claimed);
    assert_eq!(open_dialogue(&scene).await, Some(interaction));
}

#[tokio::test]
async fn a_remote_menu_navigates_back_to_main_and_on_to_another_page() {
    // Arrange
    let mut scene = far_scene(0).await;
    let opened = send(&mut scene, open("calendar")).await;
    let (interaction, node_id, ..) = dialogue_nodes(&opened)[0].clone();
    let main = send(
        &mut scene,
        C2sMsg::DialogueResponse {
            interaction_id: interaction.clone(),
            node_id,
            kind: xlqy3_shared::models::DialogueResponseKind::Continue,
            choice_id: String::new(),
            input_value: String::new(),
        },
    )
    .await;

    // Act
    let weekly = send(
        &mut scene,
        choose(&interaction, "ambassador/main", "weekly"),
    )
    .await;

    // Assert
    assert_eq!(dialogue_nodes(&main)[0].1, "ambassador/main");
    assert_eq!(dialogue_nodes(&weekly)[0].1, "ambassador/weekly");
}

#[tokio::test]
async fn an_npc_opened_menu_still_ends_when_the_player_is_out_of_range() {
    // Arrange
    let mut scene = scene(40).await;
    let npc_id = scene.npc_id.clone();
    let opened = send(&mut scene, C2sMsg::TalkToNpc { npc_id }).await;
    let interaction = dialogue_nodes(&opened)[0].0.clone();
    (scene.player.x, scene.player.y) = FAR;

    // Act
    let frames = send(
        &mut scene,
        choose(&interaction, "ambassador/main", "welfare"),
    )
    .await;

    // Assert
    assert_eq!(dialogue_nodes(&frames)[0].2, DialogueNodeKind::End);
    assert_eq!(open_dialogue(&scene).await, None);
}

#[tokio::test]
async fn unknown_and_leave_pages_fail_closed_with_a_status() {
    for page in ["", "nonsense", "leave", "spirit"] {
        // Arrange
        let mut scene = far_scene(0).await;

        // Act
        let frames = send(&mut scene, open(page)).await;

        // Assert
        assert!(dialogue_nodes(&frames).is_empty(), "page {page:?}");
        let status = statuses(&frames);
        assert_eq!(status.len(), 1, "page {page:?}");
        assert_eq!(status[0].result, WelfareResult::UnknownKey, "page {page:?}");
        assert_eq!(open_dialogue(&scene).await, None, "page {page:?}");
    }
}

#[tokio::test]
async fn a_dead_character_cannot_open_a_shortcut() {
    // Arrange
    let mut scene = far_scene(0).await;
    scene.player.dead = true;

    // Act
    let frames = send(&mut scene, open("welfare")).await;

    // Assert
    assert!(dialogue_nodes(&frames).is_empty());
    assert_eq!(statuses(&frames)[0].result, WelfareResult::Unavailable);
    assert_eq!(open_dialogue(&scene).await, None);
}

#[tokio::test]
async fn reopening_a_shortcut_turns_the_previous_conversation_stale() {
    // Arrange
    let mut scene = far_scene(40).await;
    let first = send(&mut scene, open("welfare")).await;
    let stale = dialogue_nodes(&first)[0].0.clone();
    let second = send(&mut scene, open("main")).await;
    let current = dialogue_nodes(&second)[0].0.clone();

    // Act
    let frames = send(&mut scene, choose(&stale, "ambassador/welfare", "chest:1")).await;

    // Assert
    assert_ne!(stale, current);
    assert!(statuses(&frames).is_empty());
    assert!(!frames.iter().any(|frame| matches!(
        frame,
        Frame::Message(S2cMsg::DialogueNode { interaction_id, .. }) if *interaction_id == stale
    )));
    assert!(scene.player.welfare.pending_grants.is_empty());
    assert_eq!(open_dialogue(&scene).await, Some(current));
}

#[tokio::test]
async fn direct_glass_daily_commission_and_activity_accept_never_open_dialogue() {
    let mut scene = far_scene(0).await;

    // 1. Direct single commission accept -> rolls & accepts commission[0] with zero dialogue.
    let frames_one = send(&mut scene, open("accept_commission:0")).await;
    assert!(dialogue_nodes(&frames_one).is_empty(), "single commission accept must not pop dialogue");
    assert_eq!(open_dialogue(&scene).await, None);
    if !scene.player.afk.commissions.is_empty() {
        assert!(scene.player.afk.commissions[0].accepted);
    }

    // 2. Direct accept_commissions -> accepts remaining commissions with zero dialogue.
    let frames_all = send(&mut scene, open("accept_commissions")).await;
    assert!(dialogue_nodes(&frames_all).is_empty(), "accept_commissions must not pop dialogue");
    assert_eq!(open_dialogue(&scene).await, None);
    assert!(scene.player.afk.commissions.iter().all(|c| c.accepted));

    // 3. Direct special activity offer accept ("activity:weekly/active") -> zero dialogue.
    let frames_act = send(&mut scene, open("activity:weekly/active")).await;
    assert!(dialogue_nodes(&frames_act).is_empty(), "activity accept must not pop dialogue");
    assert_eq!(open_dialogue(&scene).await, None);
    assert!(
        scene.player.afk.activities.iter().any(|t| t.id == "weekly/active"),
        "expected weekly/active to be directly accepted"
    );
}
