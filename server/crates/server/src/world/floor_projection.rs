use super::{ClientView, FloorItem, FloorItemView, S2cMsg, SessionVisibility};

impl SessionVisibility {
    pub(super) fn source_item_list(items: &[FloorItemView]) -> Vec<FloorItemView> {
        let mut seen = std::collections::HashSet::new();
        items
            .iter()
            .filter(|item| seen.insert(item.id.as_str()))
            .cloned()
            .collect()
    }
    pub(super) fn source_floor_ids_in(
        items: &[FloorItemView],
        view: &ClientView,
    ) -> std::collections::HashSet<String> {
        items
            .iter()
            .filter(|item| view.source_introduces(item.x, item.y))
            .map(|item| item.id.clone())
            .collect()
    }

    /// Those of the map's `items` the client has in its source `m_NearList`,
    /// in admission order: a reintroduced item appends to this connection's
    /// list, even if its authoritative world node is older than another's.
    pub(crate) fn source_floor_items_of<'a>(
        &self,
        map_id: &str,
        items: &'a [FloorItem],
    ) -> Vec<&'a FloorItem> {
        if self.map_id != map_id || self.source_floor_ids.is_empty() {
            return Vec::new();
        }
        let mut lying = std::collections::HashMap::new();
        for item in items {
            if self.source_floor_ids.contains(&item.id) {
                lying.entry(item.id.as_str()).or_insert(item);
            }
        }
        self.visible_floor_items
            .iter()
            .filter_map(|item| lying.remove(item.id.as_str()))
            .collect()
    }

    /// The source `m_NearList` floor items in admission order: the client
    /// list restricted to what the player-centred source box admitted.
    #[cfg(test)]
    pub(crate) fn source_floor_items(&self, map_id: &str) -> Vec<FloorItemView> {
        if self.map_id != map_id {
            return Vec::new();
        }
        self.visible_floor_items
            .iter()
            .filter(|item| self.source_floor_ids.contains(&item.id))
            .cloned()
            .collect()
    }

    /// AutoPickItem's KmNameNode::Delete leaves the server's m_NearList entry
    /// intact. Remember that local deletion separately from global removal.
    pub(crate) fn suppress_floor_item(&mut self, map_id: &str, id: &str) -> Option<S2cMsg> {
        let removed = self.remove_floor_item(map_id, id)?;
        self.locally_rejected_floor_ids.insert(id.to_owned());
        Some(removed)
    }

    /// A real server disappearance retires both lists, even if the client
    /// already deleted its node. Another introduction may reuse the source ID.
    pub(crate) fn forget_floor_item(&mut self, map_id: &str, id: &str) -> Option<S2cMsg> {
        if self.map_id != map_id {
            return None;
        }
        self.locally_rejected_floor_ids.remove(id);
        self.remove_floor_item(map_id, id)
    }

    fn remove_floor_item(&mut self, map_id: &str, id: &str) -> Option<S2cMsg> {
        if self.map_id != map_id {
            return None;
        }
        let index = self
            .visible_floor_items
            .iter()
            .position(|item| item.id == id)?;
        self.source_floor_ids.remove(id);
        Some(S2cMsg::FloorItem {
            item: self.visible_floor_items.remove(index),
            appeared: false,
        })
    }
}
