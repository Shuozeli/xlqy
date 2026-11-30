use xlqy_core::assistant::statistics::Snapshot;
use xlqy_wire::AssistantConfigState;

/// A decoded original-client assistant config file.
#[derive(Debug)]
pub(crate) struct ImportedFile {
    pub config: AssistantConfigState,
    pub statistics: Snapshot,
}
