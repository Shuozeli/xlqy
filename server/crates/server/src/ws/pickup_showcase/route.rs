use super::super::{debug_control_response, AppState};
use axum::{
    extract::{Query, State},
    response::IntoResponse,
};

#[derive(serde::Deserialize)]
pub(in crate::ws) struct QueryParams {
    player: String,
    batch: u32,
    #[serde(default)]
    corner: bool,
    #[serde(default)]
    unreachable: bool,
    #[serde(default)]
    late: bool,
    #[serde(default)]
    equipment: bool,
    peer: Option<String>,
}

pub(in crate::ws) async fn arrange(
    State(state): State<AppState>,
    Query(query): Query<QueryParams>,
) -> impl IntoResponse {
    let mut world = state.world.lease().await;
    let result = match (
        query.unreachable,
        query.corner,
        query.peer.as_deref(),
        query.late,
    ) {
        _ if query.equipment => {
            if query.unreachable || query.corner || query.late || query.peer.is_some() {
                Err(anyhow::anyhow!(
                    "equipment excludes unreachable, corner, late and peer"
                ))
            } else {
                world.arrange_debug_equipment_pickup(&query.player, query.batch)
            }
        }
        (true, false, Some(peer), false) => {
            world.arrange_debug_unreachable_pickup(&query.player, peer, query.batch)
        }
        (false, corner, None, true) => {
            world.arrange_debug_pickup_late(&query.player, query.batch, corner)
        }
        (false, corner, None, false) => {
            world.arrange_debug_pickup_layout(&query.player, query.batch, corner)
        }
        _ => Err(anyhow::anyhow!(
            "late excludes unreachable and peer; unreachable requires peer"
        )),
    };
    debug_control_response(result)
}
