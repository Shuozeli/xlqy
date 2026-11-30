use flatbuffers::{FlatBufferBuilder, UnionWIPOffset, WIPOffset};
use xlqy_wire::proto::wrapper::xlqy3::proto as p;

pub(crate) fn finish(mut b: FlatBufferBuilder, kind: p::AnyS2c, msg: WIPOffset<UnionWIPOffset>) -> Vec<u8> {
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: kind,
            msg: Some(msg),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

pub(crate) fn login_ok(names: &[&str]) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let chars: Vec<_> = names
        .iter()
        .map(|name| {
            let name = b.create_string(name);
            let map = b.create_string("杭州城");
            p::CharBrief::create(
                &mut b,
                &p::CharBriefArgs {
                    name: Some(name),
                    level: 30,
                    profession: p::Profession::Taoist,
                    gender: p::Gender::Female,
                    map: Some(map),
                    portrait: 1,
                },
            )
        })
        .collect();
    let chars = b.create_vector(&chars);
    let msg = p::S2cLoginOk::create(&mut b, &p::S2cLoginOkArgs { chars: Some(chars) });
    finish(b, p::AnyS2c::S2cLoginOk, msg.as_union_value())
}

pub(crate) fn kick(reason: &str) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let reason = b.create_string(reason);
    let msg = p::S2cKick::create(
        &mut b,
        &p::S2cKickArgs {
            reason: Some(reason),
        },
    );
    finish(b, p::AnyS2c::S2cKick, msg.as_union_value())
}

pub(crate) fn friend_list(friends: &[(&str, bool, p::ClientKind)]) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let entries: Vec<_> = friends
        .iter()
        .map(|(name, online, kind)| {
            let name = b.create_string(name);
            p::FriendEntry::create(
                &mut b,
                &p::FriendEntryArgs {
                    name: Some(name),
                    online: *online,
                    online_client: *kind,
                    ..Default::default()
                },
            )
        })
        .collect();
    let entries = b.create_vector(&entries);
    let msg = p::S2cFriendList::create(
        &mut b,
        &p::S2cFriendListArgs {
            friends: Some(entries),
        },
    );
    finish(b, p::AnyS2c::S2cFriendList, msg.as_union_value())
}

/// One item slot of a test baseline.
pub(crate) struct SnapItemSpec {
    pub slot: i32,
    pub name: &'static str,
    pub icon: &'static str,
    pub qty: i32,
}

fn items<'a>(
    b: &mut FlatBufferBuilder<'a>,
    specs: &[SnapItemSpec],
) -> WIPOffset<flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<p::SnapItem<'a>>>> {
    let items: Vec<_> = specs
        .iter()
        .map(|spec| {
            let name = b.create_string(spec.name);
            let icon = b.create_string(spec.icon);
            p::SnapItem::create(
                b,
                &p::SnapItemArgs {
                    i: spec.slot,
                    name: Some(name),
                    icon: Some(icon),
                    qty: spec.qty,
                    ..Default::default()
                },
            )
        })
        .collect();
    b.create_vector(&items)
}

pub(crate) fn world_snapshot(
    name: &str,
    kind: p::ClientKind,
    equip: &[SnapItemSpec],
    bag: &[SnapItemSpec],
) -> Vec<u8> {
    let mut b = FlatBufferBuilder::new();
    let name = b.create_string(name);
    let prof = b.create_string("道家");
    let map = b.create_string("杭州城");
    let character = p::SnapChar::create(
        &mut b,
        &p::SnapCharArgs {
            name: Some(name),
            prof: Some(prof),
            map: Some(map),
            level: 30,
            strength: 12,
            life: 80,
            life_max: 100,
            gold: 5000,
            online_client: kind,
            ..Default::default()
        },
    );
    let equip = items(&mut b, equip);
    let bag = items(&mut b, bag);
    let msg = p::S2cWorldSnapshot::create(
        &mut b,
        &p::S2cWorldSnapshotArgs {
            char: Some(character),
            equip: Some(equip),
            bag: Some(bag),
            ..Default::default()
        },
    );
    finish(b, p::AnyS2c::S2cWorldSnapshot, msg.as_union_value())
}
