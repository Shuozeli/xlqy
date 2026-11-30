//! Typed selectors and stable bindings for dynamic runtime identities.

use std::{fmt, marker::PhantomData};

/// A validated name used to bind one dynamic runtime identity.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BindingName(String);

impl BindingName {
    /// Validates a binding name.
    pub fn new(value: impl Into<String>) -> Result<Self, SelectorError> {
        let value = value.into();
        if !is_identifier(&value) {
            return Err(SelectorError::InvalidBindingName(value));
        }
        Ok(Self(value))
    }

    /// Returns the stable string representation.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for BindingName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Entity kinds understood by semantic selectors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EntityKind {
    /// The local or a remote player.
    Player,
    /// A non-player character.
    Npc,
    /// An ordinary hostile monster.
    Monster,
    /// A source-classified BOSS.
    Boss,
    /// A gatherable world entity.
    Gather,
}

/// Marker type for an entity selector.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EntityTarget;

/// The required cardinality policy for a selector.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cardinality {
    /// Exactly one match is required.
    Unique,
    /// At least one match is required and all matches are returned.
    OneOrMore,
}

/// A selector which has declared how multiple matches are handled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selector<T> {
    entity_kind: Option<EntityKind>,
    name: Option<String>,
    cardinality: Cardinality,
    marker: PhantomData<fn() -> T>,
}

impl<T> Selector<T> {
    /// Returns the declared cardinality.
    pub const fn cardinality(&self) -> Cardinality {
        self.cardinality
    }
}

impl Selector<EntityTarget> {
    /// Returns the optional entity-kind filter.
    pub const fn entity_kind(&self) -> Option<EntityKind> {
        self.entity_kind
    }

    /// Returns the optional exact name filter.
    pub fn name_filter(&self) -> Option<&str> {
        self.name.as_deref()
    }
}

/// An entity selector before its cardinality is declared.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EntitySelectorBuilder {
    entity_kind: Option<EntityKind>,
    name: Option<String>,
}

impl EntitySelectorBuilder {
    /// Adds an entity-kind filter.
    pub fn kind(mut self, entity_kind: EntityKind) -> Self {
        self.entity_kind = Some(entity_kind);
        self
    }

    /// Adds an exact display-name filter.
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Requires exactly one entity to match.
    pub fn unique(self) -> Selector<EntityTarget> {
        Selector {
            entity_kind: self.entity_kind,
            name: self.name,
            cardinality: Cardinality::Unique,
            marker: PhantomData,
        }
    }

    /// Requires at least one entity and permits multiple matches.
    pub fn one_or_more(self) -> Selector<EntityTarget> {
        Selector {
            entity_kind: self.entity_kind,
            name: self.name,
            cardinality: Cardinality::OneOrMore,
            marker: PhantomData,
        }
    }
}

/// Starts an entity selector.
pub fn entity() -> EntitySelectorBuilder {
    EntitySelectorBuilder::default()
}

/// A selector must declare its cardinality before it can be bound.
///
/// ```compile_fail
/// use xlqy_testkit::{entity, BindingSpec};
/// let _invalid = BindingSpec::new("guide", entity().name("新手指导员"));
/// ```
pub struct SelectorTypeSafetyExample;

/// One named selector binding in a scenario plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BindingSpec {
    /// Stable binding name.
    pub name: BindingName,
    /// Typed entity selector.
    pub selector: Selector<EntityTarget>,
}

impl BindingSpec {
    /// Builds and validates a binding.
    pub fn new(
        name: impl Into<String>,
        selector: Selector<EntityTarget>,
    ) -> Result<Self, SelectorError> {
        Ok(Self {
            name: BindingName::new(name)?,
            selector,
        })
    }
}

/// Selector construction failures.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelectorError {
    /// A binding name was empty or contained unsupported characters.
    InvalidBindingName(String),
}

impl fmt::Display for SelectorError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidBindingName(value) => {
                write!(formatter, "invalid selector binding name: {value:?}")
            }
        }
    }
}

impl std::error::Error for SelectorError {}

fn is_identifier(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selector_requires_an_explicit_cardinality_method() {
        let selector = entity().kind(EntityKind::Npc).name("新手指导员").unique();
        assert_eq!(selector.cardinality(), Cardinality::Unique);
        assert_eq!(selector.entity_kind(), Some(EntityKind::Npc));
        assert_eq!(selector.name_filter(), Some("新手指导员"));
    }

    #[test]
    fn binding_names_are_stable_identifiers() {
        assert!(BindingName::new("newbie-guide").is_ok());
        assert!(BindingName::new("newbie guide").is_err());
        assert!(BindingName::new("").is_err());
    }
}
