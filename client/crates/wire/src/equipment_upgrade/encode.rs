use crate::proto::wrapper::xlqy3::proto as p;
use xlqy_core::equipment_upgrade::{EquipmentUpgradeMode, EquipmentUpgradeRequest};

fn mode(mode: EquipmentUpgradeMode) -> p::EquipmentUpgradeMode {
    match mode {
        EquipmentUpgradeMode::Upgrade => p::EquipmentUpgradeMode::Upgrade,
        EquipmentUpgradeMode::ForgeArtifact => p::EquipmentUpgradeMode::ForgeArtifact,
    }
}

pub(crate) fn command(request: &EquipmentUpgradeRequest) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let (action, target, window_mode) = match request {
        EquipmentUpgradeRequest::Preview { mode } => (p::EquipmentUpgradeAction::Preview, "", *mode),
        EquipmentUpgradeRequest::Confirm {
            target_template_id,
            mode,
        } => (
            p::EquipmentUpgradeAction::Confirm,
            target_template_id.as_str(),
            *mode,
        ),
        EquipmentUpgradeRequest::Close => (
            p::EquipmentUpgradeAction::Close,
            "",
            EquipmentUpgradeMode::Upgrade,
        ),
    };
    let target = b.create_string(target);
    let message = p::C2sEquipmentUpgrade::create(
        &mut b,
        &p::C2sEquipmentUpgradeArgs {
            action,
            target_template_id: Some(target),
            mode: mode(window_mode),
        },
    );
    let wrapper = p::C2sWrapper::create(
        &mut b,
        &p::C2sWrapperArgs {
            msg_type: p::AnyC2s::C2sEquipmentUpgrade,
            msg: Some(message.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}
