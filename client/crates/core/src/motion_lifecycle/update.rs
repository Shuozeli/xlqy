use super::MotionVersions;

impl MotionVersions {
    pub fn accept_plan(&mut self, actor_id: &str, movement_id: u64) -> bool {
        if actor_id.is_empty()
            || movement_id == 0
            || self
                .latest
                .get(actor_id)
                .is_some_and(|(latest, _)| *latest >= movement_id)
        {
            return false;
        }
        self.latest.insert(actor_id.into(), (movement_id, false));
        self.reaffirmed.insert(actor_id.into(), (movement_id, 0));
        true
    }

    pub fn accept_reaffirm(&mut self, actor_id: &str, movement_id: u64, seq: u64) -> bool {
        if actor_id.is_empty()
            || movement_id == 0
            || seq == 0
            || self.latest.get(actor_id) != Some(&(movement_id, false))
            || self
                .reaffirmed
                .get(actor_id)
                .is_some_and(|(_, latest_seq)| *latest_seq >= seq)
        {
            return false;
        }
        self.reaffirmed.insert(actor_id.into(), (movement_id, seq));
        true
    }

    pub fn accept_stop(&mut self, actor_id: &str, movement_id: u64) -> bool {
        if actor_id.is_empty()
            || movement_id == 0
            || self.latest.get(actor_id).is_some_and(|(latest, closed)| {
                *latest > movement_id || (*latest == movement_id && *closed)
            })
        {
            return false;
        }
        self.latest.insert(actor_id.into(), (movement_id, true));
        self.reaffirmed.remove(actor_id);
        true
    }

    pub fn clear(&mut self) {
        self.latest.clear();
        self.reaffirmed.clear();
    }

    pub fn retain_actors(&mut self, ids: &[&str]) {
        self.latest.retain(|id, _| ids.contains(&id.as_str()));
        self.reaffirmed.retain(|id, _| ids.contains(&id.as_str()));
    }
}
