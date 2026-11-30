//! Source `KmNpc::SendSpcRun` destination selection.

use super::NavPoint;

/// Source KmNpc::SendSpcRun sends the requested destination, while the local
/// movement loop follows the first reachable waypoint from KmMapPath.
pub fn source_run_destination(requested: Option<NavPoint>, waypoint: NavPoint) -> NavPoint {
    requested.unwrap_or(waypoint)
}
