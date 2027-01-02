//! Both are asked, by name, before they become a couple and before they
//! marry; an old yes counts for nobody else and for nothing else.

use super::couple_consent::{
    count, ASKERS, BECOME_COUPLE, COUPLE_FAIRY, HOLDS, LAST_FIREWORKS, WAITS,
};
use super::couple_rewards_tests::pair;
use super::event_rewards_tests::{hero, Street};
use super::*;
use crate::daily_limits::Daily;
use crate::task_state::set_source_var;
use xlqy3_shared::models::{CoupleConsent, CouplePurpose, Gender};

const OTHER: &str = "甲";
const YES: &str = "1。是的，我愿意结为情侣";
const COUPLE: &str = "3.我想与我的同伴结为情侣";
const MARRY: &str = "1）我想请你为我们举行婚礼。";
const I_DO: &str = "1、是的，我愿意。";

fn ago(time: Duration) -> Instant {
    Instant::now().checked_sub(time).unwrap()
}

pub(super) fn consent(with: &str, purpose: CouplePurpose, since: Duration) -> CoupleConsent {
    CoupleConsent {
        with: with.into(),
        purpose,
        asked: ago(since),
        agreed: Some(ago(since)),
    }
}

/// A man and a woman in a team of two, who have all that 结缘仙子 wants.
fn street_with_two(player: &mut PlayerState) -> Street {
    let mut street = Street::with("结缘仙子");
    pair(&mut street, player, OTHER, "");
    player.partner.clear();
    player.gender = Gender::Male;
    player.flower = "牡丹".into();
    player.inventory.bag[0] = Some(street.items.new_source_slot("并蒂莲", 11).unwrap());
    set_source_var(player, "王大仙灵签", 1).unwrap();
    let online = street.online.as_mut().unwrap();
    online.client_players = Some(vec![crate::world::SourceClientPlayerSnapshot {
        name: OTHER.into(),
        gender: Gender::Female as u8,
        level: 100,
        profession: 0,
        asc_class: 0,
    }]);
    online.client_friends = Some(vec![crate::world::SourceClientFriendSnapshot {
        name: OTHER.into(),
        favor: 100,
        other_favor: 100,
    }]);
    let other = &mut online.player_list.players[0];
    other.partner.clear();
    other.teammate_query.friend_favors = [(player.name.clone(), 100)].into();
    street
}

/// A couple with everything that 情缘仙子 wants for a wedding.
fn street_with_a_couple(player: &mut PlayerState) -> Street {
    let mut street = street_with_two(player);
    player.partner = OTHER.into();
    player.favor = 30_000;
    for ready in ["结婚戒指", "结婚礼服", "同心同锁"] {
        set_source_var(player, ready, 1).unwrap();
    }
    street.online.as_mut().unwrap().player_list.players[0].partner = player.name.clone();
    street
}

pub(super) fn the_other_said(street: &mut Street, answer: Option<CoupleConsent>) {
    let online = street.online.as_mut().unwrap();
    online.player_list.players[0].teammate_query.couple_consent = answer;
}

pub(super) struct Talk {
    pub(super) said: Vec<String>,
    pub(super) told: Vec<String>,
    /// What other players are told.
    pub(super) others: Vec<(String, String)>,
}

/// Talks to `id`, chooses `answers` where they are offered, and stops at the
/// first other question, or where the vows begin.
pub(super) fn talk(street: &Street, player: &mut PlayerState, id: &str, answers: &[&str]) -> Talk {
    let script = street.ir.script(id).expect(id);
    let runtime = || TaskRuntime {
        items: Some(&street.items),
        ir: Some(&street.ir),
        online_players: street.online.as_ref(),
        ..TaskRuntime::default()
    };
    let mut session = TaskDialogueSession::new(script, "仙子".into(), player).unwrap();
    let mut talk = Talk {
        said: Vec::new(),
        told: Vec::new(),
        others: Vec::new(),
    };
    let mut advance = session.start_inner(player, runtime()).expect(id);
    loop {
        talk.told.append(&mut advance.effects.system_messages);
        for action in advance.world_actions {
            if let TaskWorldAction::TellPlayer { name, text } = action {
                talk.others.push((name, text));
            }
        }
        let Some(S2cMsg::DialogueNode {
            interaction_id,
            node_id,
            kind,
            text,
            choices,
            requires_response: true,
            ..
        }) = advance.message
        else {
            return talk;
        };
        let (response, choice) = if kind == DialogueNodeKind::Choice {
            let choice = choices
                .iter()
                .find(|choice| answers.contains(&choice.label.as_str()));
            let Some(choice) = choice else {
                return talk;
            };
            (DialogueResponseKind::Choose, choice.id.clone())
        } else {
            talk.said.push(text);
            // The words before the server's part, which this stage cannot play.
            let last = talk.said.last().unwrap();
            if last.contains("三生石") || last.contains("现在我宣布") {
                return talk;
            }
            (DialogueResponseKind::Continue, String::new())
        };
        advance = session
            .respond_inner(
                &interaction_id,
                &node_id,
                response,
                &choice,
                "",
                player,
                runtime(),
            )
            .expect(id);
    }
}

fn agreed(player: &PlayerState) -> bool {
    let answer = player.couple_consent.as_ref();
    answer.is_some_and(|answer| answer.agreed.is_some())
}

#[test]
fn an_answer_waits_and_two_answers_hold() {
    let now = Instant::now() + HOLDS * 4;
    let at = |before: Duration| now.checked_sub(before);
    let late = WAITS + Duration::from_secs(1);
    for (mine, theirs, wanted) in [
        (None, None, (false, false)),
        (at(WAITS), None, (true, false)),
        (at(late), None, (false, false)),
        (None, at(WAITS), (false, true)),
        (at(WAITS), at(Duration::ZERO), (true, true)),
        (at(late), at(Duration::ZERO), (false, true)),
        (at(HOLDS), at(HOLDS + WAITS), (true, true)),
        (at(HOLDS + late), at(HOLDS + late), (false, false)),
    ] {
        // Act
        let both = count(mine, theirs, now);

        // Assert
        assert_eq!(both, wanted);
    }
}

#[test]
fn the_question_says_with_whom_and_for_what() {
    // Arrange
    let mut player = hero(Daily::Tokens, 0);
    let street = street_with_two(&mut player);
    let mut engaged = hero(Daily::Tokens, 0);
    let hall = street_with_a_couple(&mut engaged);
    let mut bride = engaged.clone();
    bride.gender = Gender::Female;

    // Act
    let couple = talk(&street, &mut player, COUPLE_FAIRY, &[COUPLE]).said;
    let groom = ASKERS[1..]
        .iter()
        .map(|(id, _)| talk(&hall, &mut engaged, id, &[MARRY]).said);
    let groom = groom.collect::<Vec<_>>();
    let bride = talk(&hall, &mut bride, ASKERS[1].0, &[MARRY]).said;

    // Assert
    let asked = couple.last().unwrap();
    assert!(asked.contains("『甲』结为情侣"), "{asked}");
    for said in groom {
        let asked = said.last().unwrap();
        assert!(asked.contains("你愿意和『甲』结婚，娶她为妻"), "{asked}");
    }
    let asked = bride.last().unwrap();
    assert!(asked.contains("你愿意和『甲』结婚，嫁给他为妻"), "{asked}");
}

#[test]
fn a_yes_is_kept_and_the_other_one_is_told() {
    for (id, purpose) in ASKERS {
        // Arrange
        let mut player = hero(Daily::Tokens, 0);
        let street = match purpose {
            CouplePurpose::Couple => street_with_two(&mut player),
            _ => street_with_a_couple(&mut player),
        };

        // Act
        let talk = talk(&street, &mut player, id, &[COUPLE, YES, MARRY, I_DO]);

        // Assert
        let answer = player.couple_consent.as_ref().unwrap();
        assert!(answer.agreed.is_some(), "{id}");
        assert_eq!((answer.with.as_str(), answer.purpose), (OTHER, purpose));
        assert!(
            talk.told[0].contains("请『甲』在3分钟内也来答复"),
            "{:?}",
            talk.told
        );
        let [(name, line)] = &talk.others[..] else {
            panic!("{id}: {:?}", talk.others);
        };
        assert_eq!(name, OTHER);
        assert!(line.contains("『领奖者』愿意和您结"), "{line}");
        assert!(line.contains("3分钟内"), "{line}");
    }
}

#[test]
fn whoever_does_not_agree_has_agreed_to_nothing() {
    // Arrange
    let mut player = hero(Daily::Tokens, 0);
    let street = street_with_two(&mut player);
    let no = "2。请让我再考虑一下";

    // Act
    let talk = talk(&street, &mut player, COUPLE_FAIRY, &[COUPLE, no]);

    // Assert
    assert!(!agreed(&player));
    assert!(talk.others.is_empty(), "{:?}", talk.others);
}

#[test]
fn the_second_yes_lets_both_go_on() {
    // Arrange
    let mut player = hero(Daily::Tokens, 0);
    let mut street = street_with_two(&mut player);
    let theirs = consent(&player.name, CouplePurpose::Couple, WAITS / 2);
    the_other_said(&mut street, Some(theirs));

    // Act
    let first = talk(&street, &mut player, COUPLE_FAIRY, &[COUPLE, YES]);
    let second = talk(&street, &mut player, COUPLE_FAIRY, &[COUPLE]);

    // Assert
    assert!(first.told[0].contains("你们两位都答应"), "{:?}", first.told);
    assert_eq!(first.others[0].1, first.told[0]);
    let vows = second.said.last().unwrap();
    assert!(vows.contains("三生石"), "{vows}");
}

#[test]
fn a_yes_for_another_one_or_another_purpose_or_long_ago_does_not_count() {
    let me = hero(Daily::Tokens, 0).name;
    for (with, purpose, since) in [
        ("乙", CouplePurpose::Couple, Duration::ZERO),
        (me.as_str(), CouplePurpose::Wedding, Duration::ZERO),
        (me.as_str(), CouplePurpose::Couple, WAITS * 2),
    ] {
        // Arrange
        let mut player = hero(Daily::Tokens, 0);
        let mut street = street_with_two(&mut player);
        player.couple_consent = Some(consent(OTHER, CouplePurpose::Couple, Duration::ZERO));
        the_other_said(&mut street, Some(consent(with, purpose, since)));

        // Act
        let talk = talk(&street, &mut player, COUPLE_FAIRY, &[COUPLE]);

        // Assert
        let said = talk.said.last().unwrap();
        assert!(
            said.contains("把你的同伴叫过来"),
            "{with} {since:?}: {said}"
        );
    }
}

#[test]
fn an_answer_that_expired_is_asked_for_again() {
    // Arrange
    let mut player = hero(Daily::Tokens, 0);
    let street = street_with_two(&mut player);
    player.couple_consent = Some(consent(OTHER, CouplePurpose::Couple, WAITS * 2));

    // Act
    let talk = talk(&street, &mut player, COUPLE_FAIRY, &[COUPLE]);

    // Assert
    assert_eq!(talk.told, ["您上次的答复过期了，现在重新问您。"]);
    assert!(talk.said.last().unwrap().contains("是否愿意"));
    assert!(!agreed(&player));
}

/// Between the last yes and the vows the team can become another one.
#[test]
fn nobody_becomes_a_couple_without_both_answers() {
    let me = hero(Daily::Tokens, 0).name;
    let now = Duration::ZERO;
    for (mine, theirs, a_couple) in [
        (OTHER, me.as_str(), true),
        ("乙", me.as_str(), false),
        (OTHER, "乙", false),
    ] {
        // Arrange
        let mut player = hero(Daily::Tokens, 0);
        let mut street = street_with_two(&mut player);
        player.couple_consent = Some(consent(mine, CouplePurpose::Couple, now));
        let theirs = consent(theirs, CouplePurpose::Couple, now);
        the_other_said(&mut street, Some(theirs));
        let other = &mut street.online.as_mut().unwrap().player_list.players[0];
        let flowers = street.items.new_source_slot("并蒂莲", 11).unwrap();
        other.teammate_query.carry_items = vec![crate::world::SourceCarryItemSnapshot {
            source_instance_id: flowers.source_instance_id,
            name: flowers.name.clone(),
            quantity: flowers.quantity,
            expires_at_day: flowers.expires_at_day,
            bound: flowers.bound,
            audit: crate::world::SourceItemAuditSnapshot::from_item(&flowers),
        }];
        crate::task_state::set_source_value(&mut player, "好友列表", OTHER, 100).unwrap();

        // Act
        let (told, _) = street.asking(&mut player, BECOME_COUPLE);

        // Assert
        assert_eq!(player.partner == OTHER, a_couple, "{told:?}");
        // What they agreed to is done: the next time both are asked anew.
        assert_eq!(player.couple_consent.is_none(), a_couple);
        let refused = told.iter().any(|line| line.contains("对方还没有答应"));
        assert_eq!(refused, !a_couple, "{told:?}");
        let kept = player.inventory.bag.iter().flatten().count();
        assert_eq!(kept, usize::from(!a_couple));
    }
}

#[test]
fn a_wedding_ends_the_answer() {
    // Arrange
    let mut player = hero(Daily::Tokens, 0);
    let mut street = street_with_a_couple(&mut player);
    street.online.as_mut().unwrap().player_list.players[0].favor = 30_000;
    player.couple_consent = Some(consent(OTHER, CouplePurpose::Wedding, Duration::ZERO));
    let mut host = PlayerTaskHost::new(&mut player);
    host.online_players = street.online.as_ref();
    let marry = IrInstruction {
        op: "host_call".into(),
        source_line: 1,
        raw: "MakeMarry()".into(),
        source_vm_reachable: true,
        host_name: "MakeMarry".into(),
        id: String::new(),
        name: String::new(),
        target: IrOperand::default(),
        value: IrOperand::default(),
        left: IrOperand::default(),
        right: IrOperand::default(),
        operator: IrOperator::default(),
        arguments: Vec::new(),
        portrait: String::new(),
        speaker: String::new(),
        text: String::new(),
        choices: Vec::new(),
        target_runtime: String::new(),
        normalized_target: String::new(),
        resolution: String::new(),
        resolved_sources: Vec::new(),
        token: String::new(),
        reason: String::new(),
        jump_target: None,
    };

    // Act
    host.invoke(&marry, &mut SourceVarList::default()).unwrap();

    // Assert
    assert!(player.married);
    assert_eq!(player.couple_consent, None);
}

#[test]
fn the_last_step_counts_before_its_fireworks_end() {
    // Act
    let street = street_with_a_couple(&mut hero(Daily::Tokens, 0));
    let script = street.ir.script(LAST_FIREWORKS).unwrap();

    // Assert
    let place = |op: &str, host: &str| {
        let mut lines = script.instructions.iter();
        lines.position(|line| line.op == op && line.host_name == host)
    };
    let done = place("let", "").expect("the step is noted");
    assert_eq!(script.instructions[done].target.name, "礼成");
    assert!(Some(done) < place("host_call", "AddEffect"));
}
