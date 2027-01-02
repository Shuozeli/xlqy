use crate::{decode_s2c, encode_client_command, proto::wrapper::xlqy3::proto as p, S2cKind};
use xlqy_app::ClientCommand;
use xlqy_core::ranking::RankingCategory;

fn response(category: u8, names: &[&str]) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let rows = names
        .iter()
        .map(|name| {
            let name = b.create_string(name);
            let gender = b.create_string("女");
            let profession = b.create_string("道家");
            let value = b.create_string("80");
            p::TopTenRow::create(
                &mut b,
                &p::TopTenRowArgs {
                    item0: Some(name),
                    item1: Some(gender),
                    item2: Some(profession),
                    item3: Some(value),
                },
            )
        })
        .collect::<Vec<_>>();
    let rows = b.create_vector(&rows);
    let list = p::S2cTopTen::create(
        &mut b,
        &p::S2cTopTenArgs {
            category,
            rows: Some(rows),
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cTopTen,
            msg: Some(list.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

#[test]
fn every_original_category_has_a_typed_request() {
    for category in RankingCategory::ALL {
        // Arrange
        let command = ClientCommand::RequestRanking(category);
        // Act
        let bytes = encode_client_command(&command);
        // Assert
        let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).unwrap();
        assert_eq!(wrapper.msg_type(), p::AnyC2s::C2sTopTenRequest);
        assert_eq!(
            wrapper.msg_as_c2s_top_ten_request().unwrap().category(),
            category as u8
        );
    }
}

#[test]
fn reply_keeps_all_four_original_cells_and_category() {
    // Arrange
    let bytes = response(1, &["仙甲", "仙乙"]);
    // Act
    let event = decode_s2c(&bytes);
    // Assert
    let S2cKind::RankingList { category, rows } = event else {
        panic!("ranking was discarded")
    };
    assert_eq!(category, RankingCategory::Numen);
    assert_eq!(rows.len(), 2);
    assert_eq!(
        rows[1].cells,
        ["仙乙", "女", "道家", "80"].map(String::from)
    );
}

#[test]
fn empty_guild_ranking_is_a_valid_empty_reply() {
    // Arrange
    let bytes = response(5, &[]);
    // Act
    let event = decode_s2c(&bytes);
    // Assert
    assert!(
        matches!(event, S2cKind::RankingList { category: RankingCategory::Guild, rows } if rows.is_empty())
    );
}

#[test]
fn v3_central_china_kills_and_equip_collection_decode_cleanly() {
    for (code, expected) in [
        (7, RankingCategory::CentralChinaKills),
        (8, RankingCategory::EquipCollection),
    ] {
        let bytes = response(code, &["绝域战神"]);
        let event = decode_s2c(&bytes);
        let S2cKind::RankingList { category, rows } = event else {
            panic!("ranking category {code} was discarded");
        };
        assert_eq!(category, expected);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].cells[0], "绝域战神");
    }
}

#[test]
fn malformed_source_category_name_or_row_count_is_rejected() {
    for bytes in [
        response(2, &["财富"]),
        response(6, &["无效"]),
        response(9, &["越界"]),
        response(0, &[""]),
        response(0, &["过多"; 11]),
    ] {
        // Act
        let event = decode_s2c(&bytes);
        // Assert
        assert!(matches!(event, S2cKind::RankingFailed { .. }));
    }
}

#[test]
fn missing_typed_payload_is_not_an_empty_success() {
    // Arrange / Act
    let event = super::decode(None);
    // Assert
    assert!(matches!(
        event,
        S2cKind::RankingFailed { category: None, .. }
    ));
}
