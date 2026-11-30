use super::super::{model::DeferredPlannedRun, RemotePresentation};
use super::model::{
    ManualMotion, ManualPathReply, ManualPathRequest, ManualPathTrack, ManualPhase,
    ManualPlayerRun, ManualPlayerStand,
};
use crate::{
    source_coordinate, Entity, MapCoord, RemoteMotionPoint, RemoteMotionTrack, SOURCE_MAX_SPEED,
};

impl RemotePresentation {
    /// Source `RecvSpcRun` calls `DoCommand(NPC_RUN, raw_dest)` on an existing
    /// remote Mpc. Its `DoRun` calculates a path only on Stand -> Run; repeated
    /// packets keep that route and update the speed.
    pub fn apply_manual_run(
        &mut self,
        run: ManualPlayerRun,
        entity: Option<&Entity>,
        now_ms: u64,
    ) -> Option<ManualPathRequest> {
        let entity =
            entity.filter(|entity| entity.id == run.actor_id && entity.kind == "player")?;
        if run.map_id != self.map_id
            || run.actor_id.is_empty()
            || run.speed == 0
            || run.speed > SOURCE_MAX_SPEED
            || !valid_coord(run.destination)
        {
            return None;
        }
        if let Some(planned) = self.planned.get_mut(&run.actor_id) {
            if planned.track.sample(now_ms).moving {
                planned.track.apply_source_run_speed(run.speed, now_ms);
                planned.mounted = run.mounted;
                let old_destination = planned.track.requested_destination();
                planned.deferred_manual = if run.destination
                    == (MapCoord {
                        x: i32::from(old_destination.0),
                        y: i32::from(old_destination.1),
                    }) {
                    None
                } else {
                    planned.track.next_nonterminal_waypoint(now_ms).map(
                        |(boundary_index, boundary)| DeferredPlannedRun {
                            destination: run.destination,
                            boundary_index,
                            boundary: MapCoord {
                                x: i32::from(boundary.0),
                                y: i32::from(boundary.1),
                            },
                            mounted: run.mounted,
                            speed: run.speed,
                        },
                    )
                };
                return None;
            }
        }
        if let Some(current) = self.manual.get_mut(&run.actor_id) {
            if current.is_running(now_ms) {
                current.change_speed(run.speed, now_ms);
                current.mounted = run.mounted;
                current.deferred_destination =
                    (run.destination != current.request.destination).then_some(run.destination);
                return None;
            }
        }
        let previous_position = self
            .manual
            .remove(&run.actor_id)
            .map(|previous| previous.sample(now_ms).position);
        let origin = self
            .planned
            .remove(&run.actor_id)
            .map(|planned| planned.track.sample(now_ms).position)
            .or(previous_position)
            .or_else(|| {
                self.observed
                    .get(&run.actor_id)
                    .map(|observed| observed.position_at(now_ms))
            })
            .unwrap_or(RemoteMotionPoint {
                x: entity.x as f32,
                y: entity.y as f32,
            });
        if !origin.x.is_finite()
            || !origin.y.is_finite()
            || origin.x < 0.0
            || origin.y < 0.0
            || origin.x > f32::from(u16::MAX)
            || origin.y > f32::from(u16::MAX)
        {
            return None;
        }
        self.next_manual_request_id = self.next_manual_request_id.wrapping_add(1).max(1);
        let request = ManualPathRequest {
            actor_id: run.actor_id.clone(),
            map_id: run.map_id,
            request_id: self.next_manual_request_id,
            start: MapCoord {
                x: i32::from(source_coordinate(origin.x)),
                y: i32::from(source_coordinate(origin.y)),
            },
            destination: run.destination,
            mounted: run.mounted,
        };
        self.manual.insert(
            run.actor_id,
            ManualMotion {
                request: request.clone(),
                deferred_destination: None,
                start: origin,
                direction: (entity.direction.rem_euclid(8)) as u8,
                speed: run.speed,
                mounted: run.mounted,
                phase: ManualPhase::AwaitingPath,
            },
        );
        Some(request)
    }

    /// `KmNpc::OnRun` checks a changed destination after reaching a waypoint,
    /// but before advancing to the next nonterminal segment. The asynchronous
    /// typed path adapter holds the peer at that source waypoint until its
    /// correlated response arrives; it never guesses the next segment.
    pub fn begin_deferred_manual_paths(&mut self, now_ms: u64) -> Vec<ManualPathRequest> {
        let mut requests = Vec::new();
        let reached_planned = self
            .planned
            .iter()
            .filter_map(|(actor_id, planned)| {
                let pending = planned.deferred_manual?;
                planned
                    .track
                    .reached_waypoint(pending.boundary_index, now_ms)
                    .then(|| {
                        (
                            actor_id.clone(),
                            pending,
                            planned.track.sample(now_ms).direction,
                        )
                    })
            })
            .collect::<Vec<_>>();
        for (actor_id, pending, direction) in reached_planned {
            self.planned.remove(&actor_id);
            self.next_manual_request_id = self.next_manual_request_id.wrapping_add(1).max(1);
            let request = ManualPathRequest {
                actor_id: actor_id.clone(),
                map_id: self.map_id.clone(),
                request_id: self.next_manual_request_id,
                start: pending.boundary,
                destination: pending.destination,
                mounted: pending.mounted,
            };
            self.manual.insert(
                actor_id,
                ManualMotion {
                    request: request.clone(),
                    deferred_destination: None,
                    start: RemoteMotionPoint {
                        x: pending.boundary.x as f32,
                        y: pending.boundary.y as f32,
                    },
                    direction,
                    speed: pending.speed,
                    mounted: pending.mounted,
                    phase: ManualPhase::AwaitingPath,
                },
            );
            requests.push(request);
        }
        for (actor_id, motion) in &mut self.manual {
            let (Some(destination), ManualPhase::Routed(track)) =
                (motion.deferred_destination, &motion.phase)
            else {
                continue;
            };
            let Some(boundary) = track.first_reached_nonterminal_waypoint(now_ms) else {
                continue;
            };
            self.next_manual_request_id = self.next_manual_request_id.wrapping_add(1).max(1);
            let request = ManualPathRequest {
                actor_id: actor_id.clone(),
                map_id: self.map_id.clone(),
                request_id: self.next_manual_request_id,
                start: MapCoord {
                    x: i32::from(source_coordinate(boundary.x)),
                    y: i32::from(source_coordinate(boundary.y)),
                },
                destination,
                mounted: motion.mounted,
            };
            motion.request = request.clone();
            motion.deferred_destination = None;
            motion.start = boundary;
            motion.direction = track.sample(now_ms).direction;
            motion.phase = ManualPhase::AwaitingPath;
            requests.push(request);
        }
        requests
    }

    pub fn apply_manual_path_reply(&mut self, reply: ManualPathReply, now_ms: u64) -> bool {
        let request = &reply.request;
        let Some(current) = self.manual.get_mut(&request.actor_id) else {
            return false;
        };
        if request.map_id != self.map_id
            || &current.request != request
            || !matches!(current.phase, ManualPhase::AwaitingPath)
        {
            return false;
        }
        let valid = reply.path.as_ref().is_some_and(|path| {
            path.request_end == request.destination
                && !path.waypoints.is_empty()
                && path.waypoints.iter().all(|point| valid_coord(*point))
                && path.waypoints.last() == Some(&path.effective_end)
        });
        if !valid {
            current.deferred_destination = None;
            current.phase = ManualPhase::Unavailable;
            return false;
        }
        let path = reply.path.expect("validated above");
        current.phase = ManualPhase::Routed(ManualPathTrack {
            from: current.start,
            waypoints: path
                .waypoints
                .into_iter()
                .map(|point| RemoteMotionPoint {
                    x: point.x as f32,
                    y: point.y as f32,
                })
                .collect(),
            started_at_ms: now_ms,
            waypoint_index: 0,
            speed: current.speed,
            direction: current.direction,
        });
        true
    }

    pub fn apply_manual_stand(&mut self, stand: &ManualPlayerStand, now_ms: u64) -> bool {
        if stand.map_id != self.map_id || !valid_coord(stand.position) {
            return false;
        }
        let removed = self.manual.remove(&stand.actor_id).is_some();
        if let Some(planned) = self.planned.get_mut(&stand.actor_id) {
            planned.deferred_manual = None;
        }
        // A legacy Stand closes only its manual source route. An assistant
        // ActorMotionPlan is versioned independently and must be stopped by
        // its own typed ActorMotionStopped, not this unversioned packet.
        self.observed.insert(
            stand.actor_id.clone(),
            RemoteMotionTrack::new(
                RemoteMotionPoint {
                    x: stand.position.x as f32,
                    y: stand.position.y as f32,
                },
                now_ms,
            ),
        );
        removed
    }
}

fn valid_coord(point: MapCoord) -> bool {
    (0..=i32::from(u16::MAX)).contains(&point.x) && (0..=i32::from(u16::MAX)).contains(&point.y)
}
