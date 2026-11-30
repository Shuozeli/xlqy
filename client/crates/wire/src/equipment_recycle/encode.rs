use crate::proto::wrapper::xlqy3::proto as p;
use xlqy_core::equipment_recycle::{AutoRecycleSettings, EquipmentRecycleRequest};

pub(crate) fn command(request: &EquipmentRecycleRequest) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let none = AutoRecycleSettings::default();
    let (action, class_mask, auto) = match *request {
        EquipmentRecycleRequest::Preview { class_mask } => {
            (p::EquipmentRecycleAction::Preview, class_mask, none)
        }
        EquipmentRecycleRequest::Recycle { class_mask } => {
            (p::EquipmentRecycleAction::Recycle, class_mask, none)
        }
        EquipmentRecycleRequest::Close => (p::EquipmentRecycleAction::Close, 0, none),
        EquipmentRecycleRequest::Decompose { class_mask } => {
            (p::EquipmentRecycleAction::Decompose, class_mask, none)
        }
        EquipmentRecycleRequest::SetAuto { class_mask, auto } => {
            (p::EquipmentRecycleAction::SetAutoRecycle, class_mask, auto)
        }
    };
    let message = p::C2sEquipmentRecycle::create(
        &mut b,
        &p::C2sEquipmentRecycleArgs {
            action,
            class_mask,
            auto_enabled: auto.enabled,
            auto_max_level: auto.max_level,
            auto_class_mask: auto.class_mask,
        },
    );
    let wrapper = p::C2sWrapper::create(
        &mut b,
        &p::C2sWrapperArgs {
            msg_type: p::AnyC2s::C2sEquipmentRecycle,
            msg: Some(message.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}
