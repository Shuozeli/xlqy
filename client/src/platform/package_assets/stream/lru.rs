//! Byte-bounded least-recently-used cache of fetched package files.
//!
//! Actor animation renders many frames from a few sheets, and the map
//! renderer re-requests tiles as the camera returns, so a hit refreshes the
//! entry. Files larger than the whole budget are never retained.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

pub struct ByteLru {
    budget: usize,
    bytes: usize,
    files: HashMap<String, Arc<Vec<u8>>>,
    order: VecDeque<String>,
}

impl ByteLru {
    pub fn new(budget: usize) -> Self {
        Self {
            budget,
            bytes: 0,
            files: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn get(&mut self, key: &str) -> Option<Arc<Vec<u8>>> {
        let bytes = self.files.get(key)?.clone();
        if let Some(position) = self.order.iter().position(|entry| entry == key) {
            let entry = self.order.remove(position).unwrap();
            self.order.push_back(entry);
        }
        Some(bytes)
    }

    /// Keep `bytes` under `key`, evicting the least recently used files.
    /// Returns how many files were evicted.
    pub fn insert(&mut self, key: String, bytes: Arc<Vec<u8>>) -> usize {
        if bytes.len() > self.budget || self.files.contains_key(&key) {
            return 0;
        }
        let mut evicted = 0;
        while self.bytes + bytes.len() > self.budget {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if let Some(old) = self.files.remove(&oldest) {
                self.bytes -= old.len();
                evicted += 1;
            }
        }
        self.bytes += bytes.len();
        self.order.push_back(key.clone());
        self.files.insert(key, bytes);
        evicted
    }
}
