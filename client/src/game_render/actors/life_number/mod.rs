pub(super) fn text(enabled: bool, current: i64, maximum: i64) -> Option<String> {
    (enabled && maximum > 0).then(|| format!("{current}/{maximum}"))
}

#[cfg(test)]
mod tests;
