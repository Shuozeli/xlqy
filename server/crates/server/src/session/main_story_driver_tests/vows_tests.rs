//! 结缘仙子 makes two a couple behind a fade, whose end a timer waits for.

use super::*;
use xlqy3_shared::models::{CoupleConsent, CouplePurpose};

const FAIRY: &str = "结缘仙子";
const HE: &str = "许愿的人";
const FLOWERS: &str = "并蒂莲";

/// Both have said yes and stand next to her.
async fn both_agreed(her: &str) -> Story {
    let now = std::time::Instant::now();
    let agrees_with = |other: &str| {
        Some(CoupleConsent {
            with: other.into(),
            purpose: CouplePurpose::Couple,
            asked: now,
            agreed: Some(now),
        })
    };
    let ready = |player: &mut PlayerState, other: &str| {
        player.flower = "牡丹".into();
        player.couple_consent = agrees_with(other);
        crate::task_state::set_source_value(player, "好友列表", other, 10).unwrap();
    };
    let mut story = Story::new(
        her,
        Seed {
            vars: &[("王大仙灵签", 1)],
            items: &[(FLOWERS, 11)],
            ..Seed::default()
        },
    )
    .await;
    ready(&mut story.player, HE);
    story.approach("杭州城", FAIRY).await;

    let mut he = story.player.clone();
    he.name = HE.into();
    he.gender = Gender::Male;
    he.task_state.source_values.clear();
    ready(&mut he, her);
    crate::db::save_player(&story.storage_url, "acct-he", &he).unwrap();
    crate::session::register_online_player(&story.world, "acct-he", &he)
        .await
        .unwrap();
    let mut world = story.world.lease().await;
    world.storage_revisions.insert(HE.into(), story.revision);
    world.parties.create(&story.player);
    world.parties.accept_invite(her, &he).unwrap();
    drop(world);
    story
}

/// She talks to the fairy, and sees him next to her.
async fn begin_to_talk(story: &mut Story) -> Vec<S2cMsg> {
    let npc_id = story.approach("杭州城", FAIRY).await;
    let world = story.world.lease().await;
    let her = &story.player;
    let he = crate::world::player_view(&world.online[HE], &world.data);
    story.visibility = SessionVisibility::new(&her.name, &her.map, her.x, her.y, &[he]);
    drop(world);
    story.send(C2sMsg::TalkToNpc { npc_id }).await
}

async fn talk(story: &mut Story, choices: &[&str]) -> Vec<String> {
    let frames = begin_to_talk(story).await;
    story.walk(frames, choices).await
}

#[tokio::test]
async fn two_who_agreed_are_a_couple_after_the_vows() {
    // Arrange
    let mut story = both_agreed("应愿的人").await;

    // Act
    let said = talk(&mut story, &["3."]).await;

    // Assert
    assert_eq!(story.player.partner, HE, "{said:?}");
    assert_eq!(story.count(FLOWERS), 0);
    let world = story.world.lease().await;
    let he = &world.online[HE];
    assert_eq!(he.partner, story.player.name);
    assert_eq!(crate::task_objectives::inventory_count(he, FLOWERS), 0);
}

/// The other half cannot be made: neither half is, and the script ends. Its
/// timer fired again and again before, and the game stood still for everybody.
#[tokio::test]
async fn vows_that_fail_end_the_script() {
    // Arrange: his row is not there to be written.
    let mut story = both_agreed("空等的人").await;
    story.world.lease().await.storage_revisions.remove(HE);
    let mut frames = begin_to_talk(&mut story).await;
    let mut fades = 0;
    while fades < 2 {
        let answer = frames.iter().find_map(|frame| match frame {
            S2cMsg::ScreenFade {
                interaction_id,
                fade_id,
                requires_completion: true,
                ..
            } => {
                fades += 1;
                Some(C2sMsg::ScreenFadeComplete {
                    interaction_id: interaction_id.clone(),
                    fade_id: fade_id.clone(),
                })
            }
            S2cMsg::DialogueNode {
                interaction_id,
                node_id,
                choices,
                requires_response: true,
                ..
            } => {
                let choice = choices.iter().find(|choice| choice.label.contains("3."));
                Some(C2sMsg::DialogueResponse {
                    interaction_id: interaction_id.clone(),
                    node_id: node_id.clone(),
                    kind: choice.map_or(DialogueResponseKind::Continue, |_| {
                        DialogueResponseKind::Choose
                    }),
                    choice_id: choice.map(|choice| choice.id.clone()).unwrap_or_default(),
                    input_value: String::new(),
                })
            }
            _ => None,
        });
        frames = match answer {
            Some(answer) => story.send(answer).await,
            None => story.fire_due_timer().await.expect("the talk goes on"),
        };
    }
    let name = story.player.name.clone();
    let deadline = crate::session::next_screen_fade_deadline(&story.world, &name).await;
    tokio::time::sleep_until(deadline.expect("the second fade").into()).await;

    // Act
    let mut told = crate::session::Out::new();
    crate::session::handle_screen_fade_timer(
        &story.account,
        &mut story.revision,
        &mut story.player,
        &story.world,
        &story.storage_url,
        &mut told,
        &mut None,
        &mut story.visibility,
    )
    .await
    .unwrap();

    // Assert
    assert!(!told.is_empty());
    let world = story.world.lease().await;
    assert!(world.task_dialogues.get(&name).is_none());
    assert!(world.online[&name].partner.is_empty());
    assert!(world.online[HE].partner.is_empty());
    assert_eq!(story.count(FLOWERS), 11);
}
