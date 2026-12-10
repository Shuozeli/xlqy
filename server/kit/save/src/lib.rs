//! Component saves for game characters.
//!
//! A character is saved as a set of named components. Each component carries
//! its own version, so one part of a character can change its format without
//! touching the rest:
//!
//! ```json
//! {
//!   "format": "my-game-character",
//!   "envelope": 1,
//!   "saved_at_unix_ms": 1765000000000,
//!   "components": {
//!     "wallet": { "v": 2, "data": { "gold": 10 } },
//!     "bag":    { "v": 1, "data": { "slots": [] } }
//!   }
//! }
//! ```
//!
//! Rules (the game cannot turn them off):
//! - A save of another format, or of an envelope version this crate does not
//!   know, is refused.
//! - A component saved by a newer server (version above the current one) is
//!   refused; one saved by an older server is upgraded one version at a time
//!   by the component's own [`Component::upgrade`].
//! - A required component that is missing is refused, and so is any component
//!   the game neither reads nor has retired. Nothing is silently dropped or
//!   replaced by a default.
//!
//! The crate knows no game: the component names, their data and their
//! upgrades are all the game's. See `docs/design/kit-capabilities.md` §3.2.

use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::fmt;

/// The envelope version this crate writes and reads.
pub const ENVELOPE_VERSION: u32 = 1;

/// One part of a character's save, with its own name and version.
pub trait Component: Serialize + DeserializeOwned {
    /// The component's name in the save. Never reuse a retired name.
    const KEY: &'static str;
    /// The version this code writes. Start at 1; raise it with every format
    /// change and teach [`Component::upgrade`] the step.
    const VERSION: u32;
    /// Upgrade `data` saved at version `from` to `from + 1`. Called once per
    /// step, oldest first. The default refuses: a component without upgrades
    /// accepts only its current version.
    fn upgrade(from: u32, data: &mut Value) -> Result<(), String> {
        let _ = data;
        Err(format!("no upgrade from version {from}"))
    }
}

/// Why a save could not be written or read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveError {
    /// The text is not a JSON object.
    Malformed(String),
    /// The save belongs to another format.
    WrongFormat { expected: String, found: String },
    /// The envelope version is not [`ENVELOPE_VERSION`].
    UnknownEnvelope(u64),
    /// A required component is absent.
    Missing(String),
    /// A component's version is 0, or newer than the code that reads it.
    UnsupportedVersion {
        key: String,
        found: u64,
        current: u32,
    },
    /// An upgrade step failed.
    UpgradeFailed {
        key: String,
        from: u32,
        reason: String,
    },
    /// A component's data does not decode into its type, or does not encode.
    BadData { key: String, reason: String },
    /// Components that were neither read nor retired.
    Unread(Vec<String>),
    /// The same component was written twice.
    Duplicate(String),
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(reason) => write!(f, "malformed save: {reason}"),
            Self::WrongFormat { expected, found } => {
                write!(f, "save format '{found}' is not '{expected}'")
            }
            Self::UnknownEnvelope(v) => write!(f, "unknown save envelope version {v}"),
            Self::Missing(key) => write!(f, "save is missing component '{key}'"),
            Self::UnsupportedVersion {
                key,
                found,
                current,
            } => write!(
                f,
                "component '{key}' has version {found}; this server reads 1..={current}"
            ),
            Self::UpgradeFailed { key, from, reason } => {
                write!(
                    f,
                    "component '{key}' failed to upgrade from version {from}: {reason}"
                )
            }
            Self::BadData { key, reason } => write!(f, "component '{key}' has bad data: {reason}"),
            Self::Unread(keys) => write!(f, "save has unknown components: {}", keys.join(", ")),
            Self::Duplicate(key) => write!(f, "component '{key}' written twice"),
        }
    }
}

impl std::error::Error for SaveError {}

/// Builds one save.
#[derive(Debug)]
pub struct SaveWriter {
    format: String,
    components: Map<String, Value>,
}

impl SaveWriter {
    pub fn new(format: impl Into<String>) -> Self {
        Self {
            format: format.into(),
            components: Map::new(),
        }
    }

    /// Add a typed component at its current version.
    pub fn put<C: Component>(&mut self, component: &C) -> Result<(), SaveError> {
        let data = serde_json::to_value(component).map_err(|e| SaveError::BadData {
            key: C::KEY.into(),
            reason: e.to_string(),
        })?;
        self.put_value(C::KEY, C::VERSION, data)
    }

    /// Add a component given as JSON, for games that keep a component's data
    /// as a value rather than a type of its own.
    pub fn put_value(&mut self, key: &str, version: u32, data: Value) -> Result<(), SaveError> {
        if version == 0 {
            return Err(SaveError::UnsupportedVersion {
                key: key.into(),
                found: 0,
                current: 0,
            });
        }
        if self.components.contains_key(key) {
            return Err(SaveError::Duplicate(key.into()));
        }
        let mut entry = Map::new();
        entry.insert("v".into(), Value::from(version));
        entry.insert("data".into(), data);
        self.components.insert(key.into(), Value::Object(entry));
        Ok(())
    }

    /// The finished save as a JSON value.
    pub fn into_value(self, saved_at_unix_ms: u64) -> Value {
        let mut root = Map::new();
        root.insert("format".into(), Value::from(self.format));
        root.insert("envelope".into(), Value::from(ENVELOPE_VERSION));
        root.insert("saved_at_unix_ms".into(), Value::from(saved_at_unix_ms));
        root.insert("components".into(), Value::Object(self.components));
        Value::Object(root)
    }

    /// The finished save as JSON text.
    pub fn finish(self, saved_at_unix_ms: u64) -> String {
        self.into_value(saved_at_unix_ms).to_string()
    }
}

/// Whether `value` is a component save (of any format). Games use this to
/// tell their older, pre-component saves apart.
pub fn is_component_save(value: &Value) -> bool {
    value.get("components").is_some() && value.get("envelope").is_some()
}

/// Reads one save. Take every component the game knows, retire the ones it
/// dropped, then call [`SaveReader::finish`].
#[derive(Debug)]
pub struct SaveReader {
    saved_at_unix_ms: u64,
    components: Map<String, Value>,
    upgraded: BTreeSet<String>,
}

impl SaveReader {
    /// Parse a save of `format`.
    pub fn parse(json: &str, format: &str) -> Result<Self, SaveError> {
        let value: Value =
            serde_json::from_str(json).map_err(|e| SaveError::Malformed(e.to_string()))?;
        Self::from_value(value, format)
    }

    pub fn from_value(value: Value, format: &str) -> Result<Self, SaveError> {
        let Value::Object(mut root) = value else {
            return Err(SaveError::Malformed("not an object".into()));
        };
        let found = root
            .get("format")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if found != format {
            return Err(SaveError::WrongFormat {
                expected: format.into(),
                found: found.into(),
            });
        }
        let envelope = root.get("envelope").and_then(Value::as_u64).unwrap_or(0);
        if envelope != u64::from(ENVELOPE_VERSION) {
            return Err(SaveError::UnknownEnvelope(envelope));
        }
        let saved_at_unix_ms = root
            .get("saved_at_unix_ms")
            .and_then(Value::as_u64)
            .ok_or_else(|| SaveError::Malformed("missing saved_at_unix_ms".into()))?;
        let Some(Value::Object(components)) = root.remove("components") else {
            return Err(SaveError::Malformed("components is not an object".into()));
        };
        Ok(Self {
            saved_at_unix_ms,
            components,
            upgraded: BTreeSet::new(),
        })
    }

    pub fn saved_at_unix_ms(&self) -> u64 {
        self.saved_at_unix_ms
    }

    /// Take a required typed component, upgraded to its current version.
    pub fn take<C: Component>(&mut self) -> Result<C, SaveError> {
        self.take_opt::<C>()?
            .ok_or_else(|| SaveError::Missing(C::KEY.into()))
    }

    /// Take an optional typed component.
    pub fn take_opt<C: Component>(&mut self) -> Result<Option<C>, SaveError> {
        let Some(data) = self.take_value_opt(C::KEY, C::VERSION, C::upgrade)? else {
            return Ok(None);
        };
        serde_json::from_value(data)
            .map(Some)
            .map_err(|e| SaveError::BadData {
                key: C::KEY.into(),
                reason: e.to_string(),
            })
    }

    /// Take a required component as JSON, upgraded to `current`.
    pub fn take_value(
        &mut self,
        key: &str,
        current: u32,
        upgrade: impl Fn(u32, &mut Value) -> Result<(), String>,
    ) -> Result<Value, SaveError> {
        self.take_value_opt(key, current, upgrade)?
            .ok_or_else(|| SaveError::Missing(key.into()))
    }

    /// Take an optional component as JSON, upgraded to `current`.
    pub fn take_value_opt(
        &mut self,
        key: &str,
        current: u32,
        upgrade: impl Fn(u32, &mut Value) -> Result<(), String>,
    ) -> Result<Option<Value>, SaveError> {
        let Some(entry) = self.components.remove(key) else {
            return Ok(None);
        };
        let Value::Object(mut entry) = entry else {
            return Err(SaveError::BadData {
                key: key.into(),
                reason: "entry is not an object".into(),
            });
        };
        let found = entry.get("v").and_then(Value::as_u64).unwrap_or(0);
        if found == 0 || found > u64::from(current) {
            return Err(SaveError::UnsupportedVersion {
                key: key.into(),
                found,
                current,
            });
        }
        let mut data = entry.remove("data").ok_or_else(|| SaveError::BadData {
            key: key.into(),
            reason: "no data".into(),
        })?;
        let mut version = found as u32;
        while version < current {
            upgrade(version, &mut data).map_err(|reason| SaveError::UpgradeFailed {
                key: key.into(),
                from: version,
                reason,
            })?;
            version += 1;
            self.upgraded.insert(key.into());
        }
        Ok(Some(data))
    }

    /// Accept and drop a component the game no longer has.
    pub fn retire(&mut self, key: &str) {
        if self.components.remove(key).is_some() {
            self.upgraded.insert(key.into());
        }
    }

    /// Finish reading. Fails if any component was neither taken nor retired.
    /// Returns the names of the components that were upgraded or retired; when
    /// it is not empty, the caller should write the save back.
    pub fn finish(self) -> Result<BTreeSet<String>, SaveError> {
        if !self.components.is_empty() {
            return Err(SaveError::Unread(self.components.keys().cloned().collect()));
        }
        Ok(self.upgraded)
    }
}

#[cfg(test)]
mod tests;
