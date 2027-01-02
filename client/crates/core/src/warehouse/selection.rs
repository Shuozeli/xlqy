use std::collections::BTreeMap;

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub page: usize,
    pub query: String,
    /// None keeps the original cursor-based movement.
    pub deposit: Option<bool>,
    pub picked: BTreeMap<u16, u64>,
    pub confirming: bool,
}

#[derive(Clone)]
pub enum Edit {
    Mode(Option<bool>),
    Query(String),
    Page(usize),
    Toggle(Vec<(u16, u64)>),
    Clear,
    Review(bool),
}

impl Selection {
    pub(crate) fn clear_selection(&mut self) {
        self.picked.clear();
        self.confirming = false;
    }

    pub(crate) fn apply(&mut self, edit: Edit) {
        self.confirming = false;
        match edit {
            Edit::Mode(deposit) => {
                *self = Self {
                    deposit,
                    ..Self::default()
                }
            }
            Edit::Query(text) => {
                self.query = text;
                self.page = 0;
            }
            Edit::Page(page) => {
                self.page = page.min((crate::STORE_SLOT_COUNT / crate::BAG_PAGE_SLOTS - 1) as usize)
            }
            Edit::Toggle(rows) if self.deposit.is_some() => {
                if rows.iter().all(|(slot, _)| self.picked.contains_key(slot)) {
                    for (slot, _) in rows {
                        self.picked.remove(&slot);
                    }
                } else {
                    for (slot, guard) in rows {
                        if guard != 0 && self.picked.len() < crate::STORE_BATCH_LIMIT {
                            self.picked.entry(slot).or_insert(guard);
                        }
                    }
                }
            }
            Edit::Toggle(_) => {}
            Edit::Clear => self.clear_selection(),
            Edit::Review(yes) => self.confirming = yes && !self.picked.is_empty(),
        }
    }
}
