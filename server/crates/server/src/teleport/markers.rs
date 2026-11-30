//! Map-exit markers (`SnapPortal` / `S2cEnterMap.portals`) from the source
//! transition traps: the centre of each plain-transition quad on a map and
//! the map it leads to. Presentation only; `trap_at`/`authorize` still decide
//! every transition.

use xlqy3_shared::models::MapPortalView;

use super::SourcePortalCatalogue;

impl SourcePortalCatalogue {
    /// The plain transition traps of `map_name` in source order.
    pub fn portal_markers(&self, map_name: &str) -> Vec<MapPortalView> {
        let Some(region_ids) = self.regions_by_map.get(map_name) else {
            return Vec::new();
        };
        region_ids
            .iter()
            .filter_map(|id| self.portals.get(id))
            .filter(|portal| portal.action_kind == "transition" && portal.quad.len() == 4)
            .filter_map(|portal| {
                let destination = portal.destination.as_ref()?;
                let (sum_x, sum_y) = portal.quad.iter().fold((0i64, 0i64), |sum, point| {
                    (sum.0 + i64::from(point.0), sum.1 + i64::from(point.1))
                });
                Some(MapPortalView {
                    x: (sum_x / 4) as i32,
                    y: (sum_y / 4) as i32,
                    to: destination.map.clone(),
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn a_transition_trap_becomes_a_marker_at_its_quad_centre() {
        // Arrange
        let catalogue = SourcePortalCatalogue::test_region(
            "portal/region/marker-test",
            "测试地图",
            [[100, 100], [50, 150], [100, 200], [150, 150]],
            "远程地图",
            1_000,
            1_000,
            3,
            0,
        );

        // Act
        let markers = catalogue.portal_markers("测试地图");

        // Assert
        assert_eq!(
            markers,
            [MapPortalView {
                x: 100,
                y: 150,
                to: "远程地图".into(),
            }]
        );
        assert!(catalogue.portal_markers("远程地图").is_empty());
    }

    #[test]
    fn production_hangzhou_lists_its_transition_exits() {
        // Arrange
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let catalogue = SourcePortalCatalogue::load(&data).unwrap();

        // Act
        let markers = catalogue.portal_markers("杭州城");

        // Assert
        assert!(markers.iter().any(|marker| marker.to == "天目山"));
        assert!(markers.iter().all(|marker| marker.to != "杭州城"));
        assert!(catalogue.portal_markers("不存在的地图").is_empty());
    }
}
