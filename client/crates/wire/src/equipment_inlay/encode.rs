use crate::proto::wrapper::xlqy3::proto as p;
use xlqy_core::equipment_inlay::EquipmentInlayRequest;

pub(crate) fn command(request: &EquipmentInlayRequest) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let (action, stat) = match *request {
        EquipmentInlayRequest::Preview => (p::EquipmentInlayAction::Preview, p::InlayStat(0)),
        EquipmentInlayRequest::Inlay { stat } => {
            (p::EquipmentInlayAction::Inlay, p::InlayStat(stat.wire()))
        }
        EquipmentInlayRequest::Close => (p::EquipmentInlayAction::Close, p::InlayStat(0)),
    };
    let message = p::C2sEquipmentInlay::create(&mut b, &p::C2sEquipmentInlayArgs { action, stat });
    let wrapper = p::C2sWrapper::create(
        &mut b,
        &p::C2sWrapperArgs {
            msg_type: p::AnyC2s::C2sEquipmentInlay,
            msg: Some(message.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}
