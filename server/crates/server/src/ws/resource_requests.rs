//! Authenticated path resources over the game transport.
//!
//! Paths are served only after character admission and only for the
//! character's current map. A worker plans them, and the answer comes when it
//! is ready: the session goes on meanwhile. Map resources come from the
//! client's own package and are always refused here.

use std::time::{Duration, Instant};

use xlqy3_shared::{
    models::{C2sMsg, PlayerState},
    proto::wrapper::xlqy3::proto as p,
};

use crate::world::route_planning::{RouteAnswer, RouteQuestion};
use crate::world::SharedWorld;

const MAX_FRAME_BODY: usize = 4 * 1024 * 1024;
const WINDOW: Duration = Duration::from_secs(1);
const PATH_REQUESTS_PER_WINDOW: u8 = 20;

#[derive(Clone, Copy)]
enum ResourceKind {
    Path,
}

pub(super) struct ResourceRequestLimiter {
    window_start: Instant,
    path_requests: u8,
}

impl ResourceRequestLimiter {
    pub(super) fn new() -> Self {
        Self {
            window_start: Instant::now(),
            path_requests: 0,
        }
    }

    fn allow(&mut self, kind: ResourceKind) -> bool {
        self.allow_at(kind, Instant::now())
    }

    fn allow_at(&mut self, kind: ResourceKind, now: Instant) -> bool {
        if now.duration_since(self.window_start) >= WINDOW {
            self.window_start = now;
            self.path_requests = 0;
        }
        let (used, limit) = match kind {
            ResourceKind::Path => (&mut self.path_requests, PATH_REQUESTS_PER_WINDOW),
        };
        if *used >= limit {
            return false;
        }
        *used += 1;
        true
    }
}

/// The answer, or `None` when it comes later or there is none.
pub(super) fn respond(
    msg: &C2sMsg,
    player: &PlayerState,
    world: &SharedWorld,
    limiter: &mut ResourceRequestLimiter,
) -> Option<Vec<u8>> {
    match msg {
        // Maps are client-local package resources; the server never serves them.
        C2sMsg::MapRequest { request_id, map } => Some(error_frame(
            *request_id,
            map,
            p::ResourceErrorKind::MapUnavailable,
        )),
        C2sMsg::PathRequest {
            request_id,
            map,
            start_x,
            start_y,
            end_x,
            end_y,
            mounted,
            strict_source,
        } => {
            if !limiter.allow(ResourceKind::Path) {
                return Some(error_frame(
                    *request_id,
                    map,
                    p::ResourceErrorKind::RateLimited,
                ));
            }
            if *map != player.map {
                return Some(error_frame(
                    *request_id,
                    map,
                    p::ResourceErrorKind::Unauthorized,
                ));
            }
            // Source KmNpc::FindPath failure means DoStand: never substitute
            // a straight segment that can end between source path cells.
            let _ = strict_source;
            let question = RouteQuestion {
                map: map.clone(),
                from: (*start_x, *start_y),
                to: (*end_x, *end_y),
                over_low: *mounted,
            };
            let (id, asked, request_end) = (*request_id, map.clone(), (*end_x, *end_y));
            let frame = move |answer: RouteAnswer| route_frame(id, &asked, request_end, answer);
            world
                .open()
                .plan_route_for_client(&player.name, id, question, frame);
            None
        }
        C2sMsg::Feedback { text, details } => {
            crate::feedback::receive(&mut world.open(), player, text, details)
        }
        _ => None,
    }
}

fn route_frame(
    request_id: u64,
    map: &str,
    request_end: (u16, u16),
    answer: RouteAnswer,
) -> Vec<u8> {
    match answer {
        Ok(Some(path)) => {
            let frame = correlated_path_frame(
                request_id,
                map,
                request_end,
                path.effective_end,
                path.target_was_blocked,
                &path.waypoints,
            );
            bounded_frame(frame, request_id, map)
        }
        Ok(None) => error_frame(request_id, map, p::ResourceErrorKind::NoPath),
        // Nobody knows whether there is a way: ask again later.
        Err(_) => error_frame(request_id, map, p::ResourceErrorKind::RateLimited),
    }
}

fn bounded_frame(frame: Vec<u8>, request_id: u64, map: &str) -> Vec<u8> {
    let body_len = frame.len().saturating_sub(4);
    if frame.len() < 4
        || body_len > MAX_FRAME_BODY
        || usize::try_from(u32::from_le_bytes(frame[..4].try_into().unwrap())).ok()
            != Some(body_len)
    {
        return error_frame(request_id, map, p::ResourceErrorKind::ResponseTooLarge);
    }
    frame
}

fn correlated_path_frame(
    request_id: u64,
    map: &str,
    request_end: (u16, u16),
    effective_end: (u16, u16),
    target_was_blocked: bool,
    waypoints: &[(u16, u16)],
) -> Vec<u8> {
    let mut builder = flatbuffers::FlatBufferBuilder::new();
    let map = builder.create_string(map);
    let request_end = p::MapCoord::new(i32::from(request_end.0), i32::from(request_end.1));
    let effective_end = p::MapCoord::new(i32::from(effective_end.0), i32::from(effective_end.1));
    let points = waypoints
        .iter()
        .map(|&(x, y)| p::MapCoord::new(i32::from(x), i32::from(y)))
        .collect::<Vec<_>>();
    let points = builder.create_vector(&points);
    let response = p::S2cPathResponse::create(
        &mut builder,
        &p::S2cPathResponseArgs {
            request_end: Some(&request_end),
            effective_end: Some(&effective_end),
            target_was_blocked,
            waypoints: Some(points),
            request_id,
            map: Some(map),
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cPathResponse,
            msg: Some(response.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);
    builder.finished_data().to_vec()
}

fn error_frame(request_id: u64, map: &str, kind: p::ResourceErrorKind) -> Vec<u8> {
    let mut builder = flatbuffers::FlatBufferBuilder::new();
    let map = builder.create_string(map);
    let response = p::S2cResourceError::create(
        &mut builder,
        &p::S2cResourceErrorArgs {
            request_id,
            map: Some(map),
            kind,
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cResourceError,
            msg: Some(response.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);
    builder.finished_data().to_vec()
}

#[cfg(test)]
#[path = "resource_requests/tests.rs"]
mod tests;
