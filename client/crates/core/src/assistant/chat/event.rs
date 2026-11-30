#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    Enabled(bool),
    Channel(u8),
    Interval(u32),
    Lines(String),
}
