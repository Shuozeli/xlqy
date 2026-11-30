use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandError {
    InvalidIndex { verb: String, value: u64 },
    InvalidArgument { verb: String, value: String },
    UnsupportedAction { verb: String },
}

impl fmt::Display for CommandError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CommandError::InvalidIndex { verb, value } => {
                write!(formatter, "invalid index {value} for {verb}")
            }
            CommandError::InvalidArgument { verb, value } => {
                write!(formatter, "invalid argument {value:?} for {verb}")
            }
            CommandError::UnsupportedAction { verb } => {
                write!(formatter, "unsupported typed action {verb}")
            }
        }
    }
}

impl std::error::Error for CommandError {}
