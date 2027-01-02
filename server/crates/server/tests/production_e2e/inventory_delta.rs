//! Exercise the negotiated inventory stream on a real socket. The other
//! warehouse scenarios deliberately use the full-frame client.
use crate::support::{ProductionServer, TestWorldCredentials};
use anyhow::Result;
use xlqy3_shared::{
    models::{C2sMsg, ItemContainer, S2cMsg},
    proto::wrapper::xlqy3::proto as p,
};

fn login(account: &str, password: &str) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let account = Some(b.create_string(account));
    let password = Some(b.create_string(password));
    let login = p::C2sLogin::create(
        &mut b,
        &p::C2sLoginArgs {
            account,
            password,
            version: xlqy3_shared::LOGIN_VERSION,
            inventory_deltas: true,
            ..Default::default()
        },
    );
    let request = p::C2sWrapper::create(
        &mut b,
        &p::C2sWrapperArgs {
            msg_type: p::AnyC2s::C2sLogin,
            msg: Some(login.as_union_value()),
        },
    );
    b.finish_size_prefixed(request, None);
    b.finished_data().to_vec()
}

#[derive(Debug, PartialEq)]
struct Patch {
    revision: u32,
    cells: Vec<(u8, u16, Option<u64>)>,
}
fn patch(frame: &[u8]) -> Option<Patch> {
    let msg = flatbuffers::size_prefixed_root::<p::S2cWrapper>(frame)
        .ok()?
        .msg_as_s2c_inventory()?;
    assert!(
        msg.inventory().is_none(),
        "unexpected baseline after a single move"
    );
    Some(Patch {
        revision: msg.revision(),
        cells: msg
            .changes()?
            .iter()
            .map(|change| {
                (
                    change.container().0,
                    change.slot(),
                    change.item().map(|it| it.discard_guard()),
                )
            })
            .collect(),
    })
}

#[tokio::test]
#[ignore = "starts an isolated server with a synthetic save"]
async fn negotiated_warehouse_move_and_batch_are_atomic() -> Result<()> {
    let server = ProductionServer::spawn_with_world(
        include_str!("../../../test-world/tests/fixtures/inventory-recovery.world.json"),
        TestWorldCredentials::new("warehouse-test"),
    )
    .await?;
    let (account, password, name) = server.login_identity("inventory-player")?;
    let mut client = server.connect().await?;
    client.send_frame(login(&account, &password)).await?;
    assert!(matches!(client.receive().await?, S2cMsg::LoginOk { .. }));
    client.send(C2sMsg::SelectChar { name }).await?;
    client
        .receive_until(|msg| matches!(msg, S2cMsg::EnterMap { .. }))
        .await?;
    // Use the opaque guard sent by the server. The private instance id
    // needed to compute it is intentionally absent from the wire model.
    let guard = client
        .receive_frame(|frame| {
            let msg = flatbuffers::size_prefixed_root::<p::S2cWrapper>(frame)
                .ok()?
                .msg_as_s2c_inventory()?;
            assert_eq!(msg.revision(), 0);
            assert!(msg.changes().is_none());
            Some(msg.inventory()?.store()?.get(63).discard_guard())
        })
        .await?;
    assert_ne!(guard, 0);
    client
        .send(C2sMsg::MoveItem {
            from_container: ItemContainer::Store,
            from_slot: 63,
            to_container: ItemContainer::Store,
            to_slot: 1999,
        })
        .await?;
    let first = client.receive_frame(patch).await?;
    let store = ItemContainer::Store as u8;
    assert_eq!(
        first,
        Patch {
            revision: 1,
            cells: vec![(store, 63, None), (store, 1999, Some(guard))]
        }
    );
    client
        .send(C2sMsg::StoreBatch {
            deposit: false,
            picks: vec![(1999, guard)],
        })
        .await?;
    let second = client.receive_frame(patch).await?;
    assert_eq!(
        second,
        Patch {
            revision: 2,
            cells: vec![
                (ItemContainer::Bag as u8, 0, Some(guard)),
                (store, 1999, None)
            ]
        }
    );
    server.shutdown().await
}

/// Before the switch to wide item indices, both a password and a saved
/// session could enter the old world. Neither may bypass the version gate.
#[tokio::test]
#[ignore = "starts an isolated server with a synthetic save"]
async fn pre_expansion_clients_are_prompted_to_update_on_login_and_resume() -> Result<()> {
    let server = ProductionServer::spawn_with_world(
        include_str!("../../../test-world/tests/fixtures/inventory-recovery.world.json"),
        TestWorldCredentials::new("warehouse-test"),
    )
    .await?;
    let (account, password, _) = server.login_identity("inventory-player")?;
    for version in [2, 3] {
        for request in [
            C2sMsg::Login {
                account: account.clone(),
                password: password.clone(),
                version,
                client_kind: Default::default(),
                locale: Default::default(),
            },
            C2sMsg::Resume {
                token: "0f".repeat(32),
                version,
                client_kind: Default::default(),
                locale: Default::default(),
            },
        ] {
            let mut client = server.connect().await?;
            client.send(request).await?;
            assert!(
                matches!(client.receive().await?, S2cMsg::LoginFail { reason }
                    if reason == "客户端版本已经过期，请更新客户端"),
                "expected the update notice for protocol {version}"
            );
        }
    }
    let mut client = server.connect().await?;
    client.send_frame(login(&account, &password)).await?;
    assert!(matches!(client.receive().await?, S2cMsg::LoginOk { .. }));
    Ok(())
}
