use crate::proto::wrapper::xlqy3::proto as p;
use xlqy_core::equipment_refine::EquipmentRefineRequest;

pub(crate) fn command(request: &EquipmentRefineRequest) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let (action, lock_mask) = match *request {
        EquipmentRefineRequest::Preview { lock_mask } => {
            (p::EquipmentRefineAction::Preview, lock_mask)
        }
        EquipmentRefineRequest::Roll { lock_mask } => (p::EquipmentRefineAction::Roll, lock_mask),
        EquipmentRefineRequest::Keep => (p::EquipmentRefineAction::Keep, 0),
        EquipmentRefineRequest::Discard => (p::EquipmentRefineAction::Discard, 0),
        EquipmentRefineRequest::Close => (p::EquipmentRefineAction::Close, 0),
    };
    let message =
        p::C2sEquipmentRefine::create(&mut b, &p::C2sEquipmentRefineArgs { action, lock_mask });
    let wrapper = p::C2sWrapper::create(
        &mut b,
        &p::C2sWrapperArgs {
            msg_type: p::AnyC2s::C2sEquipmentRefine,
            msg: Some(message.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}
