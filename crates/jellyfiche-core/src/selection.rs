//! Selection by native filename or path and the inode seen in the listing.
use std::{borrow::Borrow, collections::HashMap, hash::Hash};

/// A location together with the inode that was observed there.
/// Use a filename within one directory and a full path across directories.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ItemIdentity<K> {
    pub location: K,
    pub inode: u64,
}

impl<K> ItemIdentity<K> {
    pub fn new(location: K, inode: u64) -> Self {
        Self { location, inode }
    }
}

#[derive(Clone, Debug)]
pub struct Selection<K>(HashMap<K, u64>);

impl<K> Default for Selection<K> {
    fn default() -> Self {
        Self(HashMap::new())
    }
}

impl<K: Eq + Hash> Selection<K> {
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn keys(&self) -> impl Iterator<Item = &K> {
        self.0.keys()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&K, &u64)> {
        self.0.iter()
    }

    pub fn get<Q: Eq + Hash + ?Sized>(&self, location: &Q) -> Option<&u64>
    where
        K: Borrow<Q>,
    {
        self.0.get(location)
    }

    pub fn contains_key<Q: Eq + Hash + ?Sized>(&self, location: &Q) -> bool
    where
        K: Borrow<Q>,
    {
        self.get(location).is_some()
    }

    pub fn contains<Q: Eq + Hash + ?Sized>(&self, item: ItemIdentity<&Q>) -> bool
    where
        K: Borrow<Q>,
    {
        self.get(item.location) == Some(&item.inode)
    }

    pub fn insert(&mut self, location: K, inode: u64) {
        self.0.insert(location, inode);
    }

    /// Pick this identity and release the other items.
    pub fn pick_only(&mut self, item: Option<ItemIdentity<K>>) {
        self.clear();
        if let Some(item) = item {
            self.insert(item.location, item.inode);
        }
    }

    /// Returns whether this identity is now picked. Picking a replacement at
    /// the same location supersedes the old inode.
    pub fn toggle(&mut self, item: ItemIdentity<K>) -> bool {
        if self.get(&item.location) == Some(&item.inode) {
            self.0.remove(&item.location);
            false
        } else {
            self.insert(item.location, item.inode);
            true
        }
    }

    /// Keep only the identities still in a new listing.
    pub fn retain_listed<'a, Q>(&mut self, listed: impl IntoIterator<Item = ItemIdentity<&'a Q>>)
    where
        K: Borrow<Q> + Clone,
        Q: Eq + Hash + 'a + ?Sized,
    {
        if !self.is_empty() {
            self.0 = listed
                .into_iter()
                .filter_map(|item| {
                    let (key, inode) = self.0.get_key_value(item.location)?;
                    (*inode == item.inode).then(|| (key.clone(), *inode))
                })
                .collect();
        }
    }
}

impl<K: Eq + Hash> FromIterator<(K, u64)> for Selection<K> {
    fn from_iter<T: IntoIterator<Item = (K, u64)>>(iter: T) -> Self {
        Self(iter.into_iter().collect())
    }
}

/// The inclusive range in the frontend's current ordering, clamped to the listing.
pub fn range<T>(items: &[T], anchor: usize, target: usize) -> &[T] {
    let Some(last) = items.len().checked_sub(1) else {
        return items;
    };
    &items[anchor.min(target).min(last)..=anchor.max(target).min(last)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::{OsStr, OsString};

    #[test]
    fn keeps_identity_across_reordering_and_drops_replacements() {
        let mut picked = [("same".to_owned(), 1), ("other".to_owned(), 2)]
            .into_iter()
            .collect::<Selection<_>>();
        picked.retain_listed([
            ItemIdentity {
                location: "other",
                inode: 2,
            },
            ItemIdentity {
                location: "same",
                inode: 3,
            },
        ]);
        assert!(picked.contains(ItemIdentity {
            location: "other",
            inode: 2
        }));
        assert!(!picked.contains_key("same"));
    }

    #[test]
    fn toggles_native_name_and_ignores_stale_inode() {
        let mut picked = Selection::<OsString>::default();
        picked.pick_only(Some(ItemIdentity {
            location: "file".into(),
            inode: 1,
        }));
        assert!(picked.toggle(ItemIdentity {
            location: "file".into(),
            inode: 2
        }));
        assert!(!picked.contains(ItemIdentity {
            location: OsStr::new("file"),
            inode: 1
        }));
        assert!(!picked.toggle(ItemIdentity {
            location: "file".into(),
            inode: 2
        }));
        assert!(picked.is_empty());
    }

    #[test]
    fn ranges_follow_the_view_order_in_either_direction() {
        assert_eq!(range(&[5, 2, 4], 9, 1), &[2, 4]);
        assert!(range::<u8>(&[], 1, 2).is_empty());
    }
}
