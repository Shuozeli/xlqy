use xlqy_core::ranking::{RankingCategory, RankingRow};
use xlqy_core::v3_ui::V3ActionRequest;
use xlqy_wire::proto::wrapper::xlqy3::proto as p;

use super::{drain, in_world, kinds};

#[test]
fn ranking_open_list_fail_and_close_update_projection() {
    let mut client = in_world(&[], &[]);
    client.ranking_open(1);
    assert_eq!(kinds(&drain(&mut client)), [p::AnyC2s::C2sTopTenRequest]);
    let ex = crate::projection::project_extras(&client).unwrap();
    assert!(ex.ranking.open && ex.ranking.loading && ex.ranking.category == 1);

    client.on_ranking_list(
        RankingCategory::Numen,
        vec![RankingRow {
            cells: ["青云".into(), "道".into(), "60".into(), "999".into()],
        }],
    );
    let ex = crate::projection::project_extras(&client).unwrap();
    assert!(!ex.ranking.loading);
    assert_eq!(ex.ranking.rows.len(), 1);
    assert_eq!(ex.ranking.rows[0].c0, "青云");

    client.on_ranking_failed(Some(RankingCategory::Guild));
    let ex = crate::projection::project_extras(&client).unwrap();
    assert!(!ex.ranking.error.is_empty());
    assert_eq!(ex.ranking.category, RankingCategory::Guild as u8);

    client.ranking_close();
    assert!(!crate::projection::project_extras(&client).unwrap().ranking.open);
}

#[test]
fn ranking_categories_7_and_8_project_titles_columns_and_rows() {
    let mut client = in_world(&[], &[]);

    client.ranking_open(7);
    assert_eq!(kinds(&drain(&mut client)), [p::AnyC2s::C2sTopTenRequest]);
    client.on_ranking_list(
        RankingCategory::CentralChinaKills,
        vec![RankingRow {
            cells: ["战神".into(), "男".into(), "释家".into(), "240 (精英32)".into()],
        }],
    );
    let ex = crate::projection::project_extras(&client).unwrap();
    assert_eq!(ex.ranking.category, 7);
    assert_eq!(ex.ranking.title, "华中击杀榜");
    assert_eq!(ex.ranking.columns[3], "本周击杀");
    assert_eq!(ex.ranking.rows[0].c3, "240 (精英32)");

    client.ranking_open(8);
    assert_eq!(kinds(&drain(&mut client)), [p::AnyC2s::C2sTopTenRequest]);
    client.on_ranking_list(
        RankingCategory::EquipCollection,
        vec![RankingRow {
            cells: ["移形换影".into(), "男".into(), "道家".into(), "880分 (5神/10件)".into()],
        }],
    );
    let ex = crate::projection::project_extras(&client).unwrap();
    assert_eq!(ex.ranking.category, 8);
    assert_eq!(ex.ranking.title, "装备收集榜");
    assert_eq!(ex.ranking.columns[3], "收集分");
    assert_eq!(ex.ranking.rows[0].c0, "移形换影");
}

#[test]
fn extras_commands_encode_to_expected_c2s_frames() {
    let mut client = in_world(&[], &[]);

    client.sit();
    client.set_portrait(3);
    client.forced_attack(10, 20);
    client.open_cash_shop();
    client.craft_run(2, "回血散".into(), 1);
    client.craft_prompt(2);
    client.run_item_command(3, 1, 0, String::new());
    client.use_bag_items(0, 5);
    client.task_command("t1".into(), 1);
    client.vending_cmd(2, String::new(), 0, 0, "特价".into());
    client.vending_stage_bag(0, 250);
    client.vending_unstage(0);
    client.vending_buy("seller-1".into(), 0, 1, 100);
    client.feedback_send("界面很好".into());
    client.v3_send(V3ActionRequest::Status);
    client.guild_extra("create", "云巅".into(), String::new());
    client.friend_extra("甲".into(), 1, true);
    client.team_extra(1, String::new(), 2);
    client.resource_action("ore-1".into(), 1);
    client.companion_cmd(0, "mob-1".into(), 0, 0);
    client.assistant_learning(0);
    client.assistant_exchange(0, true);

    assert_eq!(
        kinds(&drain(&mut client)),
        [
            p::AnyC2s::C2sSit,
            p::AnyC2s::C2sSetPortrait,
            p::AnyC2s::C2sAttack,
            p::AnyC2s::C2sOpenShop,
            p::AnyC2s::C2sCraft,
            p::AnyC2s::C2sCraft,
            p::AnyC2s::C2sItemCommand,
            p::AnyC2s::C2sUseItem,
            p::AnyC2s::C2sTaskCommand,
            p::AnyC2s::C2sVendingCommand,
            p::AnyC2s::C2sMoveItem,
            p::AnyC2s::C2sVendingCommand,
            p::AnyC2s::C2sMoveItem,
            p::AnyC2s::C2sBuyVendingItem,
            p::AnyC2s::C2sFeedback,
            p::AnyC2s::C2sV3Action,
            p::AnyC2s::C2sGuildCreate,
            p::AnyC2s::C2sFriendRelationSet,
            p::AnyC2s::C2sTeamControl,
            p::AnyC2s::C2sResourceAction,
            p::AnyC2s::C2sCompanionAttack,
            p::AnyC2s::C2sSkillCommand,
            p::AnyC2s::C2sAssistantExchange,
        ]
    );
}

#[test]
fn task_panel_routes_equipment_help_revive_and_pet_requests() {
    use crate::testing::task_panel;
    let mut client = in_world(&[], &[]);
    for (kind, expected) in [
        (p::TaskPanelKind::Equipment, "character"),
        (p::TaskPanelKind::Help, "help"),
        (p::TaskPanelKind::Revive, "revive"),
        (p::TaskPanelKind::RevivePet, "revive-pet"),
        (p::TaskPanelKind::TamePet, "tame-pet"),
    ] {
        client.on_message(&task_panel(kind, "", "npc-1"));
        assert_eq!(
            crate::projection::project_extras(&client)
                .unwrap()
                .open_panel_request,
            expected
        );
        client.clear_panel_request();
        assert!(crate::projection::project_extras(&client)
            .unwrap()
            .open_panel_request
            .is_empty());
    }
}

#[test]
fn feedback_and_v3_frames_update_extras_projection() {
    let mut client = in_world(&[], &[]);
    client.feedback_send("   ".into());
    assert!(drain(&mut client).is_empty());
    assert!(client.game().notices().any(|n| n.contains("500")));

    // Static V3 recipes and enchants are available even before S2cV3State arrives.
    let ex = crate::projection::project_extras(&client).unwrap();
    assert!(!ex.v3.loaded);
    assert!(!ex.v3.filter_recipes.is_empty());
    assert!(!ex.v3.alchemy_recipes.is_empty());
    assert!(!ex.v3.enchants.is_empty());
    assert!(!ex.char_meta.is_empty());
}

#[test]
fn high_bag_slots_survive_lite_actions() {
    let mut client = in_world(&[], &[]);
    client.run_item_command(3, 1, 256, String::new());
    client.use_bag_items(999, 5);
    client.vending_stage_bag(998, 0);
    client.v3_send(V3ActionRequest::RecycleBagSlot(777));
    let frames = drain(&mut client);
    let read = |index: usize| {
        flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frames[index]).unwrap()
    };
    assert_eq!(read(0).msg_as_c2s_item_command().unwrap().slot(), 256);
    assert_eq!(read(1).msg_as_c2s_use_item().unwrap().slot(), 999);
    assert_eq!(read(2).msg_as_c2s_move_item().unwrap().from_slot(), 998);
    let recycle = read(3).msg_as_c2s_v3_action().unwrap();
    assert_eq!(recycle.action(), p::V3ActionKind::OneClickRecycle);
    assert_eq!(recycle.param_str(), Some("bag:777"));
}
