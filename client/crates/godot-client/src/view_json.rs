//! Putting together the values that go to the phone's own scripts.

use serde_json::Value;

/// `base` with the entries of `more` added; an entry of `more` wins.
pub(crate) fn with(mut base: Value, more: Value) -> Value {
    if let (Value::Object(base), Value::Object(more)) = (&mut base, more) {
        base.extend(more);
    }
    base
}

#[cfg(test)]
#[path = "view_json_tests.rs"]
mod tests;
