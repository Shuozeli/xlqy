//! Reusable semantic value and sequence matchers.

use std::{fmt, marker::PhantomData};

use crate::DiffKind;

/// One successful typed field read supplied to a matcher.
#[derive(Clone, Debug)]
pub struct FieldSample<T> {
    /// Index within the selected temporal frame sequence.
    pub index: usize,
    /// Actual typed value.
    pub value: T,
}

/// A mismatch returned by a reusable matcher.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleFailure {
    /// Sample index which first demonstrates this mismatch.
    pub sample_index: usize,
    /// Structured expected-value description.
    pub expected: String,
    /// Actual value.
    pub actual: String,
    /// Machine-readable mismatch category.
    pub kind: DiffKind,
}

/// A named rule evaluated over one or more typed samples.
pub trait ValueRule<T>: Send + Sync {
    /// Stable expected-value description used before evaluation.
    fn description(&self) -> String;
    /// Returns every mismatch in the selected sequence.
    fn evaluate(&self, samples: &[FieldSample<T>]) -> Vec<RuleFailure>;
}

/// Equality matcher.
#[derive(Clone, Debug)]
pub struct Equals<T> {
    expected: T,
}

impl<T> Equals<T> {
    /// Constructs an equality matcher.
    pub const fn new(expected: T) -> Self {
        Self { expected }
    }
}

impl<T> ValueRule<T> for Equals<T>
where
    T: PartialEq + fmt::Display + Send + Sync,
{
    fn description(&self) -> String {
        format!("equals {}", self.expected)
    }

    fn evaluate(&self, samples: &[FieldSample<T>]) -> Vec<RuleFailure> {
        samples
            .iter()
            .filter(|sample| sample.value != self.expected)
            .map(|sample| RuleFailure {
                sample_index: sample.index,
                expected: self.expected.to_string(),
                actual: sample.value.to_string(),
                kind: DiffKind::WrongValue,
            })
            .collect()
    }
}

/// Inclusive numeric/ordered upper-bound matcher.
#[derive(Clone, Debug)]
pub struct AtMost<T> {
    maximum: T,
}

impl<T> AtMost<T> {
    /// Constructs an inclusive upper bound.
    pub const fn new(maximum: T) -> Self {
        Self { maximum }
    }
}

impl<T> ValueRule<T> for AtMost<T>
where
    T: PartialOrd + fmt::Display + Send + Sync,
{
    fn description(&self) -> String {
        format!("at most {}", self.maximum)
    }

    fn evaluate(&self, samples: &[FieldSample<T>]) -> Vec<RuleFailure> {
        samples
            .iter()
            .filter(|sample| sample.value > self.maximum)
            .map(|sample| RuleFailure {
                sample_index: sample.index,
                expected: format!("<= {}", self.maximum),
                actual: sample.value.to_string(),
                kind: DiffKind::WrongValue,
            })
            .collect()
    }
}

/// Nondecreasing sequence matcher.
#[derive(Clone, Copy, Debug, Default)]
pub struct Monotonic<T>(PhantomData<fn() -> T>);

impl<T> Monotonic<T> {
    /// Constructs a nondecreasing matcher.
    pub const fn new() -> Self {
        Self(PhantomData)
    }
}

impl<T> ValueRule<T> for Monotonic<T>
where
    T: PartialOrd + fmt::Display + Send + Sync,
{
    fn description(&self) -> String {
        "monotonic nondecreasing".into()
    }

    fn evaluate(&self, samples: &[FieldSample<T>]) -> Vec<RuleFailure> {
        samples
            .windows(2)
            .filter(|pair| pair[1].value < pair[0].value)
            .map(|pair| RuleFailure {
                sample_index: pair[1].index,
                expected: format!(">= previous {}", pair[0].value),
                actual: pair[1].value.to_string(),
                kind: DiffKind::StaleRevision,
            })
            .collect()
    }
}

/// Stable-value sequence matcher.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stable<T>(PhantomData<fn() -> T>);

impl<T> Stable<T> {
    /// Constructs a stable-value matcher.
    pub const fn new() -> Self {
        Self(PhantomData)
    }
}

impl<T> ValueRule<T> for Stable<T>
where
    T: PartialEq + fmt::Display + Send + Sync,
{
    fn description(&self) -> String {
        "stable".into()
    }

    fn evaluate(&self, samples: &[FieldSample<T>]) -> Vec<RuleFailure> {
        let Some(first) = samples.first() else {
            return Vec::new();
        };
        samples
            .iter()
            .skip(1)
            .filter(|sample| sample.value != first.value)
            .map(|sample| RuleFailure {
                sample_index: sample.index,
                expected: format!("unchanged from {}", first.value),
                actual: sample.value.to_string(),
                kind: DiffKind::IllegalChange,
            })
            .collect()
    }
}
