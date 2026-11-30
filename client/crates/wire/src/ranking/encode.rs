use crate::proto::wrapper::xlqy3::proto as p;
use xlqy_core::ranking::RankingCategory;

pub(crate) fn encode(category: RankingCategory) -> Vec<u8> {
    let mut builder = flatbuffers::FlatBufferBuilder::new();
    let request = p::C2sTopTenRequest::create(
        &mut builder,
        &p::C2sTopTenRequestArgs {
            category: category as u8,
        },
    );
    let wrapper = p::C2sWrapper::create(
        &mut builder,
        &p::C2sWrapperArgs {
            msg_type: p::AnyC2s::C2sTopTenRequest,
            msg: Some(request.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);
    builder.finished_data().to_vec()
}
