use super::Resource;

/// Local editor intent. Saving remains a separate, revision-checked operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    Master(bool),
    Enabled(Resource, bool),
    Threshold(Resource, i32),
    Interval(Resource, i32),
    ItemName(Resource, String),
}
