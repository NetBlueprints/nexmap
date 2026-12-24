use std::sync::Arc;

use imbl::{HashMap, Vector};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::Id;

/// Anything stored in a document collection.
pub trait Entity: Clone {
    fn id(&self) -> &Id;
}

/// An ordered collection with constant-time lookup by id.
///
/// Storage is structurally shared: cloning is constant time and an edit copies
/// only the part it touches. That is what lets undo history simply keep whole
/// documents. File order is preserved, so saved files diff cleanly.
#[derive(Clone)]
pub struct Entities<T: Entity> {
    items: Vector<Arc<T>>,
    index: HashMap<Id, usize>,
}

impl<T: Entity> Default for Entities<T> {
    fn default() -> Self {
        Self { items: Vector::new(), index: HashMap::new() }
    }
}

impl<T: Entity> Entities<T> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &T> + ExactSizeIterator {
        self.items.iter().map(Arc::as_ref)
    }

    pub fn ids(&self) -> impl Iterator<Item = &Id> {
        self.iter().map(Entity::id)
    }

    pub fn contains(&self, id: &str) -> bool {
        self.index.contains_key(id)
    }

    pub fn get(&self, id: &str) -> Option<&T> {
        self.get_shared(id).map(Arc::as_ref)
    }

    /// The shared pointer itself, for renderers that keep an object across frames.
    pub fn get_shared(&self, id: &str) -> Option<&Arc<T>> {
        self.items.get(*self.index.get(id)?)
    }

    pub fn position(&self, id: &str) -> Option<usize> {
        self.index.get(id).copied()
    }

    pub fn at(&self, position: usize) -> Option<&T> {
        self.items.get(position).map(Arc::as_ref)
    }

    /// Adds an object, or replaces the one that already has its id in place.
    /// Returns the object that was replaced.
    pub fn insert(&mut self, item: T) -> Option<Arc<T>> {
        match self.position(item.id().as_str()) {
            Some(position) => Some(self.items.set(position, Arc::new(item))),
            None => {
                self.index.insert(item.id().clone(), self.items.len());
                self.items.push_back(Arc::new(item));
                None
            }
        }
    }

    /// Edits one object. Returns `None`, without calling `edit`, if it is gone.
    /// An `edit` that changes the object's id has the change reverted, because
    /// every reference to the object would dangle.
    pub fn update<R>(&mut self, id: &str, edit: impl FnOnce(&mut T) -> R) -> Option<R>
    where
        T: EntityMut,
    {
        let position = self.position(id)?;
        let item = Arc::make_mut(self.items.get_mut(position)?);
        let original = item.id().clone();
        let result = edit(item);
        if *item.id() != original {
            item.set_id(original);
        }
        Some(result)
    }

    pub fn remove(&mut self, id: &str) -> Option<Arc<T>> {
        let position = self.position(id)?;
        let removed = self.items.remove(position);
        self.reindex();
        Some(removed)
    }

    /// Keeps the objects `keep` accepts. Prefer this to repeated `remove`: the
    /// index is rebuilt once.
    pub fn retain(&mut self, mut keep: impl FnMut(&T) -> bool) {
        let before = self.items.len();
        self.items.retain(|item| keep(item));
        if self.items.len() != before {
            self.reindex();
        }
    }

    /// True when both collections hold the very same storage objects. A cheap
    /// "nothing changed" test for caches; `false` does not prove a difference.
    pub fn same(&self, other: &Self) -> bool {
        self.items.ptr_eq(&other.items)
            || (self.items.len() == other.items.len()
                && self.items.iter().zip(other.items.iter()).all(|(a, b)| Arc::ptr_eq(a, b)))
    }

    fn reindex(&mut self) {
        self.index = self.items.iter().enumerate().map(|(i, item)| (item.id().clone(), i)).collect();
    }
}

/// Lets [`Entities::update`] restore an id. Implemented for every stored type.
pub trait EntityMut: Entity {
    fn set_id(&mut self, id: Id);
}

impl<T: Entity + PartialEq> PartialEq for Entities<T> {
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len()
            && self.items.iter().zip(other.items.iter()).all(|(a, b)| Arc::ptr_eq(a, b) || a == b)
    }
}

impl<T: Entity + std::fmt::Debug> std::fmt::Debug for Entities<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

/// A repeated id keeps its first position and its last value.
impl<T: Entity> FromIterator<T> for Entities<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let mut entities = Self::new();
        for item in iter {
            entities.insert(item);
        }
        entities
    }
}

impl<T: Entity> Extend<T> for Entities<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        for item in iter {
            self.insert(item);
        }
    }
}

impl<T: Entity + Serialize> Serialize for Entities<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.iter())
    }
}

impl<'de, T: Entity + Deserialize<'de>> Deserialize<'de> for Entities<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Vec::<T>::deserialize(deserializer)?.into_iter().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Device, DeviceType};

    fn device(id: &str) -> Device {
        Device {
            id: id.into(),
            name: id.to_uppercase(),
            ..Device::new(DeviceType::Switch, 0., 0., "l".into())
        }
    }

    fn ids(e: &Entities<Device>) -> Vec<&str> {
        e.ids().map(Id::as_str).collect()
    }

    #[test]
    fn lookup_survives_removal() {
        let mut e: Entities<_> = ["a", "b", "c", "d"].map(device).into_iter().collect();
        e.remove("b");
        assert_eq!(ids(&e), ["a", "c", "d"]);
        assert_eq!(e.get("d").unwrap().name, "D");
        assert!(e.get("b").is_none());
        e.retain(|d| d.id.as_str() != "a");
        assert_eq!(e.position("d"), Some(1));
    }

    #[test]
    fn a_clone_is_unaffected_by_later_edits() {
        let before: Entities<_> = ["a", "b"].map(device).into_iter().collect();
        let mut after = before.clone();
        assert!(before.same(&after));
        after.update("a", |d| d.name = "changed".into());
        assert_eq!(before.get("a").unwrap().name, "A");
        assert!(!before.same(&after));
        assert_ne!(before, after);
    }

    #[test]
    fn an_edit_cannot_change_an_id() {
        let mut e: Entities<_> = [device("a")].into_iter().collect();
        e.update("a", |d| d.id = "z".into());
        assert_eq!(ids(&e), ["a"]);
        assert!(e.contains("a"));
    }

    #[test]
    fn inserting_an_existing_id_replaces_in_place() {
        let mut e: Entities<_> = ["a", "b"].map(device).into_iter().collect();
        let old = e.insert(Device { name: "new".into(), ..device("a") });
        assert_eq!(old.unwrap().name, "A");
        assert_eq!(ids(&e), ["a", "b"]);
        assert_eq!(e.get("a").unwrap().name, "new");
    }
}
