//! The server's rules in `data/`, for the tests which compare them with what
//! the windows show.

pub(crate) use serde_json::Value;

/// `path` is relative to `data/`.
pub(crate) fn rules(path: &str) -> Value {
    let path = format!("{}/../../../data/{path}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).expect("the rules");
    serde_json::from_str(&text).expect("JSON")
}

/// Every number written in `text`, without its sign.
pub(crate) fn numbers(text: &str) -> Vec<f64> {
    text.split(|c: char| !c.is_ascii_digit() && c != '.')
        .filter_map(|part| part.parse().ok())
        .collect()
}
