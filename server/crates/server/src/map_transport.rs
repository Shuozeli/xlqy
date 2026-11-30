//! Typed path responses, plus a test/harness-only reader of the precompiled
//! `assets/maps/*.fbs` package. The server never serves map resources: clients
//! load them from their local package or static asset origin.

#[cfg(any(test, feature = "test-world-harness"))]
use anyhow::{bail, Context, Result};
#[cfg(any(test, feature = "test-world-harness"))]
use std::{collections::HashMap, path::Path};
use xlqy3_shared::proto::wrapper::xlqy3::proto as p;

#[cfg(any(test, feature = "test-world-harness"))]
pub struct MapCatalogue {
    frames: HashMap<String, Vec<u8>>,
}

#[cfg(any(test, feature = "test-world-harness"))]
impl MapCatalogue {
    pub fn load(assets: &Path) -> Result<Self> {
        let maps_dir = assets.join("maps");
        let mut paths = std::fs::read_dir(&maps_dir)
            .with_context(|| format!("read typed map directory {}", maps_dir.display()))?
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| {
                path.extension()
                    .and_then(|extension| extension.to_str())
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("fbs"))
            })
            .collect::<Vec<_>>();
        paths.sort();

        let mut frames = HashMap::with_capacity(paths.len());
        for path in paths {
            let bytes = std::fs::read(&path)
                .with_context(|| format!("read typed map {}", path.display()))?;
            let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(&bytes)
                .with_context(|| format!("verify typed map {}", path.display()))?;
            if wrapper.msg_type() != p::AnyS2c::S2cMapResource {
                bail!("{} is not an S2cMapResource frame", path.display());
            }
            let map = wrapper
                .msg_as_s2c_map_resource()
                .with_context(|| format!("decode typed map {}", path.display()))?;
            let name = map
                .map()
                .filter(|name| !name.is_empty())
                .with_context(|| format!("typed map {} has no name", path.display()))?
                .to_owned();
            let expected_cells = map.tile_columns().saturating_mul(map.tile_rows()) as usize;
            let actual_cells = map.tile_indices().map_or(0, |indices| indices.len());
            if expected_cells != actual_cells {
                bail!(
                    "typed map '{}' has {actual_cells} cells; expected {expected_cells}",
                    name
                );
            }
            if frames.contains_key(&name) {
                bail!("duplicate typed map name '{name}'");
            }
            frames.insert(name, bytes);
        }
        if frames.is_empty() {
            bail!("no typed map resources found in {}", maps_dir.display());
        }
        Ok(Self { frames })
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn frame(&self, name: &str) -> Option<Vec<u8>> {
        self.frames.get(name).cloned()
    }
}

pub fn path_response_frame(
    request_end: (u16, u16),
    effective_end: (u16, u16),
    target_was_blocked: bool,
    waypoints: &[(u16, u16)],
) -> Vec<u8> {
    let mut builder = flatbuffers::FlatBufferBuilder::new();
    let request_end = p::MapCoord::new(i32::from(request_end.0), i32::from(request_end.1));
    let effective_end = p::MapCoord::new(i32::from(effective_end.0), i32::from(effective_end.1));
    let points: Vec<_> = waypoints
        .iter()
        .map(|point| p::MapCoord::new(i32::from(point.0), i32::from(point.1)))
        .collect();
    let points = builder.create_vector(&points);
    let response = p::S2cPathResponse::create(
        &mut builder,
        &p::S2cPathResponseArgs {
            request_end: Some(&request_end),
            effective_end: Some(&effective_end),
            target_was_blocked,
            waypoints: Some(points),
            ..Default::default()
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

#[cfg(test)]
#[path = "map_transport/test_assets.rs"]
pub(crate) mod test_assets;

#[cfg(test)]
mod tests {
    use super::test_assets::optional_assets;
    use super::*;
    use std::sync::OnceLock;

    fn catalogue() -> Option<&'static MapCatalogue> {
        static CATALOGUE: OnceLock<Option<MapCatalogue>> = OnceLock::new();
        CATALOGUE
            .get_or_init(|| {
                let assets = optional_assets()?;
                Some(MapCatalogue::load(&assets).unwrap_or_else(|error| {
                    panic!("load typed maps from {}: {error:#}", assets.display())
                }))
            })
            .as_ref()
    }

    macro_rules! require_assets {
        () => {
            match optional_assets() {
                Some(path) => path,
                None => return,
            }
        };
    }

    macro_rules! require_catalogue {
        () => {
            match catalogue() {
                Some(cat) => cat,
                None => return,
            }
        };
    }

    fn decoded_map(bytes: &[u8]) -> p::S2cMapResource<'_> {
        flatbuffers::size_prefixed_root::<p::S2cWrapper>(bytes)
            .unwrap()
            .msg_as_s2c_map_resource()
            .unwrap()
    }

    #[test]
    fn every_map_image_dependency_is_materialized_and_decodes_as_png() {
        // Arrange: select the same package as all map contracts. The shared
        // offline audit also checks the client's image/tile URL mapping.
        let assets = require_assets!();

        // Act: enumerate every FBS map and decode every unique dependency;
        // no handpicked map list, missing-file skip, or alternate root.
        let report = xlqy_map_compiler::audit::run(&assets)
            .unwrap_or_else(|error| panic!("audit {}: {error:#}", assets.display()));

        // Assert
        let mut failures = report.errors.clone();
        for map in &report.maps {
            failures.extend(
                map.errors
                    .iter()
                    .map(|error| format!("map {}: {error}", map.name)),
            );
        }
        failures.extend(report.images.iter().filter_map(|(path, image)| {
            image.error.as_ref().map(|error| format!("{path}: {error}"))
        }));
        assert!(
            report.passed(),
            "map package {}: {} maps, {} unique PNG references, {} failures:\n{}",
            assets.display(),
            report.maps.len(),
            report.images.len(),
            failures.len(),
            failures.join("\n")
        );
        assert_eq!(report.maps.len(), require_catalogue!().len());
    }

    #[test]
    fn path_frame_uses_typed_wrapper() {
        let bytes = path_response_frame((10, 20), (30, 40), true, &[(15, 25), (30, 40)]);
        let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(&bytes).unwrap();
        assert_eq!(wrapper.msg_type(), p::AnyS2c::S2cPathResponse);
        let path = wrapper.msg_as_s2c_path_response().unwrap();
        assert_eq!(path.request_end().unwrap().x(), 10);
        assert_eq!(path.waypoints().unwrap().len(), 2);
        assert_eq!(path.request_id(), 0);
        assert!(path.map().is_none());
    }

    #[test]
    fn production_catalogue_contains_every_map_as_typed_frames() {
        let catalogue = require_catalogue!();
        assert_eq!(catalogue.len(), 92);
        let bytes = catalogue.frame("五行山东").expect("fixture map exists");
        assert!(bytes.len() < 1_000_000);
        let map = decoded_map(&bytes);
        assert_eq!(map.tile_indices().unwrap().len(), 100 * 150);
        assert!(!map.tile_names().unwrap().is_empty());
        assert_eq!(map.ground_objects().unwrap().len(), 442);
        assert_eq!(map.scene_objects().unwrap().len(), 635);
        assert!(!map.sprite_names().unwrap().is_empty());
    }

    #[test]
    fn current_spawn_map_keeps_all_resolved_scene_layers() {
        let catalogue = require_catalogue!();
        let bytes = catalogue.frame("杭州城").expect("current spawn map exists");
        let map = decoded_map(&bytes);
        assert_eq!(map.tile_indices().unwrap().len(), 220 * 300);
        assert_eq!(map.ground_objects().unwrap().len(), 4_701);
        assert_eq!(map.scene_objects().unwrap().len(), 4_794);
        let placements = map.npc_placements().unwrap();
        assert_eq!(placements.len(), 452);
        assert_eq!(
            placements
                .iter()
                .filter(|placement| placement.behavior() == p::MapNpcBehavior::Friendly)
                .count(),
            430
        );
        assert_eq!(placements.get(0).name(), Some("铁铺掌柜"));
    }

    #[test]
    fn map_reusing_another_maps_tiles_keeps_the_source_directory() {
        let catalogue = require_catalogue!();
        let bytes = catalogue.frame("桃花岛").expect("桃花岛 map exists");
        let map = decoded_map(&bytes);
        assert_eq!(map.tile_base(), Some("assets/tiles/情缘岛"));
        assert!(map
            .tile_names()
            .expect("桃花岛 has typed tile names")
            .iter()
            .any(|name| name == "0007_f006"));
    }

    #[test]
    fn map_background_tiles_exist_for_every_referenced_name() {
        // Arrange
        let catalogue = require_catalogue!();
        let assets = require_assets!();
        let maps = ["试炼幻境", "七星洞二层", "花雨洞二层"];

        // Act + Assert
        for map_name in maps {
            let bytes = catalogue.frame(map_name).expect("AFK map exists");
            let map = decoded_map(&bytes);
            let tile_base = map.tile_base().expect("AFK map has a tile base");
            let tile_names = map.tile_names().expect("AFK map has typed tile names");

            assert!(map.world_width() > 0 && map.world_height() > 0);
            assert!(!tile_names.is_empty(), "{map_name} has no background tiles");
            for tile_name in tile_names {
                let path = assets
                    .join(
                        tile_base
                            .strip_prefix("assets/")
                            .expect("asset-relative tile base"),
                    )
                    .join(format!("{tile_name}.png"));
                assert!(
                    path.is_file(),
                    "{map_name} references missing tile {}",
                    path.display()
                );
            }
        }
    }

    #[test]
    fn afk_map_scene_images_exist_for_every_referenced_sprite() {
        // Arrange
        let catalogue = require_catalogue!();
        let assets = require_assets!();
        let maps = ["试炼幻境", "七星洞二层", "花雨洞二层"];
        let mut missing = Vec::new();

        // Act + Assert
        for map_name in maps {
            let bytes = catalogue.frame(map_name).expect("AFK map exists");
            let map = decoded_map(&bytes);
            let sprite_names = map.sprite_names().expect("AFK map has typed sprite names");
            assert!(!sprite_names.is_empty(), "{map_name} has no scene sprites");
            for sprite in sprite_names {
                let relative = sprite.trim_start_matches('/');
                let path = if let Some(image) = relative.strip_prefix("png/source/image/") {
                    assets.join("img").join(image)
                } else if let Some(asset) = relative.strip_prefix("assets/") {
                    assets.join(asset)
                } else {
                    assets.join(relative)
                };
                if !path.is_file() {
                    missing.push(format!("{map_name}: {}", path.display()));
                }
            }
        }
        assert!(
            missing.is_empty(),
            "missing AFK scene images:\n{}",
            missing.join("\n")
        );
    }

    #[test]
    fn yandang_scene_images_exist_and_decode_as_png() {
        // Arrange
        let catalogue = require_catalogue!();
        let bytes = catalogue.frame("雁荡山").expect("雁荡山 map exists");
        let map = decoded_map(&bytes);
        let assets = require_assets!();

        // Act
        let mut invalid = Vec::new();
        for sprite in map.sprite_names().expect("雁荡山 has typed sprite names") {
            let relative = sprite.trim_start_matches('/');
            let path = if let Some(tile) = relative.strip_prefix("png/source/tile/") {
                assets.join("tiles").join(tile)
            } else if let Some(image) = relative.strip_prefix("png/source/image/") {
                assets.join("img").join(image)
            } else if let Some(asset) = relative.strip_prefix("assets/") {
                assets.join(asset)
            } else {
                assets.join(relative)
            };
            match std::fs::read(&path)
                .with_context(|| format!("read {}", path.display()))
                .and_then(|bytes| {
                    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                        .with_context(|| format!("decode {}", path.display()))
                }) {
                Ok(_) => {}
                Err(error) => invalid.push(error.to_string()),
            }
        }

        // Assert
        assert!(
            invalid.is_empty(),
            "invalid 雁荡山 scene images:\n{}",
            invalid.join("\n")
        );
    }

    #[test]
    fn xianxia_secret_path_scene_images_exist_and_decode_as_png() {
        // Arrange
        let catalogue = require_catalogue!();
        let bytes = catalogue
            .frame("仙霞岭秘道")
            .expect("仙霞岭秘道 map exists");
        let map = decoded_map(&bytes);
        let assets = require_assets!();

        // Act
        let mut invalid = Vec::new();
        for sprite in map
            .sprite_names()
            .expect("仙霞岭秘道 has typed sprite names")
        {
            let relative = sprite.trim_start_matches('/');
            let path = if let Some(image) = relative.strip_prefix("png/source/image/") {
                assets.join("img").join(image)
            } else if let Some(asset) = relative.strip_prefix("assets/") {
                assets.join(asset)
            } else {
                assets.join(relative)
            };
            match std::fs::read(&path)
                .with_context(|| format!("read {}", path.display()))
                .and_then(|bytes| {
                    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                        .with_context(|| format!("decode {}", path.display()))
                }) {
                Ok(_) => {}
                Err(error) => invalid.push(error.to_string()),
            }
        }

        // Assert
        assert!(
            invalid.is_empty(),
            "invalid 仙霞岭秘道 scene images:\n{}",
            invalid.join("\n")
        );
    }

    #[test]
    fn seven_star_cave_scene_images_exist_and_decode_as_png() {
        // Arrange
        let catalogue = require_catalogue!();
        let bytes = catalogue.frame("七星洞").expect("七星洞 map exists");
        let map = decoded_map(&bytes);
        let assets = require_assets!();

        // Act
        let mut invalid = Vec::new();
        for sprite in map.sprite_names().expect("七星洞 has typed sprite names") {
            let relative = sprite.trim_start_matches('/');
            let path = if let Some(tile) = relative.strip_prefix("png/source/tile/") {
                assets.join("tiles").join(tile)
            } else if let Some(image) = relative.strip_prefix("png/source/image/") {
                assets.join("img").join(image)
            } else if let Some(asset) = relative.strip_prefix("assets/") {
                assets.join(asset)
            } else {
                assets.join(relative)
            };
            match std::fs::read(&path)
                .with_context(|| format!("read {}", path.display()))
                .and_then(|bytes| {
                    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                        .with_context(|| format!("decode {}", path.display()))
                }) {
                Ok(_) => {}
                Err(error) => invalid.push(error.to_string()),
            }
        }

        // Assert
        assert!(
            invalid.is_empty(),
            "invalid 七星洞 scene images:\n{}",
            invalid.join("\n")
        );
    }

    #[test]
    fn flower_rain_cave_scene_images_exist_and_decode_as_png() {
        // Arrange
        let catalogue = require_catalogue!();
        let bytes = catalogue.frame("花雨洞").expect("花雨洞 map exists");
        let map = decoded_map(&bytes);
        let assets = require_assets!();

        // Act
        let mut invalid = Vec::new();
        for sprite in map.sprite_names().expect("花雨洞 has typed sprite names") {
            let relative = sprite.trim_start_matches('/');
            let path = if let Some(tile) = relative.strip_prefix("png/source/tile/") {
                assets.join("tiles").join(tile)
            } else if let Some(image) = relative.strip_prefix("png/source/image/") {
                assets.join("img").join(image)
            } else if let Some(asset) = relative.strip_prefix("assets/") {
                assets.join(asset)
            } else {
                assets.join(relative)
            };
            match std::fs::read(&path)
                .with_context(|| format!("read {}", path.display()))
                .and_then(|bytes| {
                    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                        .with_context(|| format!("decode {}", path.display()))
                }) {
                Ok(_) => {}
                Err(error) => invalid.push(error.to_string()),
            }
        }

        // Assert
        assert!(
            invalid.is_empty(),
            "invalid 花雨洞 scene images:\n{}",
            invalid.join("\n")
        );
    }

    #[test]
    fn strange_stone_cave_scene_images_exist_and_decode_as_png() {
        // Arrange
        let catalogue = require_catalogue!();
        let bytes = catalogue.frame("奇石洞").expect("奇石洞 map exists");
        let map = decoded_map(&bytes);
        let assets = require_assets!();

        // Act
        let mut invalid = Vec::new();
        for sprite in map.sprite_names().expect("奇石洞 has typed sprite names") {
            let relative = sprite.trim_start_matches('/');
            let path = if let Some(tile) = relative.strip_prefix("png/source/tile/") {
                assets.join("tiles").join(tile)
            } else if let Some(image) = relative.strip_prefix("png/source/image/") {
                assets.join("img").join(image)
            } else if let Some(asset) = relative.strip_prefix("assets/") {
                assets.join(asset)
            } else {
                assets.join(relative)
            };
            match std::fs::read(&path)
                .with_context(|| format!("read {}", path.display()))
                .and_then(|bytes| {
                    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                        .with_context(|| format!("decode {}", path.display()))
                }) {
                Ok(_) => {}
                Err(error) => invalid.push(error.to_string()),
            }
        }

        // Assert
        assert!(
            invalid.is_empty(),
            "invalid 奇石洞 scene images:\n{}",
            invalid.join("\n")
        );
    }

    #[test]
    fn taihu_scene_images_exist_and_decode_as_png() {
        // Arrange
        let catalogue = require_catalogue!();
        let bytes = catalogue.frame("太湖").expect("太湖 map exists");
        let map = decoded_map(&bytes);
        let assets = require_assets!();

        // Act
        let mut invalid = Vec::new();
        for sprite in map.sprite_names().expect("太湖 has typed sprite names") {
            let relative = sprite.trim_start_matches('/');
            let path = if let Some(tile) = relative.strip_prefix("png/source/tile/") {
                assets.join("tiles").join(tile)
            } else if let Some(image) = relative.strip_prefix("png/source/image/") {
                assets.join("img").join(image)
            } else if let Some(asset) = relative.strip_prefix("assets/") {
                assets.join(asset)
            } else {
                assets.join(relative)
            };
            match std::fs::read(&path)
                .with_context(|| format!("read {}", path.display()))
                .and_then(|bytes| {
                    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                        .with_context(|| format!("decode {}", path.display()))
                }) {
                Ok(_) => {}
                Err(error) => invalid.push(error.to_string()),
            }
        }

        // Assert
        assert!(
            invalid.is_empty(),
            "invalid 太湖 scene images:\n{}",
            invalid.join("\n")
        );
    }

    #[test]
    fn taihu_lakebed_scene_images_exist_and_decode_as_png() {
        // Arrange
        let catalogue = require_catalogue!();
        let bytes = catalogue.frame("太湖湖底").expect("太湖湖底 map exists");
        let map = decoded_map(&bytes);
        let assets = require_assets!();

        // Act
        let mut invalid = Vec::new();
        for sprite in map.sprite_names().expect("太湖湖底 has typed sprite names") {
            let relative = sprite.trim_start_matches('/');
            let path = if let Some(tile) = relative.strip_prefix("png/source/tile/") {
                assets.join("tiles").join(tile)
            } else if let Some(image) = relative.strip_prefix("png/source/image/") {
                assets.join("img").join(image)
            } else if let Some(asset) = relative.strip_prefix("assets/") {
                assets.join(asset)
            } else {
                assets.join(relative)
            };
            match std::fs::read(&path)
                .with_context(|| format!("read {}", path.display()))
                .and_then(|bytes| {
                    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                        .with_context(|| format!("decode {}", path.display()))
                }) {
                Ok(_) => {}
                Err(error) => invalid.push(error.to_string()),
            }
        }

        // Assert
        assert!(
            invalid.is_empty(),
            "invalid 太湖湖底 scene images:\n{}",
            invalid.join("\n")
        );
    }

    #[test]
    fn wuyi_mountain_scene_images_exist_and_decode_as_png() {
        // Arrange
        let catalogue = require_catalogue!();
        let bytes = catalogue.frame("武夷山").expect("武夷山 map exists");
        let map = decoded_map(&bytes);
        let assets = require_assets!();

        // Act
        let mut invalid = Vec::new();
        for sprite in map.sprite_names().expect("武夷山 has typed sprite names") {
            let relative = sprite.trim_start_matches('/');
            let path = if let Some(tile) = relative.strip_prefix("png/source/tile/") {
                assets.join("tiles").join(tile)
            } else if let Some(image) = relative.strip_prefix("png/source/image/") {
                assets.join("img").join(image)
            } else if let Some(asset) = relative.strip_prefix("assets/") {
                assets.join(asset)
            } else {
                assets.join(relative)
            };
            match std::fs::read(&path)
                .with_context(|| format!("read {}", path.display()))
                .and_then(|bytes| {
                    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                        .with_context(|| format!("decode {}", path.display()))
                }) {
                Ok(_) => {}
                Err(error) => invalid.push(error.to_string()),
            }
        }

        // Assert
        assert!(
            invalid.is_empty(),
            "invalid 武夷山 scene images:\n{}",
            invalid.join("\n")
        );
    }

    #[test]
    fn wuyi_mountain_secret_passage_scene_images_exist_and_decode_as_png() {
        // Arrange
        let catalogue = require_catalogue!();
        let bytes = catalogue
            .frame("武夷山秘道")
            .expect("武夷山秘道 map exists");
        let map = decoded_map(&bytes);
        let assets = require_assets!();

        // Act
        let mut invalid = Vec::new();
        for sprite in map
            .sprite_names()
            .expect("武夷山秘道 has typed sprite names")
        {
            let relative = sprite.trim_start_matches('/');
            let path = if let Some(tile) = relative.strip_prefix("png/source/tile/") {
                assets.join("tiles").join(tile)
            } else if let Some(image) = relative.strip_prefix("png/source/image/") {
                assets.join("img").join(image)
            } else if let Some(asset) = relative.strip_prefix("assets/") {
                assets.join(asset)
            } else {
                assets.join(relative)
            };
            match std::fs::read(&path)
                .with_context(|| format!("read {}", path.display()))
                .and_then(|bytes| {
                    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                        .with_context(|| format!("decode {}", path.display()))
                }) {
                Ok(_) => {}
                Err(error) => invalid.push(error.to_string()),
            }
        }

        // Assert
        assert!(
            invalid.is_empty(),
            "invalid 武夷山秘道 scene images:\n{}",
            invalid.join("\n")
        );
    }

    #[test]
    fn jiangling_prefecture_scene_images_exist_and_decode_as_png() {
        // Arrange
        let catalogue = require_catalogue!();
        let bytes = catalogue.frame("江陵府").expect("江陵府 map exists");
        let map = decoded_map(&bytes);
        let assets = require_assets!();

        // Act
        let mut invalid = Vec::new();
        for sprite in map.sprite_names().expect("江陵府 has typed sprite names") {
            let relative = sprite.trim_start_matches('/');
            let path = if let Some(tile) = relative.strip_prefix("png/source/tile/") {
                assets.join("tiles").join(tile)
            } else if let Some(image) = relative.strip_prefix("png/source/image/") {
                assets.join("img").join(image)
            } else if let Some(asset) = relative.strip_prefix("assets/") {
                assets.join(asset)
            } else {
                assets.join(relative)
            };
            match std::fs::read(&path)
                .with_context(|| format!("read {}", path.display()))
                .and_then(|bytes| {
                    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                        .with_context(|| format!("decode {}", path.display()))
                }) {
                Ok(_) => {}
                Err(error) => invalid.push(error.to_string()),
            }
        }

        // Assert
        assert!(
            invalid.is_empty(),
            "invalid 江陵府 scene images:\n{}",
            invalid.join("\n")
        );
    }

    #[test]
    fn wulingyuan_scene_images_exist_and_decode_as_png() {
        // Arrange
        let catalogue = require_catalogue!();
        let bytes = catalogue.frame("武陵源").expect("武陵源 map exists");
        let map = decoded_map(&bytes);
        let assets = require_assets!();

        // Act
        let mut invalid = Vec::new();
        for sprite in map.sprite_names().expect("武陵源 has typed sprite names") {
            let relative = sprite.trim_start_matches('/');
            let path = if let Some(tile) = relative.strip_prefix("png/source/tile/") {
                assets.join("tiles").join(tile)
            } else if let Some(image) = relative.strip_prefix("png/source/image/") {
                assets.join("img").join(image)
            } else if let Some(asset) = relative.strip_prefix("assets/") {
                assets.join(asset)
            } else {
                assets.join(relative)
            };
            match std::fs::read(&path)
                .with_context(|| format!("read {}", path.display()))
                .and_then(|bytes| {
                    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                        .with_context(|| format!("decode {}", path.display()))
                }) {
                Ok(_) => {}
                Err(error) => invalid.push(error.to_string()),
            }
        }

        // Assert
        assert!(
            invalid.is_empty(),
            "invalid 武陵源 scene images:\n{}",
            invalid.join("\n")
        );
    }

    #[test]
    fn tongbai_mountain_scene_images_exist_and_decode_as_png() {
        // Arrange
        let catalogue = require_catalogue!();
        let bytes = catalogue.frame("桐柏山").expect("桐柏山 map exists");
        let map = decoded_map(&bytes);
        let assets = require_assets!();

        // Act
        let mut invalid = Vec::new();
        for sprite in map.sprite_names().expect("桐柏山 has typed sprite names") {
            let relative = sprite.trim_start_matches('/');
            let path = if let Some(tile) = relative.strip_prefix("png/source/tile/") {
                assets.join("tiles").join(tile)
            } else if let Some(image) = relative.strip_prefix("png/source/image/") {
                assets.join("img").join(image)
            } else if let Some(asset) = relative.strip_prefix("assets/") {
                assets.join(asset)
            } else {
                assets.join(relative)
            };
            match std::fs::read(&path)
                .with_context(|| format!("read {}", path.display()))
                .and_then(|bytes| {
                    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                        .with_context(|| format!("decode {}", path.display()))
                }) {
                Ok(_) => {}
                Err(error) => invalid.push(error.to_string()),
            }
        }

        // Assert
        assert!(
            invalid.is_empty(),
            "invalid 桐柏山 scene images:\n{}",
            invalid.join("\n")
        );
    }

    #[test]
    fn wushan_scene_images_exist_and_decode_as_png() {
        // Arrange
        let catalogue = require_catalogue!();
        let bytes = catalogue.frame("巫山").expect("巫山 map exists");
        let map = decoded_map(&bytes);
        let assets = require_assets!();

        // Act
        let mut invalid = Vec::new();
        for sprite in map.sprite_names().expect("巫山 has typed sprite names") {
            let relative = sprite.trim_start_matches('/');
            let path = if let Some(tile) = relative.strip_prefix("png/source/tile/") {
                assets.join("tiles").join(tile)
            } else if let Some(image) = relative.strip_prefix("png/source/image/") {
                assets.join("img").join(image)
            } else if let Some(asset) = relative.strip_prefix("assets/") {
                assets.join(asset)
            } else {
                assets.join(relative)
            };
            match std::fs::read(&path)
                .with_context(|| format!("read {}", path.display()))
                .and_then(|bytes| {
                    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                        .with_context(|| format!("decode {}", path.display()))
                }) {
                Ok(_) => {}
                Err(error) => invalid.push(error.to_string()),
            }
        }

        // Assert
        assert!(
            invalid.is_empty(),
            "invalid 巫山 scene images:\n{}",
            invalid.join("\n")
        );
    }

    #[test]
    fn dongting_lake_scene_images_exist_and_decode_as_png() {
        // Arrange
        let catalogue = require_catalogue!();
        let bytes = catalogue.frame("洞庭湖").expect("洞庭湖 map exists");
        let map = decoded_map(&bytes);
        let assets = require_assets!();

        // Act
        let mut invalid = Vec::new();
        for sprite in map.sprite_names().expect("洞庭湖 has typed sprite names") {
            let relative = sprite.trim_start_matches('/');
            let path = if let Some(tile) = relative.strip_prefix("png/source/tile/") {
                assets.join("tiles").join(tile)
            } else if let Some(image) = relative.strip_prefix("png/source/image/") {
                assets.join("img").join(image)
            } else if let Some(asset) = relative.strip_prefix("assets/") {
                assets.join(asset)
            } else {
                assets.join(relative)
            };
            match std::fs::read(&path)
                .with_context(|| format!("read {}", path.display()))
                .and_then(|bytes| {
                    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                        .with_context(|| format!("decode {}", path.display()))
                }) {
                Ok(_) => {}
                Err(error) => invalid.push(error.to_string()),
            }
        }

        // Assert
        assert!(
            invalid.is_empty(),
            "invalid 洞庭湖 scene images:\n{}",
            invalid.join("\n")
        );
    }

    #[test]
    fn wudang_mountain_scene_images_exist_and_decode_as_png() {
        // Arrange
        let catalogue = require_catalogue!();
        let bytes = catalogue.frame("武当山").expect("武当山 map exists");
        let map = decoded_map(&bytes);
        let assets = require_assets!();

        // Act
        let mut invalid = Vec::new();
        for sprite in map.sprite_names().expect("武当山 has typed sprite names") {
            let relative = sprite.trim_start_matches('/');
            let path = if let Some(tile) = relative.strip_prefix("png/source/tile/") {
                assets.join("tiles").join(tile)
            } else if let Some(image) = relative.strip_prefix("png/source/image/") {
                assets.join("img").join(image)
            } else if let Some(asset) = relative.strip_prefix("assets/") {
                assets.join(asset)
            } else {
                assets.join(relative)
            };
            match std::fs::read(&path)
                .with_context(|| format!("read {}", path.display()))
                .and_then(|bytes| {
                    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                        .with_context(|| format!("decode {}", path.display()))
                }) {
                Ok(_) => {}
                Err(error) => invalid.push(error.to_string()),
            }
        }

        // Assert
        assert!(
            invalid.is_empty(),
            "invalid 武当山 scene images:\n{}",
            invalid.join("\n")
        );
    }

    #[test]
    fn hengshan_scene_images_exist_and_decode_as_png() {
        // Arrange
        let catalogue = require_catalogue!();
        let bytes = catalogue.frame("衡山").expect("衡山 map exists");
        let map = decoded_map(&bytes);
        let assets = require_assets!();

        // Act
        let mut invalid = Vec::new();
        for sprite in map.sprite_names().expect("衡山 has typed sprite names") {
            let relative = sprite.trim_start_matches('/');
            let path = if let Some(tile) = relative.strip_prefix("png/source/tile/") {
                assets.join("tiles").join(tile)
            } else if let Some(image) = relative.strip_prefix("png/source/image/") {
                assets.join("img").join(image)
            } else if let Some(asset) = relative.strip_prefix("assets/") {
                assets.join(asset)
            } else {
                assets.join(relative)
            };
            match std::fs::read(&path)
                .with_context(|| format!("read {}", path.display()))
                .and_then(|bytes| {
                    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                        .with_context(|| format!("decode {}", path.display()))
                }) {
                Ok(_) => {}
                Err(error) => invalid.push(error.to_string()),
            }
        }

        // Assert
        assert!(
            invalid.is_empty(),
            "invalid 衡山 scene images:\n{}",
            invalid.join("\n")
        );
    }

    #[test]
    fn tongbai_secret_passage_scene_images_exist_and_decode_as_png() {
        // Arrange
        let catalogue = require_catalogue!();
        let bytes = catalogue
            .frame("桐柏山秘道")
            .expect("桐柏山秘道 map exists");
        let map = decoded_map(&bytes);
        let assets = require_assets!();

        // Act
        let mut invalid = Vec::new();
        for sprite in map
            .sprite_names()
            .expect("桐柏山秘道 has typed sprite names")
        {
            let relative = sprite.trim_start_matches('/');
            let path = if let Some(tile) = relative.strip_prefix("png/source/tile/") {
                assets.join("tiles").join(tile)
            } else if let Some(image) = relative.strip_prefix("png/source/image/") {
                assets.join("img").join(image)
            } else if let Some(asset) = relative.strip_prefix("assets/") {
                assets.join(asset)
            } else {
                assets.join(relative)
            };
            match std::fs::read(&path)
                .with_context(|| format!("read {}", path.display()))
                .and_then(|bytes| {
                    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                        .with_context(|| format!("decode {}", path.display()))
                }) {
                Ok(_) => {}
                Err(error) => invalid.push(error.to_string()),
            }
        }

        // Assert
        assert!(
            invalid.is_empty(),
            "invalid 桐柏山秘道 scene images:\n{}",
            invalid.join("\n")
        );
    }

    #[test]
    fn wushan_secret_passage_scene_images_exist_and_decode_as_png() {
        // Arrange
        let catalogue = require_catalogue!();
        let bytes = catalogue.frame("巫山秘道").expect("巫山秘道 map exists");
        let map = decoded_map(&bytes);
        let assets = require_assets!();

        // Act
        let mut invalid = Vec::new();
        for sprite in map.sprite_names().expect("巫山秘道 has typed sprite names") {
            let relative = sprite.trim_start_matches('/');
            let path = if let Some(tile) = relative.strip_prefix("png/source/tile/") {
                assets.join("tiles").join(tile)
            } else if let Some(image) = relative.strip_prefix("png/source/image/") {
                assets.join("img").join(image)
            } else if let Some(asset) = relative.strip_prefix("assets/") {
                assets.join(asset)
            } else {
                assets.join(relative)
            };
            match std::fs::read(&path)
                .with_context(|| format!("read {}", path.display()))
                .and_then(|bytes| {
                    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                        .with_context(|| format!("decode {}", path.display()))
                }) {
                Ok(_) => {}
                Err(error) => invalid.push(error.to_string()),
            }
        }

        // Assert
        assert!(
            invalid.is_empty(),
            "invalid 巫山秘道 scene images:\n{}",
            invalid.join("\n")
        );
    }

    #[test]
    fn dongting_lake_bottom_scene_images_exist_and_decode_as_png() {
        // Arrange
        let catalogue = require_catalogue!();
        let bytes = catalogue.frame("洞庭湖底").expect("洞庭湖底 map exists");
        let map = decoded_map(&bytes);
        let assets = require_assets!();

        // Act
        let mut invalid = Vec::new();
        for sprite in map.sprite_names().expect("洞庭湖底 has typed sprite names") {
            let relative = sprite.trim_start_matches('/');
            let path = if let Some(tile) = relative.strip_prefix("png/source/tile/") {
                assets.join("tiles").join(tile)
            } else if let Some(image) = relative.strip_prefix("png/source/image/") {
                assets.join("img").join(image)
            } else if let Some(asset) = relative.strip_prefix("assets/") {
                assets.join(asset)
            } else {
                assets.join(relative)
            };
            match std::fs::read(&path)
                .with_context(|| format!("read {}", path.display()))
                .and_then(|bytes| {
                    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                        .with_context(|| format!("decode {}", path.display()))
                }) {
                Ok(_) => {}
                Err(error) => invalid.push(error.to_string()),
            }
        }

        // Assert
        assert!(
            invalid.is_empty(),
            "invalid 洞庭湖底 scene images:\n{}",
            invalid.join("\n")
        );
    }

    #[test]
    fn dongting_lake_bottom_reuses_dongting_lake_tiles_and_every_tile_decodes() {
        // Arrange
        let catalogue = require_catalogue!();
        let bytes = catalogue.frame("洞庭湖底").expect("洞庭湖底 map exists");
        let map = decoded_map(&bytes);
        let assets = require_assets!();

        // Act
        let tile_base = map.tile_base().expect("洞庭湖底 has a tile base");
        let mut invalid = Vec::new();
        for tile_name in map.tile_names().expect("洞庭湖底 has typed tile names") {
            let path = assets
                .join(
                    tile_base
                        .strip_prefix("assets/")
                        .expect("asset-relative tile base"),
                )
                .join(format!("{tile_name}.png"));
            match std::fs::read(&path)
                .with_context(|| format!("read {}", path.display()))
                .and_then(|bytes| {
                    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                        .with_context(|| format!("decode {}", path.display()))
                }) {
                Ok(_) => {}
                Err(error) => invalid.push(error.to_string()),
            }
        }

        // Assert
        assert_eq!(tile_base, "assets/tiles/洞庭湖");
        assert!(
            invalid.is_empty(),
            "invalid 洞庭湖底 background tiles:\n{}",
            invalid.join("\n")
        );
    }

    #[test]
    fn wudang_cave_background_and_scene_images_exist_and_decode_as_png() {
        // Arrange
        let catalogue = require_catalogue!();
        let bytes = catalogue.frame("武当山洞").expect("武当山洞 map exists");
        let map = decoded_map(&bytes);
        let assets = require_assets!();

        // Act
        let tile_base = map.tile_base().expect("武当山洞 has a tile base");
        let mut invalid = Vec::new();
        for tile_name in map.tile_names().expect("武当山洞 has typed tile names") {
            let path = assets
                .join(
                    tile_base
                        .strip_prefix("assets/")
                        .expect("asset-relative tile base"),
                )
                .join(format!("{tile_name}.png"));
            match std::fs::read(&path)
                .with_context(|| format!("read {}", path.display()))
                .and_then(|bytes| {
                    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                        .with_context(|| format!("decode {}", path.display()))
                }) {
                Ok(_) => {}
                Err(error) => invalid.push(error.to_string()),
            }
        }
        for sprite in map.sprite_names().expect("武当山洞 has typed sprite names") {
            let relative = sprite.trim_start_matches('/');
            let path = if let Some(image) = relative.strip_prefix("png/source/image/") {
                assets.join("img").join(image)
            } else if let Some(asset) = relative.strip_prefix("assets/") {
                assets.join(asset)
            } else {
                assets.join(relative)
            };
            match std::fs::read(&path)
                .with_context(|| format!("read {}", path.display()))
                .and_then(|bytes| {
                    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                        .with_context(|| format!("decode {}", path.display()))
                }) {
                Ok(_) => {}
                Err(error) => invalid.push(error.to_string()),
            }
        }

        // Assert
        assert_eq!(tile_base, "assets/tiles/武当山洞");
        assert!(
            invalid.is_empty(),
            "invalid 武当山洞 map images:\n{}",
            invalid.join("\n")
        );
    }

    #[test]
    fn hengshan_cave_background_and_scene_images_exist_and_decode_as_png() {
        // Arrange
        let catalogue = require_catalogue!();
        let bytes = catalogue.frame("衡山山洞").expect("衡山山洞 map exists");
        let map = decoded_map(&bytes);
        let assets = require_assets!();

        // Act
        let tile_base = map.tile_base().expect("衡山山洞 has a tile base");
        let mut invalid = Vec::new();
        for tile_name in map.tile_names().expect("衡山山洞 has typed tile names") {
            let path = assets
                .join(
                    tile_base
                        .strip_prefix("assets/")
                        .expect("asset-relative tile base"),
                )
                .join(format!("{tile_name}.png"));
            match std::fs::read(&path)
                .with_context(|| format!("read {}", path.display()))
                .and_then(|bytes| {
                    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                        .with_context(|| format!("decode {}", path.display()))
                }) {
                Ok(_) => {}
                Err(error) => invalid.push(error.to_string()),
            }
        }
        for sprite in map.sprite_names().expect("衡山山洞 has typed sprite names") {
            let relative = sprite.trim_start_matches('/');
            let path = if let Some(image) = relative.strip_prefix("png/source/image/") {
                assets.join("img").join(image)
            } else if let Some(asset) = relative.strip_prefix("assets/") {
                assets.join(asset)
            } else {
                assets.join(relative)
            };
            match std::fs::read(&path)
                .with_context(|| format!("read {}", path.display()))
                .and_then(|bytes| {
                    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                        .with_context(|| format!("decode {}", path.display()))
                }) {
                Ok(_) => {}
                Err(error) => invalid.push(error.to_string()),
            }
        }

        // Assert
        assert_eq!(tile_base, "assets/tiles/衡山山洞");
        assert!(
            invalid.is_empty(),
            "invalid 衡山山洞 map images:\n{}",
            invalid.join("\n")
        );
    }

    #[test]
    fn trial_realm_reuses_the_authoritative_wudang_cave_tiles() {
        // Arrange
        let catalogue = require_catalogue!();
        let bytes = catalogue.frame("试炼幻境").expect("试炼幻境 map exists");

        // Assert
        let map = decoded_map(&bytes);
        assert_eq!(map.tile_base(), Some("assets/tiles/武当山洞"));
    }
}
