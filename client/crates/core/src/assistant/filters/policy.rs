use super::NameFilter;

impl NameFilter {
    pub fn allows(&self, display_name: &str) -> bool {
        // Assistant.cpp Is*Need*: disabled bypasses the Memo. When enabled,
        // only a nonempty line exactly equal to m_DispName is accepted.
        !self.enabled
            || self
                .lines
                .iter()
                .any(|name| !name.is_empty() && name == display_name)
    }
}
