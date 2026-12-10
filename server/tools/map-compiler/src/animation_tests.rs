use super::*;

const FIRE: &str = "/png/source/magic/儒家/火系/炼火连绵_f000.png";
const FLOOR: &str = "/png/source/image/华中/桐柏山秘道/地面/001_f000.png";

/// One typed map with one ground object (FLOOR) and one scene object (FIRE).
fn typed_map() -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let name = b.create_string("试炼幻境");
    let fire = b.create_string(FIRE);
    let floor = b.create_string(FLOOR);
    let sprites = b.create_vector(&[fire, floor]);
    let ground = p::MapSceneObject::create(
        &mut b,
        &p::MapSceneObjectArgs {
            sprite_index: 1,
            x: 10,
            y: 20,
            ..Default::default()
        },
    );
    let scene = p::MapSceneObject::create(
        &mut b,
        &p::MapSceneObjectArgs {
            sprite_index: 0,
            x: 30,
            y: 40,
            ..Default::default()
        },
    );
    let ground = b.create_vector(&[ground]);
    let scene = b.create_vector(&[scene]);
    let map = p::S2cMapResource::create(
        &mut b,
        &p::S2cMapResourceArgs {
            map: Some(name),
            sprite_names: Some(sprites),
            ground_objects: Some(ground),
            scene_objects: Some(scene),
            ..Default::default()
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cMapResource,
            msg: Some(map.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

fn source(rows: Vec<(&str, i32, i32, i32, i32)>) -> Source {
    Source {
        format: FORMAT.into(),
        schema_version: VERSION,
        archives: Vec::new(),
        images: BTreeMap::from([(FIRE.to_owned(), 14), (FLOOR.to_owned(), 1)]),
        static_sprites: Vec::new(),
        maps: BTreeMap::from([(
            "试炼幻境".to_owned(),
            SourceMap {
                source: "/map/华中/试炼幻境.obj".into(),
                objects: rows
                    .into_iter()
                    .map(|(sprite, x, y, state, interval)| {
                        (sprite.to_owned(), x, y, state, interval)
                    })
                    .collect(),
                shadowed_objects: Vec::new(),
            },
        )]),
    }
}

#[test]
fn frame_path_replaces_only_the_exported_first_frame_suffix() {
    // Arrange
    let sprite = "/png/source/image/动画/光线/001_f000.png";

    // Act
    let frame = frame_path(sprite, 19);

    // Assert
    assert_eq!(
        frame.as_deref(),
        Some("/png/source/image/动画/光线/001_f019.png")
    );
    assert_eq!(frame_path("/png/source/image/tree.png", 1), None);
}

#[test]
fn objects_take_frames_from_img_and_interval_from_their_own_obj_row() {
    // Arrange
    let bytes = typed_map();
    let source = source(vec![(FLOOR, 10, 20, 101, 1), (FIRE, 30, 40, 0, 2)]);

    // Act
    let (name, animation, _) = map_animation(&bytes, &source, &|_| true).unwrap();

    // Assert
    assert_eq!(name, "试炼幻境");
    assert_eq!(animation.ground, vec![(1, 1)]);
    assert_eq!(animation.scene, vec![(14, 2)]);
}

#[test]
fn a_row_in_the_other_layer_does_not_satisfy_an_object() {
    // Arrange: the fire row is a ground (STATE_TILE) row in the source.
    let bytes = typed_map();
    let source = source(vec![(FLOOR, 10, 20, 101, 1), (FIRE, 30, 40, 101, 1)]);

    // Act
    let error = map_animation(&bytes, &source, &|_| true).unwrap_err();

    // Assert
    assert!(error.to_string().contains("scene[0]: no source .obj row"));
}

#[test]
fn a_missing_exported_frame_fails_closed() {
    // Arrange
    let bytes = typed_map();
    let source = source(vec![(FLOOR, 10, 20, 101, 1), (FIRE, 30, 40, 0, 1)]);
    let exists = |path: &str| !path.ends_with("_f013.png");

    // Act
    let error = map_animation(&bytes, &source, &exists).unwrap_err();

    // Assert
    assert!(error.to_string().contains("1 exported frame files missing"));
}

#[test]
fn rewritten_frames_carry_animation_and_later_rewrites_preserve_it() {
    // Arrange
    let bytes = typed_map();
    let source = source(vec![(FLOOR, 10, 20, 101, 1), (FIRE, 30, 40, 0, 2)]);
    let (_, animation, _) = map_animation(&bytes, &source, &|_| true).unwrap();

    // Act
    let animated = enrich::rewrite(&bytes, None, None, Some(&animation)).unwrap();
    let preserved = enrich::rewrite(&animated, None, Some("assets/tiles/x"), None).unwrap();

    // Assert
    let map = flatbuffers::size_prefixed_root::<p::S2cWrapper>(&preserved)
        .unwrap()
        .msg_as_s2c_map_resource()
        .unwrap();
    let scene = map.scene_objects().unwrap().get(0);
    assert_eq!((scene.frame_count(), scene.frame_interval()), (14, 2));
}

#[test]
fn unknown_declaration_versions_are_rejected() {
    // Arrange
    let raw = br#"{"format":"xlqy-map-object-animation-source","schema_version":2,"archives":[],"images":{},"static_sprites":[],"maps":{}}"#;

    // Act
    let result = Source::decode(raw);

    // Assert
    assert!(result.is_err());
}

#[test]
fn rows_only_a_shadowed_obj_copy_declares_still_resolve_and_are_counted() {
    // Arrange
    let bytes = typed_map();
    let mut source = source(vec![(FLOOR, 10, 20, 101, 1)]);
    let map = source.maps.get_mut("试炼幻境").unwrap();
    map.shadowed_objects.push((FIRE.to_owned(), 30, 40, 0, 1));

    // Act
    let (_, animation, shadow_hits) = map_animation(&bytes, &source, &|_| true).unwrap();

    // Assert
    assert_eq!((animation.scene, shadow_hits), (vec![(14, 1)], 1));
}

#[test]
fn declared_static_sprites_keep_one_frame_without_exported_frames() {
    // Arrange
    let bytes = typed_map();
    let mut source = source(vec![(FLOOR, 10, 20, 101, 1), (FIRE, 30, 40, 0, 1)]);
    source.static_sprites.push(FIRE.to_owned());

    // Act
    let (_, animation, _) = map_animation(&bytes, &source, &|_| false).unwrap();

    // Assert
    assert_eq!(animation.scene, vec![(1, 1)]);
}
