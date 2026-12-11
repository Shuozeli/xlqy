use super::RemotePresentation;
use crate::{Entity, RemoteMotionPoint, RemoteMotionTrack};
use std::collections::HashSet;

impl RemotePresentation {
    /// Adapt a renderer-owned copy of entities, never the authoritative world.
    pub fn project(
        &mut self,
        map_id: &str,
        entities: &mut [Entity],
        now_ms: u64,
    ) -> Vec<RemoteMotionPoint> {
        self.set_map(map_id);
        let ids: HashSet<_> = entities.iter().map(|entity| entity.id.as_str()).collect();
        self.observed.retain(|id, _| ids.contains(id.as_str()));
        self.planned.retain(|id, _| ids.contains(id.as_str()));
        self.manual.retain(|id, _| ids.contains(id.as_str()));
        self.jumps.retain(|id, _| ids.contains(id.as_str()));
        entities
            .iter_mut()
            .map(|entity| {
                let target = RemoteMotionPoint {
                    x: entity.x as f32,
                    y: entity.y as f32,
                };
                if !matches!(entity.kind.as_str(), "enemy" | "pet" | "summon" | "player") {
                    self.planned.remove(&entity.id);
                    self.manual.remove(&entity.id);
                    return target;
                }
                if let Some(point) = self.jump_point(entity, now_ms) {
                    return point;
                }
                if let Some(planned) = self.planned.get(&entity.id) {
                    // A source RecvSpcRun drives the remote actor without
                    // waiting for a newer visibility snapshot. Its typed
                    // plan likewise owns Stand/Run and mounted idle/run pose;
                    // attack, death, sit, sale, and other actions still win.
                    if matches!(entity.state, 1 | 2 | 4 | 5) && !entity.on_sale {
                        let sample = planned.track.sample(now_ms);
                        entity.direction = i64::from(sample.direction);
                        entity.appearance_action = 0;
                        entity.state = match (planned.mounted, sample.moving) {
                            (true, true) => 5,
                            (true, false) => 4,
                            (false, true) => 2,
                            (false, false) => 1,
                        };
                        return planned.blend.map_or(sample.position, |blend| {
                            blend.apply(sample.position, now_ms)
                        });
                    }
                    // An attack, death, sit or other authoritative action wins.
                    self.planned.remove(&entity.id);
                    self.observed
                        .insert(entity.id.clone(), RemoteMotionTrack::new(target, now_ms));
                    return target;
                }
                if let Some(manual) = self.manual.get(&entity.id) {
                    if entity.kind == "player"
                        && matches!(entity.state, 1 | 2 | 4 | 5)
                        && !entity.on_sale
                    {
                        let sample = manual.sample(now_ms);
                        entity.direction = i64::from(sample.direction);
                        entity.appearance_action = 0;
                        entity.state = match (manual.mounted, sample.moving) {
                            (true, true) => 5,
                            (true, false) => 4,
                            (false, true) => 2,
                            (false, false) => 1,
                        };
                        return sample.position;
                    }
                    self.manual.remove(&entity.id);
                    self.observed
                        .insert(entity.id.clone(), RemoteMotionTrack::new(target, now_ms));
                    return target;
                }
                let track = self
                    .observed
                    .entry(entity.id.clone())
                    .or_insert_with(|| RemoteMotionTrack::new(target, now_ms));
                let current = track.position_at(now_ms);
                let snap =
                    (target.x - current.x).abs() > 512.0 || (target.y - current.y).abs() > 384.0;
                track.observe(target, now_ms, 1_000, snap)
            })
            .collect()
    }
}
