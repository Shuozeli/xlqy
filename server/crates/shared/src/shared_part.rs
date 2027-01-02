//! [`Shared`]: a part of the character that is cheap to copy.
//!
//! The server copies a character often: every world job hands the session a
//! fresh copy, and a transaction works on one so it can be dropped. Most of
//! a character (1000 bag slots, skills, quest records, assistant settings)
//! does not change between two copies, so those parts are reference-counted:
//! a copy of the character shares them, and the first write to a shared part
//! copies that part alone.
//!
//! It reads and writes like the value itself (`Deref`/`DerefMut`) and is
//! stored exactly as the value is.

use std::{
    ops::{Deref, DerefMut},
    sync::Arc,
};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Shared<T>(Arc<T>);

impl<T> Shared<T> {
    pub fn new(value: T) -> Self {
        Self(Arc::new(value))
    }

    /// Whether two copies still share this part (nothing was written to it).
    pub fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl<T: Clone> Shared<T> {
    pub fn into_inner(self) -> T {
        Arc::unwrap_or_clone(self.0)
    }
}

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T> From<T> for Shared<T> {
    fn from(value: T) -> Self {
        Self::new(value)
    }
}

impl<A, T: FromIterator<A>> FromIterator<A> for Shared<T> {
    fn from_iter<I: IntoIterator<Item = A>>(iter: I) -> Self {
        Self::new(T::from_iter(iter))
    }
}

impl<T> Deref for Shared<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: Clone> DerefMut for Shared<T> {
    fn deref_mut(&mut self) -> &mut T {
        Arc::make_mut(&mut self.0)
    }
}

impl<T: PartialEq> PartialEq<T> for Shared<T> {
    fn eq(&self, other: &T) -> bool {
        **self == *other
    }
}

impl<A: PartialEq<B>, B, const N: usize> PartialEq<[B; N]> for Shared<Vec<A>> {
    fn eq(&self, other: &[B; N]) -> bool {
        self[..] == other[..]
    }
}

impl<'a, T> IntoIterator for &'a Shared<T>
where
    &'a T: IntoIterator,
{
    type Item = <&'a T as IntoIterator>::Item;
    type IntoIter = <&'a T as IntoIterator>::IntoIter;

    fn into_iter(self) -> Self::IntoIter {
        (&**self).into_iter()
    }
}

impl<'a, T: Clone> IntoIterator for &'a mut Shared<T>
where
    &'a mut T: IntoIterator,
{
    type Item = <&'a mut T as IntoIterator>::Item;
    type IntoIter = <&'a mut T as IntoIterator>::IntoIter;

    fn into_iter(self) -> Self::IntoIter {
        (&mut **self).into_iter()
    }
}

impl<T: Serialize> Serialize for Shared<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        (**self).serialize(serializer)
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Shared<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        T::deserialize(deserializer).map(Self::new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_shares_the_part_until_one_side_writes() {
        // Arrange
        let original = Shared::new(vec![1, 2, 3]);
        let mut copy = original.clone();
        let shared_before = copy.is_same(&original);

        // Act
        copy.push(4);

        // Assert
        assert!(shared_before);
        assert!(!copy.is_same(&original));
        assert_eq!(original, vec![1, 2, 3]);
        assert_eq!(copy, vec![1, 2, 3, 4]);
    }

    #[test]
    fn it_is_stored_as_the_value_itself() {
        // Arrange
        let value = Shared::new(vec![1, 2]);

        // Act
        let json = serde_json::to_string(&value).unwrap();
        let back: Shared<Vec<i32>> = serde_json::from_str(&json).unwrap();

        // Assert
        assert_eq!(json, "[1,2]");
        assert_eq!(back, value);
    }
}
