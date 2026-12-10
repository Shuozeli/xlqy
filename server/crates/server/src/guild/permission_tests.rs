//! Guild permissions and limits against the original GameServer
//! (GameMain.cpp 9439-10013) and the original client (Menpai.cpp), one test
//! per action and rank. Recorded in the 2026-11-14 C++ parity review.

use super::*;

const NOW_MS: u64 = 1_000;
const EXPIRES_MS: u64 = NOW_MS + GUILD_CAPABILITY_TTL_MS;

struct Ranks {
    registry: GuildRegistry,
    master: PlayerState,
    deputy: PlayerState,
    elder: PlayerState,
    member: PlayerState,
    outsider: PlayerState,
}

fn player(name: &str) -> PlayerState {
    PlayerState {
        name: name.into(),
        wallet: xlqy3_shared::models::PlayerWallet {
            gold: 1_000,
            ..Default::default()
        },
        ..PlayerState::default()
    }
}

/// 帮主, 副帮主 (contains 帮主), 长老 (a custom rank without 帮主), 帮众.
fn ranks() -> Ranks {
    let mut registry = GuildRegistry::new();
    let mut master = player("帮主甲");
    registry.create("青云会", &mut master).unwrap();
    registry.guilds.get_mut("青云会").unwrap().money = 10_000;
    let mut deputy = player("副帮主乙");
    let mut elder = player("长老丙");
    let mut member = player("帮众丁");
    for joining in [&mut deputy, &mut elder, &mut member] {
        registry.join("青云会", joining).unwrap();
    }
    let guild = registry.guilds.get_mut("青云会").unwrap();
    guild.members.get_mut("副帮主乙").unwrap().rank = "副帮主".into();
    guild.members.get_mut("长老丙").unwrap().rank = "长老".into();
    deputy.conn.guild_place = "副帮主".into();
    elder.conn.guild_place = "长老".into();
    Ranks {
        registry,
        master,
        deputy,
        elder,
        member,
        outsider: player("路人戊"),
    }
}

#[test]
fn permission_matrix_follows_the_original_ranks() {
    // Arrange
    use GuildOperation as Op;
    let r = ranks();
    let actors = [&r.master, &r.deputy, &r.elder, &r.member, &r.outsider];
    let cases = [
        (Op::Inspect, [true, true, true, true, true]),
        (Op::Create, [false, false, false, false, true]),
        (Op::Apply, [false, false, false, false, true]),
        (Op::DecideInvitation, [false, false, false, false, true]),
        (Op::DecideApplication, [true, true, true, true, false]),
        (Op::Invite, [true, true, false, false, false]),
        (Op::AssignTitle, [true, true, false, false, false]),
        (Op::Kick, [true, true, false, false, false]),
        (Op::PublishNotice, [true, false, false, false, false]),
        (Op::DeleteNotice, [true, false, false, false, false]),
        (Op::AssignRank, [true, false, false, false, false]),
        (Op::TransferMaster, [true, false, false, false, false]),
        (Op::Dissolve, [true, false, false, false, false]),
        (Op::Leave, [false, true, true, true, false]),
        (Op::Donate, [true, true, true, true, false]),
    ];

    // Act
    let actual: Vec<Vec<bool>> = cases
        .iter()
        .map(|(operation, _)| {
            actors
                .iter()
                .map(|actor| r.registry.authorize(actor, *operation).is_ok())
                .collect()
        })
        .collect();

    // Assert
    for ((operation, expected), actual) in cases.iter().zip(actual) {
        assert_eq!(actual, expected, "{operation:?}");
    }
}

#[test]
fn invite_uses_the_source_messages_in_source_order() {
    // Arrange
    let mut r = ranks();
    let mut joined = player("他帮己");
    joined.relations.guild_name = "他帮".into();

    // Act
    let outcomes = [
        r.registry.invite(&r.outsider, &r.member, EXPIRES_MS),
        r.registry.invite(&r.elder, &r.outsider, EXPIRES_MS),
        r.registry.invite(&r.deputy, &joined, EXPIRES_MS),
        r.registry.invite(&r.deputy, &r.deputy, EXPIRES_MS),
        r.registry.invite(&r.deputy, &r.outsider, EXPIRES_MS),
    ];

    // Assert
    assert_eq!(
        outcomes,
        [
            Err("你的帮派不存在".into()),
            Err("你没有收人的权限".into()),
            Err("对方已经有帮派了".into()),
            Err("对方已经有帮派了".into()),
            Ok("青云会".into()),
        ]
    );
}

#[test]
fn invite_refuses_a_full_guild_with_the_source_message() {
    // Arrange
    let mut r = ranks();
    r.registry.guilds.get_mut("青云会").unwrap().level = 0;

    // Act
    let result = r.registry.invite(&r.master, &r.outsider, EXPIRES_MS);

    // Assert
    assert_eq!(result, Err("帮派的人数已满".into()));
}

#[test]
fn apply_uses_the_source_messages_in_source_order() {
    // Arrange
    let mut r = ranks();
    let mut joined = player("他帮己");
    joined.relations.guild_name = "他帮".into();

    // Act
    let outcomes = [
        r.registry.apply(&r.outsider, &player("无帮庚"), EXPIRES_MS),
        r.registry.apply(&r.outsider, &r.elder, EXPIRES_MS),
        r.registry.apply(&joined, &r.deputy, EXPIRES_MS),
        r.registry.apply(&r.outsider, &r.deputy, EXPIRES_MS),
    ];

    // Assert
    assert_eq!(
        outcomes,
        [
            Err("要加入的帮派不存在".into()),
            Err("对方没有收人的权限".into()),
            Err("你已经有帮派了".into()),
            Ok("青云会".into()),
        ]
    );
}

#[test]
fn a_demoted_officer_may_still_accept_an_application_addressed_to_him() {
    // Arrange
    let mut r = ranks();
    r.registry
        .apply(&r.outsider, &r.deputy, EXPIRES_MS)
        .unwrap();
    r.registry
        .guilds
        .get_mut("青云会")
        .unwrap()
        .members
        .get_mut("副帮主乙")
        .unwrap()
        .rank = "帮众".into();

    // Act
    let result = r
        .registry
        .accept_application(&r.deputy, &mut r.outsider, NOW_MS);

    // Assert
    assert_eq!(result, Ok("青云会".into()));
    assert_eq!(r.outsider.relations.guild_name, "青云会");
}

#[test]
fn accepting_an_applicant_who_joined_elsewhere_reports_the_officer_side_message() {
    // Arrange
    let mut r = ranks();
    r.registry
        .apply(&r.outsider, &r.deputy, EXPIRES_MS)
        .unwrap();
    r.outsider.relations.guild_name = "他帮".into();

    // Act
    let result = r
        .registry
        .accept_application(&r.deputy, &mut r.outsider, NOW_MS);

    // Assert
    assert_eq!(result, Err("对方已经有帮派了".into()));
}

#[test]
fn joining_without_treasury_funds_uses_the_source_message() {
    // Arrange
    let mut r = ranks();
    r.registry
        .invite(&r.master, &r.outsider, EXPIRES_MS)
        .unwrap();
    r.registry.guilds.get_mut("青云会").unwrap().money = 99;

    // Act
    let result = r.registry.accept_invite("青云会", &mut r.outsider, NOW_MS);

    // Assert
    assert_eq!(result, Err("帮派资金不足".into()));
}

#[test]
fn notice_rules_follow_the_original_client_order() {
    // Arrange
    let mut r = ranks();

    // Act
    let outcomes = [
        r.registry.publish_notice(&r.member, "短公告", 1),
        r.registry.publish_notice(&r.deputy, "副帮主发的公告", 1),
        r.registry.publish_notice(&r.master, &"长".repeat(23), 1),
        r.registry.publish_notice(&r.master, "今晚 八点集合", 1),
    ];

    // Assert
    assert_eq!(
        outcomes,
        [
            Err("帮派公告内容太短".into()),
            Err("只有帮主才能发公告".into()),
            Err("帮派公告内容太长".into()),
            Err("输入文字不合法".into()),
        ]
    );
    assert!(r.registry.guilds["青云会"].notices.is_empty());
}

#[test]
fn notice_accepts_eight_to_forty_four_bytes_and_keys_by_text() {
    // Arrange
    let mut r = ranks();
    let longest = "长".repeat(22);

    // Act
    let first = r.registry.publish_notice(&r.master, "今晚八点集合", 1);
    let again = r.registry.publish_notice(&r.master, "今晚八点集合", 2);
    let max = r.registry.publish_notice(&r.master, &longest, 3);

    // Assert
    assert_eq!(first, again);
    assert!(max.is_ok());
    assert_eq!(r.registry.guilds["青云会"].notices.len(), 2);
}

#[test]
fn notice_board_holds_ten_plus_level_notices() {
    // Arrange
    let mut r = ranks();
    for index in 0..11 {
        r.registry
            .publish_notice(&r.master, &format!("帮派公告{index:02}"), 1)
            .unwrap();
    }

    // Act
    let result = r.registry.publish_notice(&r.master, "帮派公告满了", 1);

    // Assert
    assert_eq!(result, Err("帮派公告已经满了".into()));
}

#[test]
fn only_the_master_deletes_notices() {
    // Arrange
    let mut r = ranks();
    let id = r
        .registry
        .publish_notice(&r.master, "今晚八点集合", 1)
        .unwrap();

    // Act
    let deputy = r.registry.delete_notice(&r.deputy, id);
    let master = r.registry.delete_notice(&r.master, id);

    // Assert
    assert_eq!(deputy, Err("只有帮主才能删公告".into()));
    assert_eq!(master, Ok(()));
}

#[test]
fn assign_rank_checks_client_length_then_master_then_source_rules() {
    // Arrange
    let mut r = ranks();
    let (master, deputy, member) = (r.master.clone(), r.deputy.clone(), r.member.clone());

    // Act
    let outcomes = [
        r.registry.assign_rank(&master, &member.name, "长"),
        r.registry
            .assign_rank(&master, &member.name, "长老护法堂主"),
        r.registry.assign_rank(&deputy, &member.name, "长老"),
        r.registry.assign_rank(&master, &master.name, "长老"),
        r.registry.assign_rank(&master, &member.name, "帮主"),
        r.registry.assign_rank(&master, &member.name, "长 老"),
        r.registry.assign_rank(&master, &member.name, "副帮主"),
    ];

    // Assert
    assert_eq!(
        outcomes,
        [
            Err("职位名称太短".into()),
            Err("职位名称太长".into()),
            Err("没有任命职位的权限".into()),
            Err("不能改变帮主的职位".into()),
            Err("帮主的职位不能任命".into()),
            Err("输入文字不合法".into()),
            Ok(()),
        ]
    );
}

#[test]
fn assign_title_is_open_to_every_rank_containing_master() {
    // Arrange
    let mut r = ranks();
    let (master, deputy, elder) = (r.master.clone(), r.deputy.clone(), r.elder.clone());

    // Act
    let outcomes = [
        r.registry.assign_title(&elder, &elder.name, "护法"),
        r.registry.assign_title(&deputy, &master.name, "护"),
        r.registry.assign_title(&deputy, &master.name, "护法 "),
        r.registry.assign_title(&deputy, &master.name, "护法"),
    ];

    // Assert
    assert_eq!(
        outcomes,
        [
            Err("你没有修改称号的权限".into()),
            Err("称号内容太短".into()),
            Err("输入文字不合法".into()),
            Ok(()),
        ]
    );
}

#[test]
fn kick_checks_the_reason_then_rank_and_protects_every_master_rank() {
    // Arrange
    let mut r = ranks();
    let (master, deputy, elder, member) = (
        r.master.clone(),
        r.deputy.clone(),
        r.elder.clone(),
        r.member.clone(),
    );

    // Act
    let outcomes = [
        r.registry.kick(&deputy, &member.name, "太吵"),
        r.registry.kick(&deputy, &member.name, &"理".repeat(10)),
        r.registry.kick(&elder, &member.name, "屡次违反帮规"),
        r.registry.kick(&deputy, &master.name, "屡次违反帮规"),
        r.registry.kick(&deputy, &deputy.name, "屡次违反帮规"),
        r.registry.kick(&master, &deputy.name, "屡次违反帮规"),
        r.registry.kick(&deputy, &elder.name, "屡次违反帮规"),
    ];

    // Assert
    assert_eq!(
        outcomes,
        [
            Err("理由太短".into()),
            Err("理由太长".into()),
            Err("你没有开除帮众的权限".into()),
            Err("不能开除帮主".into()),
            Err("不能开除帮主".into()),
            Err("不能开除帮主".into()),
            Ok(()),
        ]
    );
}

#[test]
fn leave_checks_the_reason_first_then_the_source_rules() {
    // Arrange
    let mut r = ranks();
    let mut poor = r.member.clone();
    poor.wallet.gold = 99;

    // Act
    let outcomes = [
        r.registry.leave(&mut r.outsider.clone(), "太短"),
        r.registry.leave(&mut r.outsider.clone(), "另有发展前途"),
        r.registry.leave(&mut r.master.clone(), "另有发展前途"),
        r.registry.leave(&mut poor, "另有发展前途"),
        r.registry.leave(&mut r.deputy, "另有发展前途"),
    ];

    // Assert
    assert_eq!(
        outcomes,
        [
            Err("理由太短".into()),
            Err("你没有加入帮派".into()),
            Err("帮主不能离开帮派".into()),
            Err("离开帮派需要交纳100两费用".into()),
            Ok(()),
        ]
    );
    assert_eq!(r.deputy.wallet.gold, 900);
}

#[test]
fn transfer_is_master_only_and_accepts_an_empty_reason() {
    // Arrange
    let mut r = ranks();
    let (master, mut deputy, mut member) = (r.master.clone(), r.deputy.clone(), r.member.clone());

    // Act
    let deputy_try = r.registry.check_transfer_actor(&deputy, &member.name, "");
    let to_self = r.registry.check_transfer_actor(&master, &master.name, "");
    let mut actor = master.clone();
    let result = r.registry.transfer_master(&mut actor, &mut member, "");

    // Assert
    assert_eq!(deputy_try, Err("只有帮主才能传位".into()));
    assert_eq!(to_self, Err("不能传位给自己".into()));
    assert_eq!(result, Ok(()));
    assert_eq!(r.registry.guilds["青云会"].master, member.name);
    assert!(r
        .registry
        .transfer_master(&mut deputy, &mut actor, "")
        .is_err());
}

#[test]
fn transfer_refuses_a_target_outside_the_guild() {
    // Arrange
    let mut r = ranks();

    // Act
    let result = r
        .registry
        .transfer_master(&mut r.master, &mut r.outsider, "年老退位");

    // Assert
    assert_eq!(result, Err("只能传位给本帮派弟子".into()));
}

#[test]
fn dissolve_is_master_only_and_accepts_an_empty_reason() {
    // Arrange
    let mut r = ranks();

    // Act
    let deputy = r.registry.dissolve(&r.deputy, "");
    let master = r.registry.dissolve(&r.master, "");

    // Assert
    assert_eq!(deputy, Err("只有帮主才能解散帮派".into()));
    assert_eq!(master.map(|members| members.len()), Ok(4));
    assert!(r.registry.guilds.is_empty());
}

#[test]
fn every_member_rank_may_donate() {
    // Arrange
    let mut r = ranks();

    // Act
    let results: Vec<_> = [&mut r.master, &mut r.deputy, &mut r.elder, &mut r.member]
        .into_iter()
        .map(|actor| r.registry.donate(actor, 100))
        .collect();

    // Assert
    assert!(results.iter().all(Result::is_ok), "{results:?}");
    assert_eq!(r.registry.guilds["青云会"].money, 9_700 + 400);
}
