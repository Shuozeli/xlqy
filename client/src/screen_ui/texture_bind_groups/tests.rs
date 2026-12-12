use super::cache::ReuseCache;

#[test]
fn an_unchanged_texture_reuses_its_bind_group() {
    // Arrange
    let mut cache = ReuseCache::<u32, u32, u32>::default();
    let mut built = 0;
    cache.refresh([(1, 10)], |_| { built += 1; 100 });
    // Act
    let out = cache.refresh([(1, 10)], |_| { built += 1; 200 });
    // Assert
    assert_eq!(out, vec![(1, 100)]);
    assert_eq!(built, 1);
}

#[test]
fn a_new_gpu_view_rebuilds_the_bind_group() {
    // Arrange: a texture re-uploaded under the same egui id (font atlas growth).
    let mut cache = ReuseCache::<u32, u32, u32>::default();
    cache.refresh([(1, 10)], |_| 100);
    // Act
    let out = cache.refresh([(1, 11)], |_| 200);
    // Assert
    assert_eq!(out, vec![(1, 200)]);
}

#[test]
fn a_freed_texture_is_forgotten() {
    // Arrange
    let mut cache = ReuseCache::<u32, u32, u32>::default();
    cache.refresh([(1, 10), (2, 20)], |key| *key * 100);
    // Act
    let out = cache.refresh([(2, 20)], |_| 0);
    // Assert
    assert_eq!(out, vec![(2, 200)]);
    assert_eq!(cache.len(), 1);
}

#[test]
fn a_returning_texture_id_is_built_afresh() {
    // Arrange: id 1 leaves, then comes back for a different image.
    let mut cache = ReuseCache::<u32, u32, u32>::default();
    cache.refresh([(1, 10)], |_| 100);
    cache.refresh([], |_| 0);
    // Act
    let out = cache.refresh([(1, 10)], |_| 300);
    // Assert
    assert_eq!(out, vec![(1, 300)]);
}
