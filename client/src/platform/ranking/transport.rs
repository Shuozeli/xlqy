use xlqy_core::ranking::RankingCategory;

pub(crate) fn send(
    category: RankingCategory,
    transport: impl FnOnce(&[u8]) -> Result<(), &'static str>,
) {
    let bytes =
        xlqy_wire::encode_client_command(&xlqy_app::ClientCommand::RequestRanking(category));
    if transport(&bytes).is_err() {
        super::queue::failed(Some(category));
    }
}
