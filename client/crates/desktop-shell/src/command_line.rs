//! The process arguments and environment, as plain data for tests.

use std::collections::HashMap;
use std::ffi::OsString;

/// A snapshot of the environment variables the shell reads.
#[derive(Clone, Debug, Default)]
pub struct Environment(HashMap<String, OsString>);

impl Environment {
    pub fn of_process() -> Self {
        Self(
            std::env::vars_os()
                .filter_map(|(name, value)| Some((name.into_string().ok()?, value)))
                .collect(),
        )
    }

    pub fn from_pairs(pairs: &[(&str, &str)]) -> Self {
        Self(
            pairs
                .iter()
                .map(|(name, value)| ((*name).to_owned(), OsString::from(value)))
                .collect(),
        )
    }

    /// A packaged setting that the variable `name` overrides.
    pub fn set_default(&mut self, name: &str, value: &str) {
        if self.path(name).is_none() {
            self.0.insert(name.to_owned(), value.into());
        }
    }

    /// The value of `name`; an empty value counts as unset.
    pub fn path(&self, name: &str) -> Option<OsString> {
        self.0.get(name).filter(|value| !value.is_empty()).cloned()
    }

    pub fn text(&self, name: &str) -> Option<String> {
        self.path(name)?.into_string().ok()
    }

    pub fn is_on(&self, name: &str) -> bool {
        self.text(name).as_deref() == Some("1")
    }
}

/// Arguments of the restarted game after the login screen's 联网版/单机版
/// switch: the same as now, with the explicit mode flag replaced.
pub fn relaunch_args(current: &[String], offline: bool) -> Vec<String> {
    let mut args: Vec<String> = current
        .iter()
        .filter(|arg| !matches!(arg.as_str(), "--offline" | "--online"))
        .cloned()
        .collect();
    args.push(if offline { "--offline" } else { "--online" }.to_owned());
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relaunch_replaces_the_mode_flag_and_keeps_the_rest() {
        // Arrange
        let current = ["--offline", "--xlqy-content=/games/content"].map(str::to_owned);

        // Act
        let args = relaunch_args(&current, false);

        // Assert
        assert_eq!(args, ["--xlqy-content=/games/content", "--online"]);
    }

    #[test]
    fn a_packaged_setting_gives_way_to_the_variable() {
        // Arrange
        let mut set = Environment::from_pairs(&[("XLQY_MODE", "online")]);
        let mut unset = Environment::default();

        // Act
        set.set_default("XLQY_MODE", "offline");
        unset.set_default("XLQY_MODE", "offline");

        // Assert
        assert_eq!(set.text("XLQY_MODE").as_deref(), Some("online"));
        assert_eq!(unset.text("XLQY_MODE").as_deref(), Some("offline"));
    }

    #[test]
    fn empty_variables_count_as_unset() {
        // Arrange
        let environment =
            Environment::from_pairs(&[("XLQY_SAVE_DIR", ""), ("XLQY_MODE", "offline")]);

        // Act
        let values = (
            environment.path("XLQY_SAVE_DIR"),
            environment.text("XLQY_MODE"),
        );

        // Assert
        assert_eq!(values, (None, Some("offline".to_owned())));
    }
}
