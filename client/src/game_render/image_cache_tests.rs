use std::collections::HashMap;

use bevy::prelude::*;

use super::image_cache::{cache_limits, ImageCache};

/// A cache holding `count` images, `url-0` used first, plus the store that
/// owns their handles.
fn cache_with(count: usize) -> (ImageCache, Assets<Image>, Vec<Handle<Image>>) {
    let mut images = Assets::<Image>::default();
    let mut cache = ImageCache::default();
    let mut handles = Vec::new();
    for index in 0..count {
        let handle = images.add(Image::default());
        cache.insert(format!("url-{index}"), handle.clone());
        handles.push(handle);
    }
    (cache, images, handles)
}

#[test]
fn eviction_frees_the_least_recently_used_until_the_bytes_fit() {
    // Arrange: four 10-byte images; url-0 was used again last.
    let (mut cache, _images, handles) = cache_with(4);
    cache.get("url-0");
    let sizes: HashMap<_, _> = handles.iter().map(|handle| (handle.id(), 10u64)).collect();

    // Act
    let dropped = cache.evict(25, 100, |id| sizes[&id]);

    // Assert: url-1 and url-2 go; url-3 and the touched url-0 stay.
    assert_eq!(dropped, 2);
    assert!(cache.peek("url-0").is_some() && cache.peek("url-3").is_some());
    assert!(cache.peek("url-1").is_none() && cache.peek("url-2").is_none());
}

#[test]
fn images_still_loading_are_bounded_by_the_entry_count() {
    // Arrange: sizes unknown (0 bytes) while loading.
    let (mut cache, _images, _handles) = cache_with(5);

    // Act
    let dropped = cache.evict(u64::MAX, 3, |_| 0);

    // Assert
    assert_eq!((dropped, cache.len()), (2, 3));
    assert!(cache.peek("url-0").is_none() && cache.peek("url-4").is_some());
}

#[test]
fn a_cache_inside_its_budget_keeps_everything() {
    // Arrange
    let (mut cache, _images, _handles) = cache_with(3);

    // Act
    let dropped = cache.evict(1_000, 10, |_| 10);

    // Assert
    assert_eq!((dropped, cache.len()), (0, 3));
}

#[test]
fn the_desktop_shell_keeps_a_larger_cache() {
    // Arrange
    let (desktop, browser) = (true, false);
    // Act
    let (desktop_limits, browser_limits) = (cache_limits(desktop), cache_limits(browser));
    // Assert
    assert_eq!(desktop_limits, (3 * 64 * 1024 * 1024, 1024));
    assert_eq!(browser_limits, (64 * 1024 * 1024, 512));
}

#[test]
fn what_this_frame_used_stays_even_over_budget() {
    // Arrange: last frame left "old"; this one uses a large sheet and asks
    // for a blank actor's first frame before it.
    let mut images = Assets::<Image>::default();
    let mut cache = ImageCache::default();
    cache.insert("old".into(), images.add(Image::default()));
    cache.insert("sheet".into(), images.add(Image::default()));
    cache.next_frame();
    cache.insert("first frame".into(), images.add(Image::default()));
    cache.get("sheet");

    // Act
    let dropped = cache.evict(5, 100, |_| 10);
    cache.next_frame();
    let dropped_next = cache.evict(5, 100, |_| 10);

    // Assert: they go once a frame did without them.
    assert_eq!((dropped, dropped_next, cache.len()), (1, 2, 0));
}
